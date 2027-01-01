//! `llm::parse` 的置信解析单源 / 文本容错 / JSON 抢救测试（纯函数，零网络）。

#![expect(clippy::unwrap_used, reason = "测试")]

use llm::parse::{conf_of, salvage_truncated_json, strip_fence};
use serde_json::Value;
use support::assert_matches;

/// `conf_of` 合法串：解析出的值原样返回（数值通路不钳制，`0` 就是 `0`）。
#[test]
fn conf_of_parses_valid_number() {
    assert_eq!(conf_of("0.82", 0.5), 0.82);
    assert_eq!(conf_of(" 0.25 ", 0.5), 0.25);
    assert_eq!(conf_of("0", 0.5), 0.0);
}

/// `conf_of` 空串：解析不出 ⇒ 回缺省。
#[test]
fn conf_of_empty_falls_back_to_default() {
    assert_eq!(conf_of("", 0.5), 0.5);
    assert_eq!(conf_of("   ", 0.75), 0.75);
}

/// `conf_of` 非有限值：`NaN` / `inf` 一律回缺省。
#[test]
fn conf_of_non_finite_falls_back_to_default() {
    assert_eq!(conf_of("NaN", 0.5), 0.5);
    assert_eq!(conf_of("inf", 0.5), 0.5);
    assert_eq!(conf_of("-inf", 0.25), 0.25);
}

/// `conf_of` 缺省值：非数值串（坏值）⇒ 回缺省。
#[test]
fn conf_of_bad_value_falls_back_to_default() {
    assert_eq!(conf_of("high", 0.5), 0.5);
    assert_eq!(conf_of("0.8x", 0.5), 0.5);
}

/// `strip_fence` 无围栏：正文即整段（只剥首尾空白）。
#[test]
fn strip_fence_without_fence_returns_body() {
    assert_eq!(strip_fence("{\"a\": 1}"), "{\"a\": 1}");
    assert_eq!(strip_fence("  {\"a\": 1}\n"), "{\"a\": 1}");
}

/// `strip_fence` 有围栏：` ```json ` 与 ` ``` ` 两种围栏都只留 JSON 本体。
#[test]
fn strip_fence_removes_fence_and_keeps_json_body() {
    assert_eq!(strip_fence("```json\n{\"a\": 1}\n```"), "{\"a\": 1}");
    assert_eq!(strip_fence("```\n{\"a\": 1}\n```"), "{\"a\": 1}");
    assert_eq!(strip_fence("```json\r\n{\"a\": 1}\r\n```"), "{\"a\": 1}");
}

/// `strip_fence` 围栏不成对：原样返回，一个字符都不吞。
#[test]
fn strip_fence_unpaired_returns_original_text() {
    let raw = "```json\n{\"a\": 1}";
    assert_eq!(strip_fence(raw), raw);
}

/// `strip_fence` 正文 JSON 字符串内含字面 triple backticks 时不被提前截断。
#[test]
fn strip_fence_keeps_triple_backticks_inside_json_string() {
    let raw = "```json\n{\"code\": \"```rs\\nfn f() {}\\n```\"}\n```";
    assert_eq!(strip_fence(raw), "{\"code\": \"```rs\\nfn f() {}\\n```\"}");
}

/// 未闭合根值不得把已闭合的嵌套内层值提升为根答复。
#[test]
fn salvage_rejects_unclosed_root_instead_of_nested_fragment() {
    let text = "{\"summary\": \"ok\", \"detail\": {\"x\": 1}, \"tail\": \"cut";
    assert_matches!(salvage_truncated_json(text), None);
    assert_matches!(
        salvage_truncated_json("{\"cause\": \"hello\", \"meta\": {\"cause\": \"WRONG\"}"),
        None
    );
}

/// 已是合法 JSON 时不剥围栏，避免 pretty JSON 字符串里的 ``` 被当成围栏。
#[test]
fn strip_fence_skips_already_valid_pretty_json() {
    let raw = "{\n  \"a\": \"```\",\n  \"b\": \"```\"\n}";
    assert_eq!(strip_fence(raw), raw);
    let parsed: Value = serde_json::from_str(strip_fence(raw)).unwrap();
    assert_eq!(parsed["a"], "```");
    assert_eq!(parsed["b"], "```");
}

/// `salvage_truncated_json` 根值闭合：后缀垃圾截掉，根值那一段交出。
#[test]
fn salvage_keeps_root_value_and_drops_suffix() {
    let text = "{\"a\": 1} trailing prose";

    let salvaged = salvage_truncated_json(text).unwrap();
    assert_eq!(salvaged, "{\"a\": 1}");
}

/// `salvage_truncated_json` 无 JSON 段 ⇒ 返回 `None`。
#[test]
fn salvage_returns_none_without_json_segment() {
    assert_matches!(salvage_truncated_json("no json segment here"), None);
    assert_matches!(salvage_truncated_json(""), None);
}
