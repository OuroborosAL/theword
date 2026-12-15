//! 三级压缩流水线（§11.11.1）的验收用例：预算内不压、尾部 16 条原文不压、
//! 压缩记录可逐条对账、混合档位并存、按级降仍可回溯、双时间轴排序可复现、位置截断不泄底。
#![expect(
    clippy::unwrap_used,
    reason = "测试允许 unwrap；生产面由 workspace lints 拒绝"
)]

use kernel_schema::port::{Ctx, Kind, Loud, Sink};
use narrative_sim::graphops::Graph;
use narrative_sim::story_memory::{
    Compression, Entry, Error, Facade, Origin, Port, Position, RECENT_RAW_KEEP, Store,
};
use support::assert_matches;

/// 注入式压缩器：记调用次数，返回预置行（预置为空时原样返回入参，用来观察「端口不改
/// 档位时由 Store 统一提升」这一条）。
struct Compressor {
    /// 被调用次数。
    calls: usize,
    /// 预置返回行。
    preset: Vec<Entry>,
    /// 是否报硬失败。
    fail: bool,
}

impl Port for Compressor {
    fn compress(&mut self, entries: &[Entry]) -> Result<Vec<Entry>, Error> {
        self.calls = self.calls.saturating_add(1);
        if self.fail {
            // 跨 crate 侧不点名变体：走 `#[from]` 的 `From<Loud>` 构造（闭集变体在定义点唯一）。
            return Err(Loud {
                kind: Kind::NarratorChannelAbsent,
                note: "fake compressor".to_string(),
            }
            .into());
        }
        if self.preset.is_empty() {
            Ok(entries.to_vec())
        } else {
            Ok(self.preset.clone())
        }
    }
}

/// 记录型 sink：逐条收 (kind, note)。
#[derive(Debug, Default)]
struct Ledger {
    /// 落账行。
    rows: Vec<(Kind, String)>,
}

impl Sink for Ledger {
    fn degrade(&mut self, kind: Kind, _ctx: Ctx<'_>, note: &str) {
        self.rows.push((kind, String::from(note)));
    }

    fn drop_item(&mut self, kind: Kind, _ctx: Ctx<'_>, note: &str) {
        self.rows.push((kind, String::from(note)));
    }

    fn tick(&mut self, _kind: Kind, _n: u64) {}

    fn fail(&mut self, kind: Kind, _ctx: Ctx<'_>, note: &str) -> Loud {
        self.rows.push((kind, String::from(note)));
        Loud {
            kind,
            note: String::from(note),
        }
    }
}

/// 定长正文的记忆条目（`width` 个字符，前缀保证互不相同 ⇒ 主键互不相同）。
fn log_entry(idx: usize, width: usize) -> Entry {
    let round = i64::try_from(idx).unwrap();
    let pad = width.saturating_sub(3);
    Entry {
        r#type: "turn".to_string(),
        text: format!("{idx:03}{}", "事".repeat(pad)),
        atoms: Vec::new(),
        tags: vec!["甲".to_string()],
        round,
        importance: 0.5,
        pinned: false,
        provenance: "round".to_string(),
        clock: 0.0,
        loc: "市集".to_string(),
        era: "今".to_string(),
        retracted: false,
        stale: false,
        stale_reason: None,
        stale_round: None,
        recorded_turn: Some(round),
        level: Compression::Raw,
    }
}

/// 装满 `RECENT_RAW_KEEP + extra` 条的库。
fn store_with(width: usize, extra: usize) -> Store {
    let mut store = Store::new();
    for idx in 0..RECENT_RAW_KEEP.saturating_add(extra) {
        assert!(store.add(log_entry(idx, width)), "首次写入必须是新增");
    }
    store
}

/// ① 预算内不压缩：`scanned == compressed == 0`，且没有任何条目离开 `Raw`。
#[test]
fn within_budget_keeps_every_entry_raw() {
    let mut store = store_with(200, 5);
    let before: Vec<Entry> = store.entries().to_vec();
    let (report, records) = store.compress(10_000, None, &mut Ledger::default());
    assert_eq!(report.scanned, 0, "预算内不扫");
    assert_eq!(report.compressed, 0, "预算内不压");
    assert!(records.is_empty(), "无压缩即无记录");
    assert!(
        store
            .entries()
            .iter()
            .all(|entry| entry.level == Compression::Raw),
        "预算内没有任何条目离开 Raw"
    );
    assert_eq!(store.entries(), before.as_slice(), "预算内条目整体不变");
}

/// ② 最近 N 条原文不压：`RECENT_RAW_KEEP + 5` 条触发压缩后，尾部 16 条逐条仍为 `Raw`，
///    且不计入 `report.compressed`。
#[test]
fn tail_entries_stay_raw_and_uncounted() {
    let mut store = store_with(200, 5);
    let originals: Vec<String> = store
        .entries()
        .iter()
        .map(|entry| entry.text.clone())
        .collect();
    let (report, _records) = store.compress(4_000, None, &mut Ledger::default());
    assert!(report.compressed > 0, "21 条 200 字超过预算，必须压");
    assert_eq!(report.scanned, 5, "只扫尾部 16 条之前的部分");
    let tail = &store.entries()[store.entries().len() - RECENT_RAW_KEEP..];
    assert_eq!(tail.len(), RECENT_RAW_KEEP);
    for entry in tail {
        assert_eq!(entry.level, Compression::Raw, "尾部原文永不压");
    }
    assert!(
        report.compressed <= report.scanned,
        "压缩数不得超过扫描数（尾部 16 条不计入）"
    );
    let kept: Vec<&str> = tail.iter().map(|entry| entry.text.as_str()).collect();
    let expected: Vec<&str> = originals[originals.len() - RECENT_RAW_KEEP..]
        .iter()
        .map(String::as_str)
        .collect();
    assert_eq!(kept, expected, "尾部 16 条逐字等于原文");
}

/// ③ 压缩记录非空且可逐条对账：`compressed > 0 ⇒ Vec<Record>` 非空，每条 `range` 落在被压
///    条目上，`level` 与区间内条目的 `level` 逐条相等。
#[test]
fn records_match_entry_levels_inside_their_ranges() {
    let mut store = store_with(200, 5);
    let (report, records) = store.compress(4_000, None, &mut Ledger::default());
    assert!(report.compressed > 0);
    assert!(!records.is_empty(), "有压缩就至少一条记录");
    let entries = store.entries();
    for record in &records {
        assert!(record.range.start < record.range.end, "区间非空");
        assert!(record.range.end <= entries.len(), "区间落在存储内");
        for idx in record.range.clone() {
            assert_eq!(
                entries[idx].level, record.level,
                "区间内每条的档位必须等于记录档位"
            );
            assert_ne!(record.level, Compression::Raw, "记录只标被压的段");
        }
    }
}

/// ④ 档位逐条目：混合结果里同时存在 `Raw` 与 `Summarized`。
#[test]
fn mixed_result_holds_raw_and_summarized() {
    let mut store = store_with(200, 5);
    let (_report, _records) = store.compress(4_000, None, &mut Ledger::default());
    let entries = store.entries();
    assert!(
        entries.iter().any(|entry| entry.level == Compression::Raw),
        "尾部原文仍在"
    );
    assert!(
        entries
            .iter()
            .any(|entry| entry.level == Compression::Summarized),
        "前段已摘要"
    );
    let combined = entries
        .iter()
        .filter(|entry| entry.recorded_turn.is_some())
        .count();
    assert_eq!(combined, entries.len(), "摘要不丢记录时间轴");
}

/// 上一档：注入口时端口返回的行被采纳，且端口报错时退回纯规则摘要。
#[test]
fn injected_port_is_used_and_error_falls_back() {
    let mut store = store_with(200, 5);
    let preset = vec![log_entry(0, 40)];
    let mut fake = Compressor {
        calls: 0,
        preset,
        fail: false,
    };
    let (report, _records) = store.compress(4_000, Some(&mut fake), &mut Ledger::default());
    assert_eq!(fake.calls, 1, "端口恰被调用一次");
    assert_eq!(report.compressed, 1, "端口给了一条摘要");
    assert_eq!(store.entries()[0].level, Compression::Summarized);
    assert_eq!(
        store.entries().len(),
        RECENT_RAW_KEEP + 1,
        "1 条 + 尾部 16 条"
    );

    let mut failing = Compressor {
        calls: 0,
        preset: Vec::new(),
        fail: true,
    };
    let rows = store.entries().to_vec();
    assert_matches!(
        failing.compress(&rows),
        Err(Error::Loud(_)),
        "失败面唯一变体是 Loud"
    );
    let mut store = store_with(200, 5);
    let mut ledger = Ledger::default();
    let (report, _records) = store.compress(4_000, Some(&mut failing), &mut ledger);
    assert!(report.compressed > 0, "端口失败退回纯规则摘要");
    // 硬失败不无声消失（`01-契约与错误面.md:142` 规则 4）：按端口自己给的 kind 落账，
    // note 是该 `Loud` 的诊断串。
    assert_eq!(ledger.rows.len(), 1, "端口硬失败恰记一笔");
    assert_eq!(ledger.rows[0].0, Kind::NarratorChannelAbsent);
    assert_eq!(ledger.rows[0].1, "fake compressor");
}

/// ⑤ 超预算按级降（先 `Summarized` 后 `Merged`），且 `recorded_turn` 仍可回溯。
#[test]
fn over_budget_downgrades_levels_and_keeps_trace() {
    let mut store = store_with(300, 5);
    let (report, records) = store.compress(600, None, &mut Ledger::default());
    assert!(report.compressed > 0);
    let entries = store.entries();
    assert_eq!(
        entries
            .iter()
            .filter(|entry| entry.level == Compression::Merged)
            .count(),
        1,
        "二级压缩把前段折成一条"
    );
    assert!(
        records
            .iter()
            .any(|record| record.level == Compression::Merged),
        "记录里能看见 Merged 段"
    );
    for entry in entries {
        assert!(
            entry.recorded_turn.is_some(),
            "压缩后仍可按记录时间轴回溯：{}",
            entry.text
        );
    }
    assert_eq!(
        entries.len(),
        RECENT_RAW_KEEP + 1,
        "只压前段，尾部 16 条不动"
    );
}

/// ⑥ 双时间轴排序可复现：同一库两次排序逐项相等，且发生轴优先。
#[test]
fn two_clock_ordering_is_reproducible() {
    let mut store = Store::new();
    for (idx, round) in [3_i64, 1, 2].into_iter().enumerate() {
        let mut entry = log_entry(idx, 20);
        entry.round = round;
        entry.recorded_turn = Some(i64::try_from(idx).unwrap());
        store.diary_write("甲", entry);
    }
    let first: Vec<Entry> = store.diary_of("甲").into_iter().cloned().collect();
    let second: Vec<Entry> = store.diary_of("甲").into_iter().cloned().collect();
    assert_eq!(first, second, "同一条目两次排序逐项相等");
    let rounds: Vec<i64> = first.iter().map(|entry| entry.round).collect();
    assert_eq!(rounds, vec![1, 2, 3], "发生轴（round）优先");
    assert_eq!(first.len(), 3, "三拍日记各一条，回合轴不被抹平");
}

/// 跨角色共享：来源是闭集变体，往返后仍可判别（§8.4 不变量 7）。
#[test]
fn share_marks_origin_and_target() {
    let mut store = Store::new();
    let entry = log_entry(0, 30);
    store.share(&entry, Origin::Hearsay, "乙");
    let shared = store.entries().last().unwrap();
    assert_eq!(shared.provenance, "shared.hearsay");
    assert!(shared.tags.iter().any(|tag| tag == "乙"), "共享对端进标签");
    assert!(
        shared
            .tags
            .iter()
            .any(|tag| tag == Origin::Hearsay.as_str())
    );
    assert_eq!(store.entries().len(), 1, "共享件入记忆层一条");
    assert_eq!(Origin::ALL.len(), 2, "来源是两变体闭集");
}

/// 位置截断：`round > pos.turn_hi` 的条目不进包，同参两次调用逐项相等（§11.11.1 硬要求 4）。
#[test]
fn context_for_truncates_future_and_repeats() {
    let mut store = Store::new();
    for idx in 0..6 {
        assert!(store.add(log_entry(idx, 30)));
    }
    let facade = Facade::new(&store);
    let pos = Position {
        chapter_no: 1,
        turn_lo: 0,
        turn_hi: 4,
    };
    let first = facade.context_for("甲", "回合", 8, &pos);
    let second = facade.context_for("甲", "回合", 8, &pos);
    assert_eq!(first, second, "同参两次调用逐项相等");
    assert_eq!(first.position, pos);
    assert!(!first.entries.is_empty(), "有可见条目");
    for entry in &first.entries {
        assert!(
            entry.round <= i64::from(pos.turn_hi),
            "未来事件不泄底：round={} > turn_hi={}",
            entry.round,
            pos.turn_hi
        );
    }
    assert!(
        store.entries().iter().any(|entry| entry.round > 4),
        "库里确有被截掉的未来条目"
    );
}

/// `build_packet` 无图命中时仍给文本（降级口径：不把空 PPR 当失败）。
#[test]
fn build_packet_works_without_graph_hits() {
    let store = store_with(30, 0);
    let graph = Graph::default();
    let packet = store.build_packet("回合", 3, &graph, "甲", &[], &mut Ledger::default());
    assert!(packet.starts_with("更早的相关记忆:"), "前缀字面固定");
    let empty = Store::new();
    assert!(
        empty
            .build_packet("回合", 3, &graph, "甲", &[], &mut Ledger::default())
            .is_empty()
    );
}
