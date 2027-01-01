//! 降级账本的计数、硬失败与 ctx 截断判据。

use std::collections::BTreeMap;
use std::path::Path;

use kernel::schema::consts::{Domain, Model};
use kernel::schema::port::{Ctx, Kind, Ledger, Loud, MAX_CTX, Ns, Sink};

#[test]
fn kind_has_twenty_seven_variants() {
    // 契约表 01:319：这条判据落在 `--test degrade` 目标上——kind 表不增不减。
    assert_eq!(Kind::ALL.len(), 27);
}

#[test]
fn kind_works_as_btreemap_key() {
    let mut counts: BTreeMap<Kind, u32> = BTreeMap::new();
    *counts.entry(Kind::JsonCallError).or_insert(0) += 1;
    *counts.entry(Kind::JsonCallError).or_insert(0) += 1;
    assert_eq!(counts.get(&Kind::JsonCallError), Some(&2));
}

#[test]
fn sink_fail_returns_loud_without_panic() {
    let mut ledger = Ledger::new();
    let ctx = Ctx {
        kind: Model::JudgeClassify,
        domain: Domain::Storygen,
        run_dir: None,
    };
    // 硬失败面：返回错误值，不 panic。
    let loud: Loud = Sink::fail(&mut ledger, Kind::JudgeVoteFailed, ctx, "票数不足");
    assert_eq!(loud.kind, Kind::JudgeVoteFailed);
    assert_eq!(loud.note, "票数不足");
    // 先记账：计数一条、明细一条。
    assert_eq!(
        ledger
            .counts()
            .get(&(Ns::Degrade.as_str(), Kind::JudgeVoteFailed)),
        Some(&1)
    );
    assert_eq!(ledger.tail().count(), 1);
}

#[test]
fn ctx_truncated_to_exact_char_limit() {
    let mut ledger = Ledger::new();
    let long_dir = "汉".repeat(MAX_CTX + 10);
    let ctx = Ctx {
        kind: Model::JudgeClassify,
        domain: Domain::Decon,
        run_dir: Some(Path::new(&long_dir)),
    };
    ledger.degrade(Kind::LlmTimeout, ctx, "超时");

    let rows: Vec<String> = ledger.tail().map(|entry| entry.ctx.clone()).collect();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].chars().count(), MAX_CTX);
}

#[test]
fn tick_counts_without_detail_rows() {
    let mut ledger = Ledger::new();
    ledger.tick(Kind::StoreCorruptRow, 3);
    assert_eq!(
        ledger
            .counts()
            .get(&(Ns::Tick.as_str(), Kind::StoreCorruptRow)),
        Some(&3)
    );
    // 纯计数出口：不出明细。
    assert_eq!(ledger.tail().count(), 0);
}
