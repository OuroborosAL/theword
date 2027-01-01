//! 降级 kind 闭集、`Loud` 串名与 ctx 截断的判据。

use std::collections::{BTreeSet, HashSet};
use std::hash::Hash;
use std::path::Path;

use kernel::schema::consts::{Domain, Model};
use kernel::schema::port::{Ctx, Kind, Ledger, Loud, MAX_CTX, TRUNC_MARK};

/// 编译期判据：`Kind` 必须满足 `Ord`（账本计数的键要求 `Ord`）、`PartialOrd` 与 `Hash`。
fn assert_ord_hash<T: Ord + PartialOrd + Hash + Eq>() {}

#[test]
fn kind_has_twenty_seven_variants() {
    assert_eq!(Kind::ALL.len(), 27);
}

#[test]
fn kind_is_ord_and_hash() {
    assert_ord_hash::<Kind>();

    let mut ordered = BTreeSet::new();
    ordered.insert(Kind::LlmTimeout);
    let mut hashed = HashSet::new();
    hashed.insert(Kind::LlmTimeout);
    assert!(ordered.contains(&Kind::LlmTimeout));
    assert!(hashed.contains(&Kind::LlmTimeout));
}

#[test]
fn loud_display_uses_wire_name_not_variant_name() {
    let loud = Loud {
        kind: Kind::LlmTimeout,
        note: "连接超时".to_string(),
    };
    assert_eq!(loud.to_string(), "llm_timeout: 连接超时");
    // 不是 Rust 变体名。
    assert!(!loud.to_string().contains("LlmTimeout"));
}

#[test]
fn trunc_mark_is_four_chars_six_bytes() {
    assert_eq!(TRUNC_MARK.chars().count(), 4);
    assert_eq!(TRUNC_MARK.len(), 6);
}

#[test]
fn ctx_truncation_counts_chars() {
    let mut ledger = Ledger::new();
    // 多字节字符撑长 ctx：按字节切会 panic 且长度不等于上限。
    let long_dir = "字".repeat(MAX_CTX * 2);
    let ctx = Ctx {
        kind: Model::JudgeClassify,
        domain: Domain::Decon,
        run_dir: Some(Path::new(&long_dir)),
    };
    ledger.degrade(Kind::LlmTimeout, ctx, "超时");

    let rows: Vec<String> = ledger.tail().map(|entry| entry.ctx.clone()).collect();
    assert_eq!(rows.len(), 1);
    let text = &rows[0];
    // 截断结果恰落在字符上限上（按 `chars()` 计，不是字节）。
    assert_eq!(text.chars().count(), MAX_CTX);
    assert!(text.ends_with(TRUNC_MARK));
    // 没有半个多字节字符：Rust 字符串恒为合法 UTF-8，截断只可能落在字符边界上。
    assert!(!text.contains('\u{FFFD}'));
}
