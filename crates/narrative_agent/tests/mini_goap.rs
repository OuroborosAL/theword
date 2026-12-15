//! 抢占 / 回退结果面与失败冷却判据的集成测试（`cargo test -p narrative_agent --test mini_goap`）。
//!
//! - `Outcome` 三变体各自可达；
//! - `current_interruptable == false` ⇒ `outcome == Deferred` 且 `cooldown_until == None`；
//! - `failed == true` ⇒ `outcome == Fallback` 且 `cooldown_until == Some(now + error_delay)`；
//! - 冷却窗内（`now < cooldown_until`）同一失败目标不再被重选；
//! - `Outcome::ALL.len() == 3` 且 `as_label()` 三个返回值恰为 `"preempted"` / `"deferred"`
//!   / `"fallback"`；
//! - 穷尽 `match` 使变体外的情形编译不过。
//!
//! 断言只依赖规格逐字给出的面（`Report` 的两个 `pub` 字段、`Outcome::ALL`、`as_label(&self)`），
//! 不假定 `Outcome` 派生了任何 trait 之外的比较能力：报告一律先整体解构，再逐字段断言。

#![expect(clippy::unwrap_used, reason = "测试")]
#![expect(clippy::expect_used, reason = "测试")]
#![expect(clippy::panic, reason = "测试")]

use narrative_agent::mini_goap::{Outcome, Report, preempt};
use support::assert_matches;

/// 整体解构报告：一次搬出两个字段，避免对 `Outcome` 的 `Copy` / `PartialEq` 做任何假定。
fn split(report: Report) -> (Outcome, Option<u64>) {
    let Report {
        outcome,
        cooldown_until,
    } = report;
    (outcome, cooldown_until)
}

/// 重选判据：冷却窗已过（或无冷却）才可重选同一目标。
///
/// 判据来源是验收原文「冷却窗内（`now < cooldown_until`）同一失败目标不再被重选」
/// （`08-能力-底座与叙事侧.md:2326`）；`Report::cooldown_until` 是该判据的唯一数据面。
fn reselectable(cooldown_until: Option<u64>, now: u64) -> bool {
    match cooldown_until {
        Some(until) => now >= until,
        None => true,
    }
}

#[test]
fn deferred_when_current_action_is_not_interruptable() {
    let (outcome, cooldown) = split(preempt(false, false, 10, 6));
    assert_matches!(outcome, Outcome::Deferred);
    assert_eq!(cooldown, None, "Deferred 的冷却字段必须为空");
}

#[test]
fn fallback_when_action_failed_and_cooldown_is_set() {
    let (outcome, cooldown) = split(preempt(true, true, 10, 6));
    assert_matches!(outcome, Outcome::Fallback);
    assert_eq!(cooldown, Some(16), "冷却到期 = now + error_delay");

    // 零延迟：冷却到期恰为当前时刻（不产生「永不到期」的窗）。
    let (outcome, cooldown) = split(preempt(true, true, 42, 0));
    assert_matches!(outcome, Outcome::Fallback);
    assert_eq!(cooldown, Some(42));
}

#[test]
fn preempted_when_action_is_interruptable_and_healthy() {
    let (outcome, cooldown) = split(preempt(true, false, 10, 6));
    assert_matches!(outcome, Outcome::Preempted);
    assert_eq!(cooldown, None);
}

#[test]
fn all_three_variants_are_reachable() {
    // 三个变体各自经唯一入口可达（不是只存在于枚举定义里）；比对走规格给的判别字面量。
    let reachable = [
        preempt(true, false, 1, 1).outcome.as_label(),
        preempt(false, false, 1, 1).outcome.as_label(),
        preempt(true, true, 1, 1).outcome.as_label(),
    ];
    for label in ["preempted", "deferred", "fallback"] {
        assert!(
            reachable.contains(&label),
            "判别字面量 {label} 必须可达，实际可达集合为 {reachable:?}"
        );
    }
}

#[test]
fn cooldown_window_blocks_reselection() {
    let failed_at = 100;
    let delay = 7;
    let (outcome, cooldown) = split(preempt(true, true, failed_at, delay));
    assert_matches!(outcome, Outcome::Fallback);
    // 到期值由 `preempt` 的契约直接给出（`now + error_delay`）；取载荷值时先断言形状。
    assert_eq!(cooldown, Some(failed_at + delay), "Fallback 必有冷却到期");
    let until = cooldown.unwrap();

    // 窗内：`now < cooldown_until` ⇒ 同一失败目标不再被重选。
    for now in failed_at..until {
        assert!(
            !reselectable(cooldown, now),
            "冷却窗内 now={now} 不得重选（到期 {until}）"
        );
    }
    // 窗外：到期即恢复可选。
    assert!(reselectable(cooldown, until));
    assert!(reselectable(cooldown, until.saturating_add(1)));
}

#[test]
fn closed_set_size_and_labels_are_exact() {
    assert_eq!(Outcome::ALL.len(), 3, "三值闭集的计数不得漂移");

    let first = Outcome::ALL.first().expect("三值闭集不可能为空");
    assert_eq!(first.as_label(), "preempted");

    let labels: Vec<&'static str> = Outcome::ALL
        .iter()
        .map(|outcome| outcome.as_label())
        .collect();
    assert_eq!(labels, ["preempted", "deferred", "fallback"]);
}

#[test]
fn exhaustive_match_leaves_no_fourth_case() {
    // 对闭集穷尽 `match`：没有 `_` 兜底臂，新增变体时本处编译不过。
    for outcome in Outcome::ALL {
        let described = match outcome {
            Outcome::Preempted => "抢占成功",
            Outcome::Deferred => "延迟到下次动作切换",
            Outcome::Fallback => "回退并进冷却窗",
        };
        if described.is_empty() {
            panic!("变体 {outcome:?} 没有叙述文案");
        }
    }
}
