//! `llm_client::budget` 的装箱语义与预算面测试（纯计算，零网络）。

use llm_client::budget::{Quota, Scope, chunk_by_chars};
use support::assert_matches;

/// 连续装箱保序：批次按输入序切分，展平后与输入同序。
#[test]
fn chunk_keeps_order() {
    let items = [10usize, 20, 10, 20, 10];
    let batches = chunk_by_chars(&items, |v: &usize| *v, 50);

    assert_eq!(batches, vec![vec![10usize, 20, 10], vec![20, 10]]);
    let flat: Vec<usize> = batches.iter().flatten().copied().collect();
    assert_eq!(flat, items.to_vec());
}

/// 单条超预算自成一批且不丢弃：超预算的单条独占一批，总条数守恒。
#[test]
fn oversized_item_gets_own_batch_and_nothing_is_dropped() {
    let items = [1usize, 100, 2];
    let batches = chunk_by_chars(&items, |v: &usize| *v, 10);

    assert_eq!(batches, vec![vec![1usize], vec![100], vec![2]]);
    let total: usize = batches.iter().map(|b| b.len()).sum();
    assert_eq!(total, items.len());
}

/// 零成本条按 `max(1, n)` 计：三条零成本条在预算 2 下切两箱（`decon/budget.py:268`）。
#[test]
fn zero_cost_item_counts_as_one() {
    let items = [0usize, 0, 0];
    let batches = chunk_by_chars(&items, |v: &usize| *v, 2);

    assert_eq!(batches, vec![vec![0usize, 0], vec![0]]);
}

/// 空输入 ⇒ 空批次序列（无空箱）。
#[test]
fn empty_input_yields_no_batches() {
    let items: [usize; 0] = [];
    let batches = chunk_by_chars(&items, |v: &usize| *v, 50);

    assert!(batches.is_empty());
}

/// 预算面：输出预算 = 发送预算 + 预期线；票面与描述面同源（同一档、同一数值）。
#[test]
fn output_budget_is_send_plus_expect() {
    let budget = Quota::new(Scope::Derived, 4000, 1024);

    assert_eq!(budget.send_chars(), 4000);
    assert_eq!(budget.expect_chars(), 1024);
    assert_eq!(budget.output_chars(), 5024);
    assert_matches!(budget.scope(), Scope::Derived);
    assert_matches!(budget.ticket(), Some(ticket) if ticket.output_chars() == 5024);
}

/// 零输出预算不出票（票面为零的票是空票）。
#[test]
fn zero_output_budget_has_no_ticket() {
    let budget = Quota::new(Scope::Explicit, 0, 0);

    assert_eq!(budget.output_chars(), 0);
    assert_matches!(budget.ticket(), None);
}
