//! 计划面与名册的验收用例（`specs/world_asm.md` §3「turn.rs」测试清单的计划面条；
//! 总纲 `04-世界推演.md:198`–`:235`）。
//!
//! 纪律：名册外的名字逐个报出（先 `who` 后 `others`）；空名册在构造期被拒；
//! `Kind` 只有两值；五个只读访问器与构造入参逐字相等。

#![expect(clippy::unwrap_used, reason = "测试")]

use support::assert_matches;
use world::asm::turn::{Kind, Plan, Roster, Snag, Vacant};

/// 在册名册（两个角色）。
fn roster() -> Roster {
    Roster::new(vec!["甲".to_string(), "乙".to_string()]).unwrap()
}

#[test]
fn empty_roster_is_rejected_at_construction() {
    let err = Roster::new(Vec::new()).unwrap_err();
    assert_matches!(err, Vacant::Empty);
}

#[test]
fn plan_validate_rejects_a_who_outside_the_roster() {
    let roster = roster();
    let plan = Plan::new("丙", Kind::Act, "推门而入", Vec::new(), None);
    let err = plan.validate(&roster).unwrap_err();
    assert_matches!(err, Snag::NotInRoster { .. });
    match err {
        Snag::NotInRoster { name } => assert_eq!(name, "丙"),
    }
}

#[test]
fn plan_validate_rejects_each_other_outside_the_roster() {
    let roster = roster();
    let plan = Plan::new(
        "甲",
        Kind::Speech,
        "问乙",
        vec!["乙".to_string(), "丙".to_string()],
        None,
    );
    let err = plan.validate(&roster).unwrap_err();
    assert_matches!(err, Snag::NotInRoster { .. });
    match err {
        Snag::NotInRoster { name } => assert_eq!(name, "丙"),
    }
}

#[test]
fn plan_validate_accepts_a_fully_rostered_plan() {
    let roster = roster();
    let plan = Plan::new("甲", Kind::Act, "推门而入", vec!["乙".to_string()], Some(7));
    plan.validate(&roster).unwrap();
}

#[test]
fn kind_is_a_two_value_closed_set() {
    assert_eq!(Kind::ALL.len(), 2);
    for kind in Kind::ALL.iter().copied() {
        match kind {
            Kind::Act | Kind::Speech => {}
        }
    }
}

#[test]
fn plan_accessors_match_the_constructor_arguments() {
    let others = vec!["乙".to_string(), "丙".to_string()];
    let plan = Plan::new("甲", Kind::Speech, "问乙", others.clone(), Some(42));
    assert_eq!(plan.who(), "甲");
    assert_eq!(plan.kind(), Kind::Speech);
    assert_eq!(plan.action(), "问乙");
    assert_eq!(plan.others(), others.as_slice());
    assert_eq!(plan.cause_id(), Some(42));
}
