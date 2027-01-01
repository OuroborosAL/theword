#![expect(clippy::unwrap_used, reason = "测试")]

//! `material_pack::Field` 手写 `Deserialize` 的执行面用例（规格 §3 `material_pack.rs` 闸 10）。
//!
//! 生产侧的 `unmapped` 恒为空（`kernel::store::pack_export` 只装配成功投影），故这条手写 impl
//! 与它的未知键错误分支在生产路径上零执行。本文件补两例把它跑起来：
//! 一例 `unmapped` 非空的 round-trip（还原后仍是同一 `&'static str`），一例未知字段名在
//! 反序列化期被拒。

use kernel::schema::material_pack::{Anxiety, Authority, Debt, Field, Index, Needs, Persona, Row};
use serde_json::json;

/// 驱力面（4 键）。
fn needs() -> Needs {
    Needs {
        libido_supply: 0.5,
        narcissistic_supply: 0.5,
        safety: 0.5,
        superego_pressure: 0.2,
    }
}

/// 人格面（6 必填 + 2 可选）。
fn persona() -> Persona {
    Persona {
        freud_id: String::from("id-1"),
        freud_core_conflict: String::from("冲突"),
        freud_defenses: vec![String::from("否认")],
        jung_archetype: String::from("原型"),
        jung_individuation_stage: String::from("阶段"),
        consistency_rules: vec![String::from("规则")],
        freud_superego: None,
        jung_shadow: None,
    }
}

/// 角色行（16 键）。
fn row() -> Row {
    Row {
        name: String::from("甲"),
        alive: true,
        location: String::from("厅"),
        needs: Some(needs()),
        anxiety: Some(Anxiety::Calm),
        aggression: Some(0.1),
        persona: Some(persona()),
        goals: vec![String::from("目标")],
        psyche: json!({ "mood": "平静" }),
        orders: Vec::new(),
        reflections: Vec::new(),
        trajectory: Vec::new(),
        debts: vec![Debt {
            who: String::from("乙"),
            amount: 1.0,
            reason: String::from("旧账"),
        }],
        whispers: Vec::new(),
        state_authority: Authority::Simulation,
        psyche_authority: Authority::Simulation,
    }
}

/// 索引面（13 键）：`unmapped` 非空（一条投影丢失明细，字段名取角色行键面里的静态名）。
fn index_with_unmapped() -> Index {
    Index {
        n_agents: 1,
        n_events: 0,
        n_edges: 0,
        n_atoms: 0,
        n_turns: 0,
        turn_from: 1,
        turn_to: 1,
        eid_from: 1,
        eid_to: 1,
        per_turn: None,
        truncated: false,
        unmapped: vec![Field {
            row: row(),
            field: "name",
            count: 2,
        }],
        read_reports: Vec::new(),
    }
}

#[test]
fn unmapped_field_round_trip_keeps_the_same_static_str() {
    let index = index_with_unmapped();
    let text = serde_json::to_string(&index).unwrap();
    let restored: Index = serde_json::from_str(&text).unwrap();
    assert_eq!(restored.unmapped.len(), 1);
    assert_eq!(restored.unmapped[0].count, 2);
    // 还原出的 `field` 仍落在角色行 16 键键面里，且与还原前是同一个键。
    assert_eq!(restored.unmapped[0].field, "name");
    assert_eq!(restored.unmapped[0].field, index.unmapped[0].field);
    // 两次还原取到的是同一份 `&'static str`（静态键面项，不是每次新建的堆串）。
    let again: Index = serde_json::from_str(&text).unwrap();
    assert!(std::ptr::eq(
        restored.unmapped[0].field.as_ptr(),
        again.unmapped[0].field.as_ptr()
    ));
}

#[test]
fn unknown_unmapped_field_name_is_rejected_at_deserialize() {
    let index = index_with_unmapped();
    let mut value = serde_json::to_value(&index).unwrap();
    value["unmapped"][0]["field"] = json!("not_a_row_key");
    let err = serde_json::from_value::<Index>(value).unwrap_err();
    assert!(
        err.to_string().contains("unknown row field"),
        "unexpected error: {err}"
    );
}
