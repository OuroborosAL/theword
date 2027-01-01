//! `kernel::schema::value` 的浮点值域闸与 canonical 字节序四条判据。
//!
//! 全部用 `serde_json::from_str` 喂字面量构造，内存内断言：不触网、不触盘。
#![expect(
    clippy::unwrap_used,
    reason = "测试允许 unwrap；生产面由 workspace lints 拒绝"
)]

use kernel::schema::error::Error;
use kernel::schema::value::canonical_json;
use support::assert_matches;

/// 解析一个字面量 JSON（失败即测试失败）。
fn json(text: &str) -> serde_json::Value {
    serde_json::from_str(text).unwrap()
}

#[test]
fn tiny_nonzero_float_is_rejected() {
    // 0 < |x| < 1e-4：写成静默的 0.0 会让对不上的字节落盘，故显式失败。
    assert_matches!(canonical_json(&json(r#"{"x":1e-5}"#)), Err(Error(_)));
    assert_matches!(canonical_json(&json(r#"{"x":-1e-5}"#)), Err(Error(_)));
    assert_matches!(canonical_json(&json("[1e-5]")), Err(Error(_)));
    assert_matches!(canonical_json(&json(r#"{"a":{"b":2e-5}}"#)), Err(Error(_)));
}

#[test]
fn zero_and_in_range_floats_are_accepted() {
    // 零值不在闸内（闸是「非零且绝对值小于 1e-4」）；负零与零同值，同样放行。
    assert!(canonical_json(&json(r#"{"x":0.0}"#)).is_ok());
    assert!(canonical_json(&json(r#"{"x":-0.0}"#)).is_ok());
    assert!(canonical_json(&json(r#"{"x":0.001}"#)).is_ok());
    assert!(canonical_json(&json(r#"{"x":-2.5}"#)).is_ok());
    assert!(canonical_json(&json(r#"{"x":1}"#)).is_ok());
}

#[test]
fn non_finite_float_cannot_enter_the_value_tree() {
    // `serde_json::Value` 装不下非有限浮点：`Number::from_f64` 对 NaN / Infinity 返回
    // `None`，解析期也直接拒。故 canonical 侧的 `is_finite` 是防御分支，公开面上
    // 非有限值根本到不了闸口——这里把这条事实钉住。
    assert!(serde_json::Number::from_f64(f64::NAN).is_none());
    assert!(serde_json::Number::from_f64(f64::INFINITY).is_none());
    assert!(serde_json::from_str::<serde_json::Value>("NaN").is_err());
    // 越界浮点字面量：解析期拒收（`Err`）；万一解析器放行，则 canonical 的闸必须拒收。
    if let Ok(value) = serde_json::from_str::<serde_json::Value>("1e400") {
        assert_matches!(canonical_json(&value), Err(Error(_)));
    }
}

#[test]
fn keys_are_sorted_ascending() {
    let out = canonical_json(&json(r#"{"b":1,"a":2,"C":3}"#)).unwrap();
    assert_eq!(out, r#"{"C":3,"a":2,"b":1}"#);
    // 非 ASCII 键按码点升序（`é` < `中`）。
    let out = canonical_json(&json(r#"{"中":1,"é":2}"#)).unwrap();
    assert_eq!(out, r#"{"é":2,"中":1}"#);
}

#[test]
fn no_whitespace_in_output() {
    let out = canonical_json(&json(r#"{"a":[1,2],"b":{"c":3}}"#)).unwrap();
    assert_eq!(out, r#"{"a":[1,2],"b":{"c":3}}"#);
    assert!(!out.contains(' '));
    assert!(!out.contains('\n'));
    assert!(!out.contains('\t'));
}

#[test]
fn non_ascii_is_not_escaped() {
    let out = canonical_json(&json(r#"{"名":"子时"}"#)).unwrap();
    assert_eq!(out, "{\"名\":\"子时\"}");
    assert!(!out.contains("\\u"));
}

#[test]
fn no_trailing_newline() {
    let out = canonical_json(&json(r#"{"a":1}"#)).unwrap();
    assert!(!out.ends_with('\n'));
    assert_eq!(out, r#"{"a":1}"#);
}
