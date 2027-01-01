//! 错误根 trait 与错误分类的判据。

use kernel::schema::port::{Class, Error, Kind, Loud};
use support::assert_matches;

/// 错误根实例化清单：本 crate 名下的 `port::Loud` 实现错误根 trait
/// （`01-契约与错误面.md` §3.2.2「每个 crate 自带一条」）。
fn assert_project_error<E: Error>() {}

#[test]
fn loud_implements_project_error() {
    assert_project_error::<Loud>();
}

#[test]
fn class_has_four_variants() {
    // 穷尽 match：删任一分支即编译不过（闭集不加 `#[non_exhaustive]`）。
    fn classify(class: Class) -> &'static str {
        match class {
            Class::Value => "value",
            Class::Type => "type",
            Class::Runtime => "runtime",
            Class::Other => "other",
        }
    }
    assert_eq!(classify(Class::Value), "value");
    assert_eq!(classify(Class::Type), "type");
    assert_eq!(classify(Class::Runtime), "runtime");
    assert_eq!(classify(Class::Other), "other");
}

#[test]
fn loud_class_is_always_runtime() {
    let loud = Loud {
        kind: Kind::JsonCallError,
        note: "坏 JSON".to_string(),
    };
    assert_eq!(loud.class(), Class::Runtime);
    assert_matches!(loud.class(), Class::Runtime);
}

#[test]
fn loud_display_uses_wire_name() {
    let loud = Loud {
        kind: Kind::LlmTimeout,
        note: "超时".to_string(),
    };
    assert_eq!(loud.to_string(), "llm_timeout: 超时");
    // 不是 Rust 变体名。
    assert!(!loud.to_string().contains("LlmTimeout"));
}
