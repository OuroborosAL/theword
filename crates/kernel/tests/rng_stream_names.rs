//! 流名闭集消费面：只读视图、闭集外流名一律拒。
#![expect(clippy::unwrap_used, reason = "测试")]

use kernel::engine::rng_book::{self, Book, Error};
use support::assert_matches;

/// 闭集六项：测试逐项断言这张字面表，不拿视图与自身源比对。
const WANTED: [&str; 6] = ["schedule", "economy", "crowd", "weather", "space", "test"];

/// 只读视图：返回类型是 `&'static [&'static str]`，调用方拿不到 `&mut` 入口。
#[test]
fn stream_names_is_static_readonly_view_of_six_names() {
    let names: &'static [&'static str] = rng_book::stream_names();
    assert_eq!(names.len(), 6);
    for (index, name) in names.iter().enumerate() {
        assert_eq!(*name, WANTED[index], "第 {index} 项流名不符");
    }
}

/// 闭集外流名一律拒：`Book::stream("combat")` ⇒ `Err(UnknownStream)`。
#[test]
fn stream_outside_closed_set_is_rejected() {
    let mut book = Book::new(42);
    let outcome = book.stream("combat");
    assert_matches!(
        outcome,
        Err(Error::UnknownStream(name)) if name == "combat"
    );
}

/// 带闭集外流名的 `set_state` 一律拒，且原状态不变。
#[test]
fn set_state_with_outside_stream_name_is_rejected() {
    let mut book = Book::new(42);
    book.stream("schedule").unwrap();
    let good = book.get_state();

    let mut bad = good.clone();
    bad.streams.insert("combat".to_string(), vec![0u32; 625]);
    assert_matches!(
        book.set_state(&bad),
        Err(Error::UnknownStream(name)) if name == "combat"
    );

    // 失败后状态原样不变（全或无）。
    assert_eq!(book.get_state(), good);
}
