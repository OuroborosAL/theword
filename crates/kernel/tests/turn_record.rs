#![expect(clippy::expect_used, reason = "测试")]

//! 回合记录判据测试：唯一不变式（`hour_after == hour_before + hours_advanced`）与线形。
#![expect(
    clippy::unwrap_used,
    reason = "测试允许 unwrap；生产面由 workspace lints 拒绝"
)]

use kernel::schema::model::{
    Abort, Class, Part, Skipped, Stage, State, Turn, Why, validate_turn_record,
};

/// 编译期判据：`State` 与 `Stage` 必是**两个类型**——两个 `impl` 落在同一类型上
/// 会触发 E0119（impl 冲突），故「混用编译不过」在编译期即成立。
trait Distinct {}
impl Distinct for State {}
impl Distinct for Stage {}

/// 泛型面消费上面的标记（标记 trait 不留未用代码）。
fn marked<T: Distinct>(_: &T) -> bool {
    true
}

/// 合法回合记录（14 键）。
const TURN_JSON: &str = r#"{"state":"Open","turn_class":"Regular","turn":3,"hours_advanced":1.5,"eids":[7],"is_tension":false,"plan_digest":null,"components_ran":["Judge"],"components_skipped":[],"llm_slots":2,"llm_slots_denied":0,"hour_before":10.0,"hour_after":11.5,"wall_iso":"2026-10-25T00:00:00Z"}"#;

/// 多一个键的回合记录。
const TURN_JSON_EXTRA: &str = r#"{"state":"Open","turn_class":"Regular","turn":3,"hours_advanced":1.5,"eids":[7],"is_tension":false,"plan_digest":null,"components_ran":["Judge"],"components_skipped":[],"llm_slots":2,"llm_slots_denied":0,"hour_before":10.0,"hour_after":11.5,"wall_iso":"2026-10-25T00:00:00Z","extra":1}"#;

/// 缺一个键的回合记录。
const TURN_JSON_MISSING: &str = r#"{"state":"Open","turn_class":"Regular","turn":3,"hours_advanced":1.5,"eids":[7],"is_tension":false,"plan_digest":null,"components_ran":["Judge"],"components_skipped":[],"llm_slots":2,"llm_slots_denied":0,"hour_before":10.0,"wall_iso":"2026-10-25T00:00:00Z"}"#;

fn sample() -> Turn {
    serde_json::from_str(TURN_JSON).unwrap()
}

#[test]
fn legal_record_is_ok() {
    let record = sample();
    assert!(validate_turn_record(&record).is_ok());
    assert_eq!(record.turn, 3);
    assert_eq!(record.state, State::Open);
    assert_eq!(record.turn_class, Class::Regular);
    assert_eq!(record.components_ran, [Part::Judge]);
    assert_eq!(record.eids, [7]);
}

#[test]
fn hour_after_mismatch_is_err() {
    let mut record = sample();
    record.hour_after = Some(12.0);
    assert!(validate_turn_record(&record).is_err());
    record.hour_after = Some(11.0);
    assert!(validate_turn_record(&record).is_err());
    record.hour_after = Some(11.5 + 1e-6);
    assert!(validate_turn_record(&record).is_err());
}

#[test]
fn hour_after_equal_to_sum_is_ok() {
    let mut record = sample();
    record.hour_after = Some(record.hour_before.unwrap() + record.hours_advanced);
    assert!(validate_turn_record(&record).is_ok());
}

#[test]
fn hour_after_midnight_wrap_is_ok_and_bad_wrap_is_err() {
    let mut record = sample();
    record.hour_before = Some(22.0);
    record.hours_advanced = 4.0;
    record.hour_after = Some(2.0);
    assert!(validate_turn_record(&record).is_ok());
    record.hour_after = Some(3.0);
    assert!(validate_turn_record(&record).is_err());
}

#[test]
fn aborted_record_carries_reason() {
    let mut record = sample();
    record.state = State::Aborted {
        reason: Abort::Budget,
    };
    // 中止不影响小时不变式：原因随载荷走，没有第二条不变式。
    assert!(validate_turn_record(&record).is_ok());
    let json = serde_json::to_string(&record).unwrap();
    assert!(json.contains("Aborted"));
    assert!(json.contains("Budget"));
}

#[test]
fn skipped_component_round_trip() {
    let mut record = sample();
    record.components_skipped = vec![Skipped {
        id: Part::Judge,
        why: Why::Budget,
    }];
    let json = serde_json::to_string(&record).unwrap();
    let back: Turn = serde_json::from_str(&json).unwrap();
    assert_eq!(back.components_skipped, record.components_skipped);
    assert!(validate_turn_record(&back).is_ok());
}

#[test]
fn unknown_or_missing_key_rejected() {
    assert!(serde_json::from_str::<Turn>(TURN_JSON_EXTRA).is_err());
    // 缺失的 hour_after 是合法的未知；但一端已知、一端未知的半对应必须被校验拒收。
    let half = serde_json::from_str::<Turn>(TURN_JSON_MISSING)
        .expect("missing optional hour_after deserializes");
    assert!(validate_turn_record(&half).is_err());
}

#[test]
fn wrong_field_type_rejected() {
    let bad = r#"{"state":"Open","turn_class":"Regular","turn":"3","hours_advanced":1.5,"eids":[],"is_tension":false,"plan_digest":null,"components_ran":[],"components_skipped":[],"llm_slots":0,"llm_slots_denied":0,"hour_before":10.0,"hour_after":11.5,"wall_iso":"x"}"#;
    assert!(serde_json::from_str::<Turn>(bad).is_err());
}

#[test]
fn plan_digest_round_trip() {
    let mut record = sample();
    record.plan_digest = Some(kernel::schema::model::Digest::of_text("plan"));
    let json = serde_json::to_string(&record).unwrap();
    let back: Turn = serde_json::from_str(&json).unwrap();
    assert_eq!(back.plan_digest, record.plan_digest);
}

#[test]
fn state_and_stage_are_two_distinct_types() {
    assert!(marked(&State::Open));
    assert!(marked(&Stage::Idle));
}

#[test]
fn state_and_stage_serde_shapes_are_disjoint() {
    // 两个闭集各自的外标签序列化形状：混用时形状对不上。
    assert_eq!(serde_json::to_string(&State::Open).unwrap(), r#""Open""#);
    assert_eq!(
        serde_json::to_string(&State::Aborted {
            reason: Abort::Interrupted
        })
        .unwrap(),
        r#"{"Aborted":{"reason":"Interrupted"}}"#
    );
    assert_eq!(
        serde_json::to_string(&Stage::Open {
            class: Class::Regular
        })
        .unwrap(),
        r#"{"Open":{"class":"Regular"}}"#
    );
    assert_eq!(
        serde_json::to_string(&Stage::Aborted {
            reason: Abort::Budget
        })
        .unwrap(),
        r#"{"Aborted":{"reason":"Budget"}}"#
    );
}
