//! canonical JSON 字节序四组用例：键序 / 分隔 / 非 ASCII / 浮点格式。
//!
//! 全部用 `serde_json::from_str` 喂字面量构造，内存内断言：不触网、不触盘。
#![expect(
    clippy::unwrap_used,
    reason = "测试允许 unwrap；生产面由 workspace lints 拒绝"
)]

use kernel::schema::value::canonical_json;

/// 解析一个字面量 JSON（失败即测试失败）。
fn json(text: &str) -> serde_json::Value {
    serde_json::from_str(text).unwrap()
}

#[test]
fn key_order_is_codepoint_ascending() {
    let out = canonical_json(&json(r#"{"b":1,"a":2,"B":3,"A":4}"#)).unwrap();
    assert_eq!(out, r#"{"A":4,"B":3,"a":2,"b":1}"#);
    // 非 ASCII 键同样按码点升序（`é` < `中`）。
    let out = canonical_json(&json(r#"{"中":1,"é":2,"a":3}"#)).unwrap();
    assert_eq!(out, r#"{"a":3,"é":2,"中":1}"#);
    // 嵌套对象同样排键。
    let out = canonical_json(&json(r#"{"z":{"y":1,"x":2}}"#)).unwrap();
    assert_eq!(out, r#"{"z":{"x":2,"y":1}}"#);
}

#[test]
fn separators_are_comma_and_colon_without_spaces() {
    let out = canonical_json(&json(r#"{"b":[1,2],"a":{"c":3}}"#)).unwrap();
    assert_eq!(out, r#"{"a":{"c":3},"b":[1,2]}"#);
    assert!(!out.contains(' '));
    assert!(!out.contains('\n'));
    assert!(!out.contains('\r'));
    assert!(!out.contains('\t'));
    // 数组保序（数组不是闭集，不排键）。
    let out = canonical_json(&json(r#"[3,1,2]"#)).unwrap();
    assert_eq!(out, "[3,1,2]");
}

#[test]
fn non_ascii_is_raw_utf8_and_control_chars_stay_escaped() {
    let out = canonical_json(&json(r#"{"时辰":"子时"}"#)).unwrap();
    assert_eq!(out, "{\"时辰\":\"子时\"}");
    assert!(!out.contains("\\u"));
    // 控制字符仍按 JSON 规则转义（转义由 serde_json 承担，canonical 不另写一份）。
    let out = canonical_json(&json(r#"{"a":"x\ny"}"#)).unwrap();
    assert_eq!(out, r#"{"a":"x\ny"}"#);
}

#[test]
fn float_format_is_serde_json_ryu() {
    // 浮点格式与 serde_json 逐字节一致（全项目唯一序列化器的口径）。
    let out = canonical_json(&json(r#"{"a":1.5,"b":2.0,"c":-0.25}"#)).unwrap();
    assert_eq!(out, r#"{"a":1.5,"b":2.0,"c":-0.25}"#);
    // 整数不带小数点。
    let out = canonical_json(&json(r#"{"a":42}"#)).unwrap();
    assert_eq!(out, r#"{"a":42}"#);
    // 布尔与 null 的字面。
    let out = canonical_json(&json(r#"{"a":true,"b":null}"#)).unwrap();
    assert_eq!(out, r#"{"a":true,"b":null}"#);
}
