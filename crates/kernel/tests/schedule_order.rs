//! 调度纯数学的判据集：组件序 / 预算五档 / 环序 / 事件队列。
//!
//! 零网络、零 IO、无 Fake（本格全是纯数学；夹具用内联字面量）。

#![expect(
    clippy::unwrap_used,
    reason = "测试允许 unwrap；生产面由 workspace lints 拒绝"
)]
#![expect(
    clippy::expect_used,
    reason = "测试允许 expect；生产面由 workspace lints 拒绝"
)]

use std::collections::HashMap;

use kernel::engine::clock::{Clock, HOURS_PER_ROUND};
use kernel::engine::schedule::{
    Config, Error, JUDGE_STEPS, Mode, Order, Queue, budget_for, component_order,
};
use kernel::schema::model::{Class, Part, Why};
use support::assert_matches;

/// 回合类五档（`Class` 是 L1 闭集，逐项列死，不拿闭集与自身比）。
const CLASSES: [Class; 5] = [
    Class::Regular,
    Class::Reaction,
    Class::Boost,
    Class::Director,
    Class::Attendee,
];

/// 五组件缺省序（`Part` 是 L1 闭集，逐项列死）。
fn default_parts() -> Vec<Part> {
    vec![
        Part::Perceive,
        Part::Judge,
        Part::Act,
        Part::Settle,
        Part::Reflect,
    ]
}

/// 基准配置：缺省序齐、预算五档齐（各档登记 `JUDGE_STEPS` 槽）、记账原因
/// `NotApplicable`。
fn base_config() -> Config {
    let slots = u32::try_from(JUDGE_STEPS).expect("判定步数落在 u32 值域");
    let mut budget_tiers = HashMap::new();
    for class in CLASSES {
        budget_tiers.insert(class, slots);
    }
    Config {
        component_order_default: default_parts(),
        component_order_per_class: HashMap::new(),
        budget_tiers,
        na_mode: Why::NotApplicable,
    }
}

#[test]
fn component_order_prefers_per_class_override() {
    let mut cfg = base_config();
    cfg.component_order_per_class
        .insert(Class::Boost, vec![Part::Act, Part::Settle]);

    assert_eq!(
        component_order(&cfg, Class::Boost).unwrap(),
        vec![Part::Act, Part::Settle]
    );
    // 未覆盖的类走缺省序。
    assert_eq!(
        component_order(&cfg, Class::Regular).unwrap(),
        default_parts()
    );
    assert_eq!(
        component_order(&cfg, Class::Attendee).unwrap(),
        default_parts()
    );
}

#[test]
fn component_order_empty_is_error() {
    let mut cfg = base_config();
    cfg.component_order_default = Vec::new();
    assert_matches!(component_order(&cfg, Class::Regular), Err(Error::Empty));

    // 覆盖序命中即用覆盖序；覆盖序为空也照用（不回落到缺省序），失败面仍是空。
    let mut cfg = base_config();
    cfg.component_order_per_class
        .insert(Class::Reaction, Vec::new());
    assert_matches!(component_order(&cfg, Class::Reaction), Err(Error::Empty));
}

#[test]
fn budget_for_returns_judge_steps_for_five_tiers() {
    let cfg = base_config();
    let expected = u32::try_from(JUDGE_STEPS).unwrap();
    assert_eq!(JUDGE_STEPS, 4);
    for class in CLASSES {
        assert_eq!(budget_for(&cfg, class).unwrap(), expected);
    }
}

#[test]
fn budget_for_unregistered_tier_reports_its_literal_name() {
    let mut cfg = base_config();
    cfg.budget_tiers.remove(&Class::Reaction);
    assert_matches!(
        budget_for(&cfg, Class::Reaction),
        Err(Error::NotRegistered { name }) if name == "Reaction"
    );
}

#[test]
fn ring_order_is_deterministic_and_peek_does_not_advance() {
    let mut order = Order::new(Mode::RoundRobin);
    order.add_actor("alpha").unwrap();
    order.add_actor("beta").unwrap();

    assert_eq!(order.next().unwrap(), "alpha");
    // 窥视不推游标：窥视到的仍是游标当前指向的那一位。
    assert_eq!(order.peek().unwrap(), "beta");
    // 若窥视推了游标，这里会回到 "alpha"。
    assert_eq!(order.next().unwrap(), "beta");
    assert_eq!(order.next().unwrap(), "alpha");

    let actors = order.actors();
    assert_eq!(actors.len(), 2);
    assert_eq!(actors[0], "alpha");
    assert_eq!(actors[1], "beta");
}

#[test]
fn ring_order_rejects_duplicate_and_unknown_actor() {
    let mut order = Order::new(Mode::RoundRobin);
    order.add_actor("alpha").unwrap();
    assert_matches!(
        order.add_actor("alpha"),
        Err(Error::DuplicateActor { name }) if name == "alpha"
    );
    assert_matches!(
        order.remove_actor("ghost"),
        Err(Error::NotRegistered { name }) if name == "ghost"
    );
}

#[test]
fn ring_order_empty_after_removing_last_actor() {
    let mut order = Order::new(Mode::RoundRobin);
    order.add_actor("alpha").unwrap();
    order.remove_actor("alpha").unwrap();
    assert_matches!(order.next(), Err(Error::Empty));
    assert_matches!(order.peek(), Err(Error::Empty));
}

#[test]
fn llm_mode_picks_with_injected_selector() {
    let mut order = Order::new(Mode::Llm);
    order.add_actor("alpha").unwrap();
    order.add_actor("beta").unwrap();

    let picked = order
        .next_by(|names: &[&str]| names.iter().copied().find(|n| *n == "beta"))
        .unwrap();
    assert_eq!(picked, "beta");

    // 选择器无可返回者 ⇒ 空错误（不返回空串）。
    assert_matches!(order.next_by(|_| None), Err(Error::Empty));
    // 选择器回了一个不在册的名字 ⇒ 不在册错误。
    assert_matches!(
        order.next_by(|_| Some("ghost")),
        Err(Error::NotRegistered { name }) if name == "ghost"
    );
}

#[test]
fn queue_dedupes_same_event_id() {
    let mut queue = Queue::new();
    queue.schedule(1.0, 10).unwrap();
    queue.schedule(1.0, 10).unwrap();

    assert_eq!(queue.pop_due(1.0), vec![10]);
    assert!(queue.pop_due(1.0).is_empty());
}

#[test]
fn queue_pops_only_due_events_in_insertion_order() {
    let mut queue = Queue::new();
    queue.schedule(1.0, 10).unwrap();
    queue.schedule(2.0, 11).unwrap();
    queue.schedule(3.0, 12).unwrap();

    // 只取 <= t 的；未到期的留在队里。
    assert_eq!(queue.pop_due(2.0), vec![10, 11]);
    assert_eq!(queue.pop_due(3.0), vec![12]);
    assert!(queue.pop_due(24.0).is_empty());
}

#[test]
fn jump_to_next_event_lands_on_event_or_advances_one_beat() {
    // 队非空：跳到队首事件的时刻。
    let mut clock = Clock::new(Some(1.0), 0).unwrap();
    let mut queue = Queue::new();
    queue.schedule(5.0, 21).unwrap();
    let hour = queue.jump_to_next_event(&mut clock).unwrap();
    assert_eq!(hour, Some(5.0));
    assert_eq!(clock.hour(), Some(5.0));

    // 队空：推进一拍。
    let mut clock = Clock::new(Some(1.0), 0).unwrap();
    let mut queue = Queue::new();
    let hour = queue.jump_to_next_event(&mut clock).unwrap();
    assert_eq!(hour, Some(1.0 + HOURS_PER_ROUND));
    assert_eq!(clock.hour(), Some(1.0 + HOURS_PER_ROUND));
}
