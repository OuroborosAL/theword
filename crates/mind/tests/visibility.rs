//! 逐角色可见性投影的用例：两个视角的 events 不同、并集等于原 log_tail 全集、返回借用切片。

#![expect(clippy::unwrap_used, reason = "测试")]

#[path = "support/mod.rs"]
mod fixtures;

use std::collections::BTreeSet;

use kernel::schema::model::Event;
use mind::adapter::adapter_worldsim::{Input, load_world};

#[test]
fn two_roles_see_different_events_and_their_union_covers_the_tail() {
    let mock = fixtures::mock_world::mock();
    let paths = fixtures::mock_world::write_mock_world("visibility", &mock);
    let view = load_world(Input {
        pack: Some(&paths.pack),
        events_path: Some(&paths.events),
        per_turn: None,
        strict: true,
    })
    .unwrap();

    // 返回类型是 `Vec<&Event>`（借出切片，不复制事件）。
    let left: Vec<&Event> = view.project_for("甲");
    let right: Vec<&Event> = view.project_for("乙");
    let left_ids: Vec<i64> = left.iter().map(|event| event.eid).collect();
    let right_ids: Vec<i64> = right.iter().map(|event| event.eid).collect();
    assert!(!left_ids.is_empty());
    assert!(!right_ids.is_empty());

    // 两个视角的 events 列表不同。
    assert_ne!(left_ids, right_ids);

    // 并集等于原 log_tail 全集。
    let mut union: BTreeSet<i64> = left_ids.iter().copied().collect();
    union.extend(right_ids.iter().copied());
    let mut tail: BTreeSet<i64> = BTreeSet::new();
    for slot in view.log_tail() {
        for tick in slot
            .actions
            .iter()
            .chain(slot.dialogue.iter())
            .chain(slot.non_dialogue_events.iter())
        {
            tail.insert(tick.eid);
        }
    }
    assert_eq!(union, tail);

    // 并集也等于事件全集。
    let all: BTreeSet<i64> = view.events().iter().map(|event| event.eid).collect();
    assert_eq!(union, all);
}
