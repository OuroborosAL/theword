//! 行动概率查询表的用例。
//!
//! 覆盖：
//!
//! 1. `query_action_probability` 对同一 `Table` 两次调用逐字段相等；
//! 2. 优先消费 `Behavior` 池；无行为样本时回退 `Verdict` 池；
//! 3. 无匹配 / 数据不足时 `n == 0`（正常返回，不是错误）；
//! 4. `tally` 按行动计数排序取前 5，百分比保留一位小数；
//! 5. `Pool` 只有两个变体且 `match` 穷尽；
//! 6. `Ledger::probabilities()` 与账本追加路径同源（追加一条后立即反映）。
//!
//! 建表路径：规格未给 `Table` 的公开构造器或公开追加口（spec:203 只有空结构，
//! 写面由台账侧的 `Ledger::record` 承担，spec:261），故本文件的样本行一律经
//! `Ledger::{record, record_behavior, record_verdict}` 追加，表从
//! `Ledger::probabilities()` 取——不发明规格没有的公开接口。
//!
//! 零 HTTP：本片不发请求，样本行全部在测试内构造。

#![expect(clippy::unwrap_used, reason = "测试")]

use narrative_core::cognition::probability::Row;
use narrative_core::cognition::{Ledger, Pool, query_action_probability, tally};
use support::assert_matches;

/// 构造一份只有行为样本的台账。
fn behavior_ledger() -> Ledger {
    let mut ledger = Ledger::default();
    ledger.record_behavior("柳娘", "柳娘在官府被质问", "沉默");
    ledger.record_behavior("柳娘", "柳娘在官府被质问", "沉默");
    ledger.record_behavior("柳娘", "柳娘在街头被拦住", "拔刀");
    ledger.record_behavior("沈砚", "沈砚在官府被质问", "辩解");
    ledger
}

/// 构造一份只有判定串样本的台账。
fn verdict_ledger() -> Ledger {
    let mut ledger = Ledger::default();
    ledger.record_verdict("退让");
    ledger.record_verdict("退让");
    ledger.record_verdict("反抗");
    ledger
}

/// 一条行为样本行（`Row` 的字段面全 `pub`，spec:222）。
fn behavior_row(action: &str) -> Row {
    Row {
        pool: Pool::Behavior,
        agent: String::from("柳娘"),
        situation: String::from("柳娘在官府被质问"),
        action: action.to_owned(),
        verdict: String::new(),
    }
}

#[test]
fn same_table_twice_yields_identical_query() {
    let ledger = behavior_ledger();
    let table = ledger.probabilities();
    let first = query_action_probability(table, &[], &[], "", "");
    let second = query_action_probability(table, &[], &[], "", "");
    assert_eq!(first, second);
    assert_eq!(first.n, 4);
    assert_matches!(first.pool, Pool::Behavior);
}

#[test]
fn filters_are_deterministic_too() {
    let ledger = behavior_ledger();
    let table = ledger.probabilities();
    let first = query_action_probability(table, &["被质问"], &[], "官府", "柳娘");
    let second = query_action_probability(table, &["被质问"], &[], "官府", "柳娘");
    assert_eq!(first, second);
    // 过滤到柳娘在官府的两条「沉默」。
    assert_eq!(first.n, 2);
    let top = first.actions.first().unwrap();
    assert_eq!(top.action, "沉默");
    assert_eq!(top.pct, 100.0);
}

#[test]
fn behavior_pool_wins_when_both_pools_have_samples() {
    let mut ledger = behavior_ledger();
    ledger.record_verdict("退让");
    let query = query_action_probability(ledger.probabilities(), &[], &[], "", "");
    assert_matches!(query.pool, Pool::Behavior);
    assert_eq!(query.n, 4);
}

#[test]
fn falls_back_to_verdict_pool_without_behavior_samples() {
    let ledger = verdict_ledger();
    let query = query_action_probability(ledger.probabilities(), &[], &[], "", "");
    assert_matches!(query.pool, Pool::Verdict);
    assert_eq!(query.n, 3);
    assert_eq!(
        query.actions.first().map(|pct| pct.action.as_str()),
        Some("退让")
    );
    // 2 / 3 = 66.66… → 一位小数 66.7。
    assert_eq!(query.actions.first().map(|pct| pct.pct), Some(66.7));
}

#[test]
fn empty_table_returns_zero_samples() {
    let ledger = Ledger::default();
    let query =
        query_action_probability(ledger.probabilities(), &["认可"], &["压抑"], "背叛", "柳娘");
    assert_eq!(query.n, 0);
    assert!(query.actions.is_empty());
}

#[test]
fn tally_keeps_only_the_top_five_actions() {
    let plan = [
        ("a", 6_u32),
        ("b", 5),
        ("c", 4),
        ("d", 3),
        ("e", 2),
        ("f", 1),
    ];
    let mut ledger = Ledger::default();
    for (action, count) in plan {
        for _ in 0..count {
            ledger.record(behavior_row(action));
        }
    }
    let query = tally(ledger.rows(), Pool::Behavior);
    assert_eq!(query.n, 21);
    assert_eq!(query.actions.len(), 5, "排序后只取前 5 条");
    let actions: Vec<&str> = query
        .actions
        .iter()
        .map(|pct| pct.action.as_str())
        .collect();
    assert_eq!(actions, ["a", "b", "c", "d", "e"]);
    // 6 / 21 = 28.571… → 一位小数 28.6。
    assert_eq!(query.actions.first().map(|pct| pct.pct), Some(28.6));
}

#[test]
fn tally_counts_verdicts_for_the_verdict_pool() {
    let ledger = verdict_ledger();
    let query = tally(ledger.rows(), Pool::Verdict);
    assert_eq!(query.n, 3);
    assert_matches!(query.pool, Pool::Verdict);
    assert_eq!(
        query.actions.first().map(|pct| pct.action.as_str()),
        Some("退让")
    );
    assert_eq!(query.actions.first().map(|pct| pct.pct), Some(66.7));
}

#[test]
fn tally_skips_rows_without_a_counting_key() {
    let rows = [behavior_row("")];
    let query = tally(&rows, Pool::Behavior);
    assert_eq!(query.n, 0);
    assert!(query.actions.is_empty());
}

#[test]
fn pool_has_exactly_two_variants_and_matches_exhaustively() {
    fn label(pool: Pool) -> &'static str {
        match pool {
            Pool::Behavior => "behavior",
            Pool::Verdict => "verdict",
        }
    }
    assert_eq!(label(Pool::Behavior), "behavior");
    assert_eq!(label(Pool::Verdict), "verdict");
    assert_ne!(Pool::Behavior, Pool::Verdict);
}

#[test]
fn probabilities_reflect_each_append_immediately() {
    let mut ledger = Ledger::default();
    assert_eq!(
        query_action_probability(ledger.probabilities(), &[], &[], "", "").n,
        0
    );
    ledger.record_behavior("柳娘", "柳娘在官府被质问", "沉默");
    assert_eq!(
        query_action_probability(ledger.probabilities(), &[], &[], "", "").n,
        1
    );
    ledger.record_behavior("柳娘", "柳娘在官府被质问", "沉默");
    let query = query_action_probability(ledger.probabilities(), &[], &[], "", "");
    assert_eq!(query.n, 2);
    assert_eq!(query.actions.first().map(|pct| pct.pct), Some(100.0));
    // 读出面与追加路径同源（顺序即追加顺序）。
    assert_eq!(ledger.rows().len(), 2);
}
