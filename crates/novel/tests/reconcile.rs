//! 现实原则对账（§11.12.3）的验收用例：逐句来源锚的字节区间与字符边界、幻觉率口径、
//! 错误面两变体、LLM 缺席时确定性分支的可复现性、豁免句的出声记账。
//!
//! 零网络零文件：`Sink` 由本文件的 [`Fake`] 顶替，只记录调用。
#![expect(
    clippy::unwrap_used,
    reason = "测试允许 unwrap；生产面由 workspace lints 拒绝"
)]

use kernel_schema::model::{Event, When};
use kernel_schema::port::{Ctx, Kind, Loud, Sink};
use novel::reconcile::{Anchor, Error, Report, reconcile};
use support::assert_matches;

// ---------------------------------------------------------------------------
// Fake Sink：只记录 degrade / drop_item / tick 的调用
// ---------------------------------------------------------------------------

/// 记账替身：把每次 `degrade` / `drop_item` 的 kind 与备注留在内存里。
#[derive(Debug, Default)]
struct Fake {
    /// `degrade` 的 (kind, note)。
    degraded: Vec<(Kind, String)>,
    /// `drop_item` 的 (kind, note)。
    dropped: Vec<(Kind, String)>,
    /// `tick` 的 (kind, n)。
    ticked: Vec<(Kind, u64)>,
}

impl Sink for Fake {
    fn degrade(&mut self, kind: Kind, _ctx: Ctx<'_>, note: &str) {
        self.degraded.push((kind, note.to_string()));
    }

    fn drop_item(&mut self, kind: Kind, _ctx: Ctx<'_>, note: &str) {
        self.dropped.push((kind, note.to_string()));
    }

    fn tick(&mut self, kind: Kind, n: u64) {
        self.ticked.push((kind, n));
    }

    fn fail(&mut self, kind: Kind, _ctx: Ctx<'_>, note: &str) -> Loud {
        Loud {
            kind,
            note: note.to_string(),
        }
    }
}

// ---------------------------------------------------------------------------
// 事件与候选句的造数
// ---------------------------------------------------------------------------

/// 造一条 11 键事件（`kernel_schema::model::Event`）。
fn event(eid: i64, text: &str) -> Event {
    Event {
        eid,
        kind: "act".to_string(),
        who: vec!["柳娘".to_string()],
        when: When {
            turn: eid,
            hour: Some(12.0),
            tick: 0,
            day: None,
        },
        r#where: "客栈".to_string(),
        text: text.to_string(),
        cause_eid: None,
        successors: Vec::new(),
        dependencies: Vec::new(),
        is_major: Some(false),
        death: Some(false),
    }
}

/// 候选句的规格形态：`"<eid>\t<句文本>"`（见 `novel::reconcile` 模块文档的待定口径）。
fn candidate(eid: i64, sentence: &str) -> String {
    format!("{eid}\t{sentence}")
}

/// 一组基础输入：两条事件 + 三条候选句（后一条不锚到任何事件）。
fn sample() -> (Vec<String>, Vec<Event>) {
    let events = vec![event(1, "柳娘在客栈擦刀"), event(2, "老周在河边烧纸")];
    let candidates = vec![
        candidate(1, "柳娘，在客栈擦刀，抬眼看门外。"),
        candidate(2, "老周在河边烧纸，风把纸灰卷走。"),
        candidate(1, "门外风雪正紧，谁也没有说话。"),
    ];
    (candidates, events)
}

// ---------------------------------------------------------------------------
// 用例
// ---------------------------------------------------------------------------

/// 每条锚都有 `eid` + 字节区间，区间两端落在 UTF-8 字符边界上，切片等于原文片段。
#[test]
fn anchors_land_on_char_boundaries() {
    let (candidates, events) = sample();
    let mut sink = Fake::default();
    let report = reconcile(&candidates, &events, &mut sink).unwrap();

    assert_eq!(report.anchors.len(), 2);
    let sentence = &candidates[0];
    let body = sentence.split_once('\t').unwrap().1;
    let anchor: &Anchor = report.anchors.first().unwrap();
    assert_eq!(anchor.eid, 1);
    assert!(body.is_char_boundary(anchor.range.start));
    assert!(body.is_char_boundary(anchor.range.end));
    let slice = &body[anchor.range.clone()];
    assert_eq!(slice, "柳娘，在客栈擦刀");
    // 区间落在候选句上（不是事件文本、不是别的句子）。
    assert!(anchor.range.end <= body.len());
}

/// `hallucination_ratio == 无锚候选句数 / 候选句总数`（浮点按 1e-6 比）。
#[test]
fn hallucination_ratio_is_unanchored_over_candidates() {
    let (candidates, events) = sample();
    let mut sink = Fake::default();
    let report: Report = reconcile(&candidates, &events, &mut sink).unwrap();

    assert_eq!(report.n_candidates, 3);
    assert_eq!(report.n_exempt, 0);
    let expected = 1.0_f32 / 3.0_f32;
    assert!(
        (report.hallucination_ratio - expected).abs() < 1e-6,
        "拿到 {}，期望 {expected}",
        report.hallucination_ratio
    );
    // 得分口径：coverage - 0.5 * hallucination_ratio。
    assert!((report.score - (report.coverage - 0.5 * report.hallucination_ratio)).abs() < 1e-6);
}

/// 覆盖率 = 被锚到的事件数 / 事件总数；`missing` 列未被锚到的事件摘要。
#[test]
fn coverage_and_missing_follow_anchored_events() {
    let (candidates, events) = sample();
    let mut sink = Fake::default();
    let report = reconcile(&candidates, &events, &mut sink).unwrap();

    assert!((report.coverage - 1.0).abs() < 1e-6);
    assert!(report.missing.is_empty());

    // 只留「锚到事件 1」的两句 ⇒ 事件 2 落 missing。
    let only_one = vec![
        candidate(1, "柳娘，在客栈擦刀，抬眼看门外。"),
        candidate(1, "门外风雪正紧，谁也没有说话。"),
    ];
    let mut sink = Fake::default();
    let report = reconcile(&only_one, &events, &mut sink).unwrap();
    assert!((report.coverage - 0.5).abs() < 1e-6);
    assert_eq!(report.missing.len(), 1);
    assert_eq!(report.missing.first().unwrap().eid, 2);
}

/// `missing` 非空时过桥的 Wire 元素映射两向都真走过：序列化 → 反序列化后，
/// `eid` 与 `digest` 逐项相等（`digest_wire` 的两字段映射不许退化成空面）。
#[test]
fn missing_survives_serde_round_trip() {
    let events = vec![
        event(1, "柳娘在客栈擦刀"),
        event(2, "老周在河边烧纸"),
        event(3, "阿七在渡口等船"),
    ];
    // 只锚到事件 1 ⇒ 事件 2、3 两条落 `missing`（非空面）。
    let candidates = vec![candidate(1, "柳娘，在客栈擦刀，抬眼看门外。")];
    let mut sink = Fake::default();
    let report = reconcile(&candidates, &events, &mut sink).unwrap();
    assert_eq!(report.missing.len(), 2, "夹具须造出非空 missing");

    // 落盘面确实是 Wire 的两字段映射（`eid` + `digest`），不是别的形状。
    let text = serde_json::to_string(&report).unwrap();
    let value: serde_json::Value = serde_json::from_str(&text).unwrap();
    let rows = value
        .get("missing")
        .and_then(serde_json::Value::as_array)
        .unwrap();
    assert_eq!(rows.len(), 2);
    for row in rows {
        let object = row.as_object().unwrap();
        assert!(object.contains_key("eid"), "Wire 元素含 eid 字段");
        assert!(object.contains_key("digest"), "Wire 元素含 digest 字段");
    }

    // 反序列化回原值：`eid` 与 `digest` 逐项相等。
    let back: Report = serde_json::from_str(&text).unwrap();
    assert_eq!(back.missing.len(), report.missing.len());
    for (before, after) in report.missing.iter().zip(back.missing.iter()) {
        assert_eq!(after.eid, before.eid, "missing 的 eid 逐项相等");
        assert_eq!(after.digest, before.digest, "missing 的 digest 逐项相等");
    }
}

/// 候选句的 `eid` 不在事件集内 ⇒ `Err(Error::UnknownEid { eid })`。
#[test]
fn unknown_eid_is_rejected() {
    let events = vec![event(1, "柳娘在客栈擦刀")];
    let candidates = vec![candidate(99, "柳娘在客栈擦刀，抬眼看门外。")];
    let mut sink = Fake::default();
    let outcome = reconcile(&candidates, &events, &mut sink);
    assert_matches!(outcome, Err(Error::UnknownEid { eid: 99 }));
}

/// 事件集为空 ⇒ `Err(Error::EmptyEvents)`。
#[test]
fn empty_events_is_rejected() {
    let candidates = vec![candidate(1, "柳娘在客栈擦刀。")];
    let mut sink = Fake::default();
    let outcome = reconcile(&candidates, &[], &mut sink);
    assert_matches!(outcome, Err(Error::EmptyEvents));
}

/// LLM 缺席的确定性分支：同一输入两次调用产出逐字相等（含字节区间）。
#[test]
fn deterministic_branch_is_reproducible() {
    let (candidates, events) = sample();
    let mut first = Fake::default();
    let a = reconcile(&candidates, &events, &mut first).unwrap();
    let mut second = Fake::default();
    let b = reconcile(&candidates, &events, &mut second).unwrap();
    assert_eq!(a, b);
    // 账本也逐条相等：确定性臂每次都以同一笔降级出声（不静默）。
    let kinds_a: Vec<Kind> = first.degraded.iter().map(|(kind, _)| *kind).collect();
    let kinds_b: Vec<Kind> = second.degraded.iter().map(|(kind, _)| *kind).collect();
    assert_eq!(kinds_a, kinds_b);
    assert_eq!(kinds_a.first().copied(), Some(Kind::NarratorChannelAbsent));
}

/// 缺 `eid` 前缀的候选句计入 `n_exempt` 并记一笔降级（不静默跳过）。
#[test]
fn exempt_candidate_is_counted_and_recorded() {
    let events = vec![event(1, "柳娘在客栈擦刀")];
    let candidates = vec![
        candidate(1, "柳娘，在客栈擦刀，抬眼看门外。"),
        "门外风雪正紧，谁也没有说话。".to_string(),
    ];
    let mut sink = Fake::default();
    let report = reconcile(&candidates, &events, &mut sink).unwrap();

    assert_eq!(report.n_candidates, 1);
    assert_eq!(report.n_exempt, 1);
    assert!((report.hallucination_ratio - 0.0).abs() < 1e-6);
    assert!(
        sink.degraded
            .iter()
            .any(|(kind, _)| *kind == Kind::AdapterMissingKey),
        "缺 eid 的候选句必须记一笔 AdapterMissingKey"
    );
}
