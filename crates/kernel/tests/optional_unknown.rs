#![expect(clippy::unwrap_used, reason = "测试")]

//! 未知即缺失：小时与角色数值缺失时不写、不报错；必填键缺失仍拒收。

use kernel::schema::material_pack::{Authority, Row};
use kernel::schema::model::When;

#[test]
fn absent_hour_validates_and_is_not_serialized() {
    let when = When {
        turn: 3,
        hour: None,
        tick: 7,
        day: None,
    };
    assert!(when.validate().is_ok());
    let text = serde_json::to_string(&when).unwrap();
    assert!(!text.contains("hour"), "{text}");
}

#[test]
fn present_hour_is_still_range_checked() {
    let when = When {
        turn: 0,
        hour: Some(25.0),
        tick: 0,
        day: None,
    };
    assert!(when.validate().is_err());
}

#[test]
fn row_without_numeric_fields_round_trips_without_those_keys() {
    let row = Row {
        name: "甲".into(),
        alive: true,
        location: "客栈".into(),
        needs: None,
        anxiety: None,
        aggression: None,
        persona: None,
        goals: vec![],
        psyche: serde_json::json!({}),
        orders: vec![],
        reflections: vec![],
        trajectory: vec![],
        debts: vec![],
        whispers: vec![],
        state_authority: Authority::Deconstruct,
        psyche_authority: Authority::Deconstruct,
    };
    let text = serde_json::to_string(&row).unwrap();
    for key in ["needs", "anxiety", "aggression", "persona"] {
        assert!(
            !text.contains(&format!("\"{key}\"")),
            "{key} leaked: {text}"
        );
    }
    let back: Row = serde_json::from_str(&text).unwrap();
    assert!(back.needs.is_none() && back.persona.is_none());
}
