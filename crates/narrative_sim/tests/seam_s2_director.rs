//! 导演投影的验收用例（seam S2：导演层）。
//!
//! 断言面：① 40 条 `turn` 0..19 事件 → 3 窗且区间 `0-7 / 8-15 / 16-19` 严格不重叠；
//! ② `turn 3` 注入 `is_major = true` → 第 1 窗 `end_reason == Why::Major`；
//! ③ `turn 5` 注入 `kind = Axis::Death` → `Why::Death` 且覆盖同窗 `Major`；
//! ④ 同输入两次 `direct` 的 `digest` 逐字相等；⑤ 表外 kind 不可表达（`Axis`
//! 反序列化对未知字符串返回 `Err`）；⑥ `Config::with_defaults` 的三个数值字段逐项等于
//! `MAJOR_FLOOR` / `MAX_TURNS` / `MIN_TURNS`；⑦ 空事件 ⇒ 空 `Cut` + `DirectorNoEvents`
//! 降级记账（不是 `Err`）。
//!
//! 本片零 LLM 零 IO：降级记账用测试内本地实现的记录型 `Sink`（不引全局账本、不留 static）。
#![expect(clippy::unwrap_used, reason = "测试")]

use std::collections::BTreeMap;
use std::path::Path;

use kernel_schema::consts::{Axis, Domain, Model};
use kernel_schema::port::{Ctx, Kind as PortKind, Loud, Sink};
use narrative_sim::director::{
    Beat, Cast, Config, Cut, Error, MAJOR_FLOOR, MAX_TURNS, MIN_TURNS, Policy, Tag, Why, direct,
};
use support::assert_matches;

/// 记录型 `Sink`：只记降级 kind 的计数（对应验收里的「降级账 counts()」口径）。
#[derive(Debug, Default)]
struct Recorder {
    /// `kind` → 次数。
    counts: BTreeMap<PortKind, u64>,
}

impl Sink for Recorder {
    fn degrade(&mut self, kind: PortKind, _ctx: Ctx<'_>, _note: &str) {
        *self.counts.entry(kind).or_insert(0) += 1;
    }

    fn drop_item(&mut self, kind: PortKind, _ctx: Ctx<'_>, _note: &str) {
        *self.counts.entry(kind).or_insert(0) += 1;
    }

    fn tick(&mut self, _kind: PortKind, _n: u64) {}

    fn fail(&mut self, kind: PortKind, _ctx: Ctx<'_>, note: &str) -> Loud {
        Loud {
            kind,
            note: note.to_string(),
        }
    }
}

/// 40 条事件，`turn = idx / 2`（即 0..19，每回合 2 条）。
fn fixture() -> Vec<Beat> {
    (0..40_u32)
        .map(|idx| Beat {
            eid: i64::from(idx),
            kind: Axis::Act,
            salience: 0.0,
            rank: idx % 2,
            who: format!("角色{}", idx % 3),
            r#where: "前厅".to_string(),
            turn: idx / 2,
            hour: Some(8.0),
            text: format!("事件{idx}"),
            cause_eid: None,
            is_major: false,
            death: false,
            tag: Tag::Narration,
        })
        .collect()
}

/// 默认配置：事件侧 `First`、角色侧 `First`。
fn cfg() -> Config {
    Config::with_defaults(Policy::First, Cast::First)
}

/// 窗口区间的文本形态，便于断言 `0-7 / 8-15 / 16-19`。
fn spans(cut: &Cut) -> Vec<(u32, u32, Why)> {
    cut.windows
        .iter()
        .map(|window| (window.start_turn, window.end_turn, window.end_reason))
        .collect()
}

#[test]
fn forty_events_split_into_three_disjoint_windows() {
    let cut = run(&fixture(), &cfg()).unwrap();
    assert_eq!(cut.windows.len(), 3);
    assert_eq!(
        spans(&cut),
        vec![(0, 7, Why::Quota), (8, 15, Why::Quota), (16, 19, Why::Tail),]
    );
    // 区间严格不重叠，且并集等于原事件流（40 条）。
    let mut previous: Option<u32> = None;
    let mut total = 0usize;
    for window in &cut.windows {
        assert!(window.start_turn <= window.end_turn);
        if let Some(end) = previous {
            assert!(window.start_turn > end, "窗口区间严格不重叠");
        }
        previous = Some(window.end_turn);
        total += window.events.len();
    }
    assert_eq!(total, 40, "窗口并集覆盖全部事件，且无重复");
}

#[test]
fn major_at_turn_three_ends_first_window_as_major() {
    let mut events = fixture();
    for beat in &mut events {
        if beat.turn == 3 {
            beat.is_major = true;
        }
    }
    let cut = run(&events, &cfg()).unwrap();
    assert_eq!(cut.windows[0].start_turn, 0);
    assert_eq!(
        cut.windows[0].end_turn, 7,
        "Major 只标记理由、不提前收束（`pending` 延迟到窗口边界）"
    );
    assert_eq!(cut.windows[0].end_reason, Why::Major);
}

#[test]
fn death_at_turn_five_overrides_major_in_same_window() {
    let mut events = fixture();
    for beat in &mut events {
        if beat.turn == 3 {
            beat.is_major = true;
        }
        if beat.turn == 5 {
            beat.kind = Axis::Death;
            beat.death = true;
        }
    }
    let cut = run(&events, &cfg()).unwrap();
    assert_eq!(cut.windows[0].start_turn, 0);
    assert_eq!(cut.windows[0].end_turn, 5, "死亡在回合边界即收束");
    assert_eq!(
        cut.windows[0].end_reason,
        Why::Death,
        "同窗死亡覆盖 Major（强度序 Death > Major）"
    );
}

#[test]
fn digest_is_stable_for_same_input() {
    let events = fixture();
    let first = run(&events, &cfg()).unwrap();
    let second = run(&events, &cfg()).unwrap();
    assert_eq!(first.digest, second.digest);
    assert_eq!(first.digest.to_hex(), second.digest.to_hex());
    assert_eq!(first.digest.to_hex().len(), 64);
}

#[test]
fn digest_changes_when_events_change() {
    let mut events = fixture();
    let baseline = run(&events, &cfg()).unwrap();
    events[7].text.push('改');
    let changed = run(&events, &cfg()).unwrap();
    assert_ne!(baseline.digest, changed.digest);
}

#[test]
fn unknown_kind_cannot_be_deserialized() {
    let bad = serde_json::from_str::<Axis>("\"teleport\"");
    assert!(bad.is_err(), "闭集外的 kind 在反序列化期即拒");
    let good = serde_json::from_str::<Axis>("\"death\"").unwrap();
    assert_eq!(good, Axis::Death);
}

#[test]
fn config_defaults_come_from_the_same_constants() {
    let cfg = Config::with_defaults(Policy::Best, Cast::Lru);
    assert_eq!(cfg.policy, Policy::Best);
    assert_eq!(cfg.cast_policy, Cast::Lru);
    assert_eq!(cfg.major_floor, MAJOR_FLOOR);
    assert_eq!(cfg.max_turns, MAX_TURNS);
    assert_eq!(cfg.min_turns, MIN_TURNS);
}

/// 不关心账本的用例走这里：本地 sink 只为满足 `direct` 的形参面，取出 `Result`。
fn run(events: &[Beat], cfg: &Config) -> Result<Cut, Error> {
    let mut sink = Recorder::default();
    direct(events, cfg, &mut sink)
}

#[test]
fn empty_events_degrade_and_return_empty_cut() {
    let mut sink = Recorder::default();
    let cut = direct(&[], &cfg(), &mut sink).unwrap();
    assert!(cut.windows.is_empty(), "零事件产空窗口序列");
    assert_eq!(cut.policy, Policy::First);
    assert_eq!(
        sink.counts.get(&PortKind::DirectorNoEvents).copied(),
        Some(1),
        "空事件走 DirectorNoEvents 降级记账"
    );
    // 同一入口再跑一次：账随调用累加（没有内部空 sink 吞掉记账）。
    let again = direct(&[], &cfg(), &mut sink).unwrap();
    assert!(again.windows.is_empty());
    assert_eq!(
        sink.counts.get(&PortKind::DirectorNoEvents).copied(),
        Some(2)
    );
}

#[test]
fn bad_config_is_the_only_error_variant() {
    let mut bad = cfg();
    bad.max_turns = 0;
    let err = run(&fixture(), &bad).unwrap_err();
    assert_matches!(
        err,
        Error::BadCfg {
            field: "max_turns",
            ..
        }
    );

    let mut bad = cfg();
    bad.min_turns = MAX_TURNS;
    bad.max_turns = MIN_TURNS;
    let err = run(&fixture(), &bad).unwrap_err();
    assert_matches!(
        err,
        Error::BadCfg {
            field: "min_turns",
            ..
        }
    );

    let mut bad = cfg();
    bad.major_floor = 1.5;
    let err = run(&fixture(), &bad).unwrap_err();
    assert_matches!(
        err,
        Error::BadCfg {
            field: "major_floor",
            ..
        }
    );
}

#[test]
fn short_tail_merges_into_previous_window() {
    // 17 个回合：8 + 8 + 1；末窗跨度 1 < MIN_TURNS，前一窗收束理由是 Quota ⇒ 合并。
    let events: Vec<Beat> = (0..17)
        .map(|turn| Beat {
            eid: i64::from(turn),
            kind: Axis::Act,
            salience: 0.0,
            rank: 0,
            who: "甲".to_string(),
            r#where: "长廊".to_string(),
            turn,
            hour: Some(8.0),
            text: format!("t{turn}"),
            cause_eid: None,
            is_major: false,
            death: false,
            tag: Tag::Narration,
        })
        .collect();
    let cut = run(&events, &cfg()).unwrap();
    assert_eq!(cut.windows.len(), 2, "短尾并进前一窗");
    assert_eq!(cut.windows[1].start_turn, 8);
    assert_eq!(cut.windows[1].end_turn, 16);
    assert_eq!(cut.windows[1].end_reason, Why::Tail);
}

#[test]
fn window_keeps_a_turn_unsplit() {
    let events = fixture();
    let cut = run(&events, &cfg()).unwrap();
    // 同一回合的 2 条事件必须落在同一窗（§8.3 断点判据第 3 条）。
    for window in &cut.windows {
        let mut turns: Vec<u32> = window.events.iter().map(|beat| beat.turn).collect();
        turns.sort_unstable();
        turns.dedup();
        for turn in turns {
            let count = window
                .events
                .iter()
                .filter(|beat| beat.turn == turn)
                .count();
            assert_eq!(count, 2, "回合 {turn} 的事件不得分落两窗");
        }
    }
}

#[test]
fn salience_is_filled_by_the_projection() {
    let events = fixture();
    let cut = run(&events, &cfg()).unwrap();
    for window in &cut.windows {
        for beat in &window.events {
            assert!(beat.salience > 0.0, "显著度槽由 direct 回填");
            assert!(beat.tag != Tag::Death || beat.death);
        }
    }
}

/// 事件侧策略与角色侧策略是两个不同枚举：本函数只为守住「不可互相代用」这条编译期事实
/// （把 `Policy` 传给 `aggregate_cast` 或把 `Cast` 传给 `select_camera` 都会编译失败）。
#[test]
fn side_policies_are_distinct_types() {
    let events = fixture();
    let cfg = Config::with_defaults(Policy::Best, Cast::Lru);
    let cut = run(&events, &cfg).unwrap();
    assert_eq!(cut.policy, Policy::Best);
    assert!(!cut.windows.is_empty());
    // `Cast` 与 `Policy` 的变体表不同：`Lru` 只在角色侧存在。
    assert_eq!(Cast::ALL.len(), 3);
    assert_eq!(Policy::ALL.len(), 2);
    // `Ctx` 的字段面在此处被用到，故它必须可从公开面构造（`run_dir` 为 `None`）。
    let ctx = Ctx {
        kind: Model::NarratorChapter,
        domain: Domain::Storygen,
        run_dir: Option::<&Path>::None,
    };
    assert!(ctx.run_dir.is_none());
}
