//! 同 seed 二次建册闸：登记簿在调用方手里，闸不出声即重复建册。
#![expect(clippy::unwrap_used, reason = "测试")]

use kernel::engine::rng_book::{Error, Registry};
use support::assert_matches;

/// 同 seed 二次登记 ⇒ `Err(SeedReuse { seed, first_site })`，逐字段比对。
#[test]
fn same_seed_second_register_reports_seed_reuse() {
    let mut registry = Registry::default();
    let book = registry.register(42, "world.build").unwrap();
    assert_eq!(book.seed(), 42);

    let outcome = registry.register(42, "world.reload");
    assert_matches!(
        outcome,
        Err(Error::SeedReuse { seed, first_site })
            if seed == 42 && first_site == "world.build"
    );
}

/// 换 seed 后可登记。
#[test]
fn different_seed_can_register() {
    let mut registry = Registry::default();
    let _ = registry.register(42, "world.build").unwrap();

    let outcome = registry.register(43, "world.build");
    assert!(outcome.is_ok(), "换 seed 后必须可登记：{outcome:?}");
}

/// `reset_for_tests()` 后可再登记同 seed。
#[test]
fn reset_for_tests_allows_reregistering_same_seed() {
    let mut registry = Registry::default();
    let _ = registry.register(42, "world.build").unwrap();

    let outcome = registry.register(42, "world.reload");
    assert_matches!(outcome, Err(Error::SeedReuse { .. }));

    // 上面的 `outcome` 已被消费，登记簿的借用随之结束。
    registry.reset_for_tests();

    let outcome = registry.register(42, "world.reload");
    assert!(outcome.is_ok(), "reset 后必须可再登记同 seed：{outcome:?}");
}
