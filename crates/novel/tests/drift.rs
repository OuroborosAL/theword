//! `novel::drift` 的验收：`Entry.kind` 是 `Kind` 类型字段、漂移账按变体穷尽 `match`、
//! 同输入两次 `observe` 逐字相等、同一漂移第 3 次出现升一级、`ranked()` 按严重度降序。

#![expect(clippy::unwrap_used, reason = "测试")]
#![expect(clippy::expect_used, reason = "测试")]

use narrative_primitives::textsets::{Dim, Kind};
use support::assert_matches;

use novel::constory::Grade;
use novel::drift::{Entry, Ledger, Severity, of_category, of_dim};

/// 六变体按账序：穷尽 `match` 的判据面（新增变体时本函数编译失败）。
fn label(kind: Kind) -> &'static str {
    match kind {
        Kind::LocationDrift => "地点",
        Kind::KnowledgeDrift => "知识",
        Kind::TimelineDrift => "时间线",
        Kind::RelationDrift => "关系",
        Kind::ItemDrift => "物品",
        Kind::ContinuityDrift => "连续性",
    }
}

/// 三档按序：穷尽 `match` 的判据面（新增变体时本函数编译失败）。
fn level(severity: Severity) -> u8 {
    match severity {
        Severity::Low => 0,
        Severity::Medium => 1,
        Severity::High => 2,
    }
}

/// 一行细节被截到 60 字的判据：`chars().take(60)`。
fn clipped(text: &str) -> String {
    text.trim().chars().take(60).collect()
}

#[test]
fn kind_field_is_textsets_kind_and_ledger_covers_every_variant() {
    let mut ledger = Ledger::default();
    let mut labels: Vec<&'static str> = Vec::new();
    for (index, kind) in Kind::ALL.iter().copied().enumerate() {
        let chapter_no = u32::try_from(index).unwrap() + 1;
        let rows = ledger.observe(&[String::from("同一条细节")], chapter_no, kind);
        let row: &Entry = rows.first().unwrap();
        // `kind` 是 `Kind` 类型字段（不是字符串、不是 novel 侧另立的漂移类型）。
        let typed: Kind = row.kind;
        labels.push(label(typed));
    }
    assert_eq!(labels.len(), Kind::ALL.len(), "六变体逐一走到");
    assert_eq!(
        labels,
        vec!["地点", "知识", "时间线", "关系", "物品", "连续性"],
        "变体序即账序"
    );
}

#[test]
fn observe_is_deterministic_for_same_input() {
    let violations = vec![
        String::from("甲的所在与上一章矛盾"),
        String::from("  乙的所属与上一章矛盾  "),
    ];
    let mut first = Ledger::default();
    let mut second = Ledger::default();
    let left = first.observe(&violations, 4, Kind::LocationDrift);
    let right = second.observe(&violations, 4, Kind::LocationDrift);
    assert_eq!(left, right, "同输入两次 observe 逐字相等");
    assert_eq!(first.ranked(), second.ranked(), "排序面同样逐字相等");
    let details: Vec<&str> = left.iter().map(|row| row.detail.as_str()).collect();
    let expected: Vec<String> = violations.iter().map(|raw| clipped(raw)).collect();
    let expected: Vec<&str> = expected.iter().map(String::as_str).collect();
    assert_eq!(details, expected, "细节去首尾空白、保输入序");
}

#[test]
fn same_chapter_repeat_does_not_escalate() {
    let mut ledger = Ledger::default();
    let violations = vec![String::from("甲在庭中，却记得身在城外")];
    let first = ledger.observe(&violations, 2, Kind::KnowledgeDrift);
    let again = ledger.observe(&violations, 2, Kind::KnowledgeDrift);
    assert_eq!(first, again, "同一章重复不追加、不升级");
    let ranked = ledger.ranked();
    assert_eq!(ranked.len(), 1, "同章三稿不是三章");
    assert_eq!(ranked.first().map(|row| row.severity), Some(Severity::High));
}

#[test]
fn third_occurrence_escalates_one_level() {
    // 物品维的基线是中档（`storygen/drift.py:72-74` 的 `BASE_SEVERITY`）。
    let kind = Kind::ItemDrift;
    let violations = vec![String::from("甲的所属物品前后不一")];
    let mut ledger = Ledger::default();

    let first = ledger.observe(&violations, 1, kind);
    assert_eq!(
        first.first().map(|row| row.severity),
        Some(Severity::Medium),
        "第 1 次：基线中档"
    );
    let second = ledger.observe(&violations, 2, kind);
    assert_eq!(
        second.first().map(|row| row.severity),
        Some(Severity::Medium),
        "第 2 次：未到第 3 次不升级"
    );
    let third = ledger.observe(&violations, 3, kind);
    assert_eq!(
        third.first().map(|row| row.severity),
        Some(Severity::High),
        "第 3 次：升一级"
    );
    let ranked = ledger.ranked();
    assert_eq!(ranked.len(), 1, "同一漂移归并成一行");
    assert_eq!(
        ranked.first().map(|row| row.chapter_no),
        Some(3),
        "归并行取最近章号"
    );
}

#[test]
fn exempt_kinds_never_escalate() {
    let violations = vec![String::from("转场未交代乙如何离场")];
    let mut ledger = Ledger::default();
    for chapter_no in 1..=5 {
        let _ = ledger.observe(&violations, chapter_no, Kind::LocationDrift);
    }
    let ranked = ledger.ranked();
    assert_eq!(
        ranked.first().map(|row| row.severity),
        Some(Severity::Medium),
        "豁免的两类（地点 / 时间线）照常入账但不累积升级"
    );

    let mut timeline = Ledger::default();
    for chapter_no in 1..=3 {
        let _ = timeline.observe(&violations, chapter_no, Kind::TimelineDrift);
    }
    assert_eq!(
        timeline.ranked().first().map(|row| row.severity),
        Some(Severity::Medium),
        "时间线同属豁免类"
    );
}

#[test]
fn ranked_is_descending_by_severity() {
    let mut ledger = Ledger::default();
    let _ = ledger.observe(&[String::from("低档毛病")], 1, Kind::ContinuityDrift);
    let _ = ledger.observe(&[String::from("高档毛病")], 1, Kind::KnowledgeDrift);
    let _ = ledger.observe(&[String::from("中档毛病")], 1, Kind::TimelineDrift);

    let ranked = ledger.ranked();
    assert_eq!(ranked.len(), 3);
    for window in ranked.as_slice().array_windows::<2>() {
        let (left, right) = (&window[0], &window[1]);
        assert!(
            level(left.severity) >= level(right.severity),
            "严重度必须非增：{left:?} 在 {right:?} 之前"
        );
    }
    assert_eq!(
        ranked.first().map(|row| row.kind),
        Some(Kind::KnowledgeDrift),
        "最高档在前"
    );
    assert_eq!(
        ranked.last().map(|row| row.kind),
        Some(Kind::ContinuityDrift),
        "最低档在后"
    );
}

#[test]
fn more_frequent_drift_ranks_before_less_frequent_at_same_severity() {
    let mut ledger = Ledger::default();
    let rare = vec![String::from("偶尔一次的关系错位")];
    let often = vec![String::from("反复出现的关系错位")];
    let _ = ledger.observe(&rare, 1, Kind::RelationDrift);
    for chapter_no in 1..=3 {
        let _ = ledger.observe(&often, chapter_no, Kind::RelationDrift);
    }
    let ranked = ledger.ranked();
    assert_eq!(ranked.len(), 2);
    // 关系维的基线是中档；反复者第 3 次升到高档，故必在前。
    assert_eq!(
        ranked.first().map(|row| row.detail.as_str()),
        Some("反复出现的关系错位")
    );
}

#[test]
fn directive_names_first_chapter_and_count() {
    let mut ledger = Ledger::default();
    let violations = vec![String::from("甲的所属物品前后不一")];
    let _ = ledger.observe(&violations, 2, Kind::ItemDrift);
    let rows = ledger.observe(&violations, 5, Kind::ItemDrift);
    let top = rows.first().expect("有入账行").clone();
    let text = ledger.directive(&top);
    assert!(text.contains("item_drift"), "带类型落盘串：{text}");
    assert!(text.contains("第2章起"), "带首次章号：{text}");
    assert!(text.contains("已 2 次"), "带累积次数：{text}");
    assert!(text.contains("最近第5章"), "带最近章号：{text}");
    assert!(text.contains("甲的所属物品前后不一"), "带细节：{text}");
}

#[test]
fn empty_detail_is_skipped() {
    let mut ledger = Ledger::default();
    let rows = ledger.observe(
        &[String::from("   "), String::new()],
        1,
        Kind::RelationDrift,
    );
    assert!(rows.is_empty(), "空细节不入账");
    assert!(ledger.ranked().is_empty());
}

#[test]
fn dim_and_category_maps_are_exhaustive_over_variants() {
    let dims: Vec<Kind> = Dim::ALL.iter().copied().map(of_dim).collect();
    assert_eq!(
        dims,
        vec![
            Kind::LocationDrift,
            Kind::KnowledgeDrift,
            Kind::TimelineDrift,
            Kind::RelationDrift,
            Kind::ItemDrift,
            Kind::ContinuityDrift,
        ],
        "六维逐维落到一种漂移，且维序即账序"
    );

    let categories = [
        Grade::Timeline,
        Grade::Character,
        Grade::Worldview,
        Grade::Fact,
        Grade::Style,
    ];
    for category in categories {
        let kind = of_category(category);
        assert_matches!(
            kind,
            Kind::LocationDrift
                | Kind::KnowledgeDrift
                | Kind::TimelineDrift
                | Kind::RelationDrift
                | Kind::ItemDrift
                | Kind::ContinuityDrift
        );
    }
}

#[test]
fn entry_round_trips_through_json() {
    // `Entry` 随 `acceptance::Report` 双向序列化（`specs/novel.md:964`）。
    let entry = Entry {
        kind: Kind::KnowledgeDrift,
        chapter_no: 7,
        severity: Severity::High,
        detail: String::from("甲的认知越权"),
    };
    let json = serde_json::to_string(&entry).expect("可序列化");
    assert!(json.contains("\"knowledge_drift\""), "类型走落盘串：{json}");
    assert!(json.contains("\"high\""), "严重度走落盘串：{json}");
    let back: Entry = serde_json::from_str(&json).expect("可反序列化");
    assert_eq!(back, entry);
}

#[test]
fn severity_wire_and_order_are_three_levels() {
    assert_eq!(Severity::ALL.len(), 3, "三档闭集");
    let wires: Vec<&str> = Severity::ALL.iter().map(|row| row.as_str()).collect();
    assert_eq!(wires, vec!["low", "medium", "high"]);
    assert!(level(Severity::High) > level(Severity::Medium));
    assert!(level(Severity::Medium) > level(Severity::Low));
    // 与编剧室四档是两个闭集：本模块的 `Severity` 没有 `critical` / `info`。
    assert!(Severity::try_from("critical").is_err());
}
