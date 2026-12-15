//! 客户端闭集复核：三类违规各一条用例，出声是**类型化变体**而非消息串。
//!
//! 入参面：schema **文本** + 载荷**值**（运行期可构造，不提升、不 `Box::leak`）。
//! 全内存构造：不发网络、不起服务。

#![expect(clippy::unwrap_used, reason = "测试")]

use llm_client::grammar::{Violation, check_closed};
use serde_json::Value;
use support::assert_matches;

/// 复核用的 schema 文本（**测试夹具**）。
///
/// 生产侧各相的 schema 字面由 `app::wiring` 注入注册表（`Registry::new`），本模块
/// 与本测试都不内联「某位点的 schema」；夹具文本只服务本文件的复核用例。
const SCHEMA: &str = r#"{
  "type": "object",
  "required": ["kind", "text"],
  "properties": {
    "kind": { "type": "string", "enum": ["judge", "narrator"] },
    "text": { "type": "string" },
    "tags": { "type": "array", "maxItems": 2 }
  }
}"#;

/// 载荷：把 JSON 文本解析成值（`check_closed` 的入参面）。
fn payload(text: &str) -> Value {
    serde_json::from_str::<Value>(text).unwrap()
}

#[test]
fn missing_required_key_speaks_missing_required() {
    let err = check_closed(SCHEMA, &payload(r#"{"kind": "judge"}"#)).unwrap_err();
    assert_matches!(err, Violation::MissingRequired(name) if name == "text");
}

#[test]
fn value_outside_enum_speaks_not_in_enum() {
    let err = check_closed(SCHEMA, &payload(r#"{"kind": "other", "text": "hi"}"#)).unwrap_err();
    assert_matches!(err, Violation::NotInEnum { path, got } if path == "kind" && got == "other");
}

#[test]
fn too_many_items_speaks_too_many_items() {
    let err = check_closed(
        SCHEMA,
        &payload(r#"{"kind": "judge", "text": "hi", "tags": ["a", "b", "c"]}"#),
    )
    .unwrap_err();
    assert_matches!(
        err,
        Violation::TooManyItems { path, n: 3, cap: 2 } if path == "tags"
    );
}

#[test]
fn conforming_payload_passes_the_recheck() {
    let obj = payload(r#"{"kind": "narrator", "text": "hi", "tags": ["a", "b"]}"#);
    assert!(check_closed(SCHEMA, &obj).is_ok());
}

/// 载荷不是 JSON 对象 ⇒ 按「缺必填键」出声（视图有必填键时）。
#[test]
fn non_object_payload_speaks_missing_required() {
    let err = check_closed(SCHEMA, &payload("[1, 2]")).unwrap_err();
    assert_matches!(err, Violation::MissingRequired(name) if name == "kind");
}

/// schema 文本里没有复核覆盖的三个关键字 ⇒ 无可复核的约束 ⇒ 通过（不是文法解码器）。
#[test]
fn schema_without_closed_constraints_passes() {
    let obj = payload(r#"{"anything": 1}"#);
    assert!(check_closed(r#"{"type": "object"}"#, &obj).is_ok());
}
