//! `novel::arc_rehearsal` 的验收：三种当场拒、权威位恒 `Speculative`、三枚 32 字节摘要、
//! 同输入两次定稿的 `report_digest` 相等。

#![expect(clippy::unwrap_used, reason = "测试")]

use kernel_schema::material_pack::Authority;
use serde_json::{Value, json};
use support::assert_matches;

use novel::arc_rehearsal::{Error, Report, finalize, validate_body, validate_review};

/// 两章弧线的输入面（章号 1..2 连续、主角唯一、契约非空）。
fn input() -> Value {
    json!({
        "version": "arc-rehearsal.v1",
        "chapters": [
            {
                "no": 1,
                "title": "开局",
                "conflict": "甲与乙的立场对立",
                "events": ["甲收到书信", "乙拒绝作证"],
                "participants": ["甲", "乙"],
                "sources": []
            },
            {
                "no": 2,
                "title": "转折",
                "conflict": "旧约失效",
                "events": ["甲独自赴约"],
                "participants": ["甲"],
                "sources": []
            }
        ],
        "characters": [{"name": "甲", "goal": "查清父案"}],
        "contracts": ["旧约必于第二幕兑现"],
        "known": ["甲", "乙"]
    })
}

/// 与 [`input`] 对齐的预演体（四查全量、每章四字段非空、素材查逐章一条）。
fn draft() -> Value {
    json!({
        "summary": "2章弧线: 主角1 契约1",
        "chapters": [
            {
                "no": 1,
                "conditional_forecast": "立场对立",
                "assumptions": ["在场: 甲、乙"],
                "causal_links": ["甲收到书信 → 乙拒绝作证"],
                "time_resource_checks": ["2事件", "2参演者"]
            },
            {
                "no": 2,
                "conditional_forecast": "旧约失效",
                "assumptions": ["在场: 甲"],
                "causal_links": ["单事件章: 甲独自赴约"],
                "time_resource_checks": ["1事件", "1参演者"]
            }
        ],
        "character_conflicts": [
            {
                "character": "甲",
                "current_goal": "查清父案",
                "conflicts": ["ch1", "ch2"],
                "conditional_choices": ["若入冲突场景则按其目标行动: 查清父案"]
            }
        ],
        "contract_checks": [
            {
                "contract": "旧约必于第二幕兑现",
                "assessment": "conditional",
                "conditions": ["须于 ch2 兑现或显式延期"]
            }
        ],
        "material_checks": [
            {
                "operation": "ch1 参演者甲、乙",
                "status": "available",
                "explanation": "参演者全部在已知实体表",
                "resource_refs": ["甲", "乙"],
                "capability_requirements": [{"key": "甲", "need": "ch1 在场"}]
            },
            {
                "operation": "ch2 参演者甲",
                "status": "available",
                "explanation": "参演者全部在已知实体表",
                "resource_refs": ["甲"],
                "capability_requirements": [{"key": "甲", "need": "ch2 在场"}]
            }
        ],
        "unresolved_items": []
    })
}

/// 把预演体的某条字段改写（返回新体，不改原体）。
fn with_field(base: &Value, pointer: &str, value: Value) -> Value {
    let mut next = base.clone();
    if let Some(node) = next.pointer_mut(pointer) {
        *node = value;
    }
    next
}

#[test]
fn valid_body_is_accepted() {
    assert!(validate_body(&input(), &draft()).is_ok());
    assert!(validate_review(&input(), &draft(), &draft()).is_ok());
}

#[test]
fn missing_chapter_is_rejected() {
    // 漏项：预演体少一章 ⇒ 覆盖不全，当场拒（不静默放过）。
    let mut body = draft();
    let chapters = body.get_mut("chapters").unwrap().as_array_mut().unwrap();
    chapters.truncate(1);

    assert_matches!(
        validate_body(&input(), &body).unwrap_err(),
        Error::CoverageIncomplete
    );
}

#[test]
fn dropped_dependency_is_rejected() {
    // 已选依赖被丢成不需要：该章有参演者却写 not_required ⇒ 空章面，当场拒。
    let body = with_field(
        &draft(),
        "/material_checks/0/status",
        Value::String("not_required".to_string()),
    );

    assert_matches!(
        validate_body(&input(), &body).unwrap_err(),
        Error::EmptyChapter
    );
}

#[test]
fn rewritten_capability_requirement_is_rejected() {
    // 能力需求被改写：把 ch2 的需求 key 换成非参演者 ⇒ 字段面失效，当场拒。
    let body = with_field(
        &draft(),
        "/material_checks/1/capability_requirements",
        json!([{"key": "丙", "need": "ch2 在场"}]),
    );

    assert_matches!(
        validate_body(&input(), &body).unwrap_err(),
        Error::EmptyField
    );
}

#[test]
fn chapter_gap_is_rejected() {
    // 章号不连续（1、3）⇒ ChapterGap；输入侧先判，与预演体无关。
    let mut chapters = input();
    chapters["chapters"][1]["no"] = json!(3);

    assert_matches!(
        validate_body(&chapters, &draft()).unwrap_err(),
        Error::ChapterGap
    );
}

#[test]
fn duplicate_principal_is_rejected() {
    // 主角表重名：不静默去重。
    let mut source = input();
    source["characters"] = json!([
        {"name": "甲", "goal": "查清父案"},
        {"name": "甲", "goal": "查清父案"}
    ]);

    assert_matches!(
        validate_body(&source, &draft()).unwrap_err(),
        Error::DuplicateName
    );
}

#[test]
fn empty_chapter_field_is_rejected() {
    // 字段为空：必填字段成空数组 ⇒ EmptyField（漏项的另一形态）。
    let body = with_field(&draft(), "/chapters/0/assumptions", json!([]));

    assert_matches!(
        validate_body(&input(), &body).unwrap_err(),
        Error::EmptyField
    );
}

#[test]
fn review_that_loses_items_is_rejected() {
    // 复审丢项 ⇒ CoverageIncomplete；依赖被丢 ⇒ EmptyChapter；需求被改写 ⇒ EmptyField。
    let mut lost = draft();
    let materials = lost
        .get_mut("material_checks")
        .unwrap()
        .as_array_mut()
        .unwrap();
    materials.truncate(1);
    assert_matches!(
        validate_review(&input(), &draft(), &lost).unwrap_err(),
        Error::CoverageIncomplete
    );

    let downgraded = with_field(
        &draft(),
        "/material_checks/0/status",
        Value::String("not_required".to_string()),
    );
    assert_matches!(
        validate_review(&input(), &draft(), &downgraded).unwrap_err(),
        Error::EmptyChapter
    );

    let reworded = with_field(
        &draft(),
        "/material_checks/0/capability_requirements",
        json!([{"key": "甲", "need": "ch1 顺带出场"}]),
    );
    assert_matches!(
        validate_review(&input(), &draft(), &reworded).unwrap_err(),
        Error::EmptyField
    );
}

#[test]
fn authority_is_always_speculative() {
    // 弧线预演是作者侧条件预测，永远不是执行回执（`05-涌现叙事与小说构造.md:405`）。
    let report = finalize(&input(), &draft(), &draft());
    assert_eq!(report.authority, Authority::Speculative);
    assert_eq!(report.authority.as_str(), "speculative");
    assert_eq!(report.version, "arc-rehearsal.v1");
}

#[test]
fn three_digests_are_32_bytes() {
    let report = finalize(&input(), &draft(), &draft());
    assert_eq!(report.input_digest.as_bytes().len(), 32);
    assert_eq!(report.draft_digest.as_bytes().len(), 32);
    assert_eq!(report.report_digest.as_bytes().len(), 32);
    // `Display` 为 `sha256:` + 64 位十六进制（`01-契约与错误面.md:477`）。
    let rendered = report.report_digest.to_string();
    assert!(rendered.starts_with("sha256:"));
    assert_eq!(rendered.len(), "sha256:".len() + 64);
}

#[test]
fn same_input_yields_same_report_digest() {
    let first = finalize(&input(), &draft(), &draft());
    let second = finalize(&input(), &draft(), &draft());
    assert_eq!(first.report_digest, second.report_digest);
    assert_eq!(first.input_digest, second.input_digest);
    assert_eq!(first.draft_digest, second.draft_digest);
}

#[test]
fn changed_body_changes_report_digest() {
    // 摘要真的覆盖体面：改一字即变（否则「同输入相等」是废话判据）。
    let base = finalize(&input(), &draft(), &draft());
    let reworded = with_field(
        &draft(),
        "/summary",
        Value::String("2章弧线: 主角1 契约1（复审）".to_string()),
    );
    let changed = finalize(&input(), &reworded, &reworded);
    assert_ne!(base.draft_digest, changed.draft_digest);
    assert_ne!(base.report_digest, changed.report_digest);
}

#[test]
fn unresolved_items_gate_readiness() {
    // 未决项非空 ⇒ ready_for_detail = false，且未决项原样落账到 Report。
    let review = with_field(&draft(), "/unresolved_items", json!(["ch2 渲染失败回滚"]));
    let report: Report = finalize(&input(), &draft(), &review);
    assert!(!report.ready_for_detail);
    assert_eq!(
        report.unresolved_items,
        vec!["ch2 渲染失败回滚".to_string()]
    );
    assert!(report.arc.as_str().unwrap().starts_with("ch1..ch"));
}
