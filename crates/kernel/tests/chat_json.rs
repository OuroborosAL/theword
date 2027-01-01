//! `Reply` 九字段三态：构造期不变式、读取器与字段闭集。
//!
//! 「九字段全私有 / 无 `Default` impl」是编译期性质，本文件只能以「序列化键集恰九键」
//! 这一运行期代理断言；不可达的两条编译期判据（读私有字段、造 `Default`）与第三条
//! （结构体字面量构造）以 `compile_fail` 文档测试固定在 `src/chat_json.rs` 的模块文档里。

use kernel::schema::chat_json::{Error, Note, Path, Reply, State, Usage};
use serde_json::value::RawValue;
use support::assert_matches;

/// 用字面量 JSON 造 `RawValue` 载荷；失败即测试失败（故返回 `Result`）。
///
/// 失败面映射到本 crate 的契约错误根 `kernel::schema::error::Error`（不是 serde_json 的
/// 错误类型）：测试面只认本 crate 的错误根。
fn raw(text: &str) -> Result<Box<RawValue>, kernel::schema::error::Error> {
    RawValue::from_string(text.to_string()).map_err(|e| kernel::schema::error::Error(e.to_string()))
}

/// 非默认的 usage 夹具。
fn usage() -> Usage {
    Usage {
        prompt_tokens: 12,
        completion_tokens: 7,
        total_tokens: 19,
    }
}

#[test]
fn ok_is_the_ok_state() -> Result<(), Box<dyn std::error::Error>> {
    let obj = raw("{\"verdict\":\"pass\"}")?;
    let reply = Reply::ok(
        obj,
        "raw model text",
        usage(),
        2,
        7,
        vec![Path {
            key: "verdict".into(),
            n: 3,
        }],
    );
    assert_matches!(reply.state(), State::Ok);
    assert_eq!(
        reply.obj().map(RawValue::get),
        Some("{\"verdict\":\"pass\"}")
    );
    Ok(())
}

#[test]
fn empty_is_the_empty_state_with_an_empty_object() {
    let reply = Reply::empty("nothing to say", usage(), 1);
    assert_matches!(reply.state(), State::Empty);
    assert_eq!(reply.obj().map(RawValue::get), Some("{}"));
}

#[test]
fn failed_without_notes_is_rejected_at_construction() {
    let result = Reply::failed(Vec::new(), "", Usage::default(), 1, 0);
    assert_matches!(result, Err(Error::FailedWithoutNotes));
}

#[test]
fn failed_with_notes_is_the_failed_state_without_object() -> Result<(), Box<dyn std::error::Error>>
{
    let reply = Reply::failed(
        vec![Note::Parse { at: 42 }],
        "unparsable",
        Usage::default(),
        3,
        0,
    )?;
    assert_matches!(reply.state(), State::Failed);
    assert!(reply.obj().is_none());
    Ok(())
}

#[test]
fn the_five_notes_are_constructible() {
    let notes = [
        Note::Parse { at: 1 },
        Note::SchemaMismatch {
            path: "$.verdict".to_string(),
        },
        Note::Truncated { got: 10, want: 20 },
        Note::RetryExhausted { attempts: 3 },
        Note::CapHit {
            key: "verdict".to_string(),
        },
    ];
    assert_eq!(notes.len(), 5);
}

#[test]
fn the_serialized_shape_is_exactly_nine_fields() -> Result<(), Box<dyn std::error::Error>> {
    let obj = raw("{}")?;
    let reply = Reply::ok(obj, "t", usage(), 1, 0, Vec::new());

    let value = serde_json::to_value(&reply)?;
    let map = value.as_object().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "Reply 的序列化结果不是对象",
        )
    })?;

    let mut keys: Vec<&str> = map.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "attempts", "cap_hits", "notes", "obj", "produced", "salvaged", "state", "text",
            "usage",
        ]
    );

    // 三态的落盘串是 snake_case。
    assert_eq!(
        map.get("state").and_then(serde_json::Value::as_str),
        Some("ok")
    );

    let usage_map = map
        .get("usage")
        .and_then(serde_json::Value::as_object)
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidData, "usage 不是对象"))?;
    let mut usage_keys: Vec<&str> = usage_map.keys().map(String::as_str).collect();
    usage_keys.sort_unstable();
    assert_eq!(
        usage_keys,
        ["completion_tokens", "prompt_tokens", "total_tokens"]
    );

    Ok(())
}

#[test]
fn usage_defaults_to_three_zero_slots() {
    let usage = Usage::default();
    assert_eq!(usage.prompt_tokens, 0);
    assert_eq!(usage.completion_tokens, 0);
    assert_eq!(usage.total_tokens, 0);
}
