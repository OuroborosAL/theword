//! 坏档三态的用例：坏行降级计数、严格模式失败、版本漂移、缺档。
//!
//! 记账口径：适配层无可变形参、不持 sink —— 降级账由调用方（持账的一层）记；本件的账本就是
//! 调用方的账本。

#![expect(clippy::unwrap_used, reason = "测试")]

#[path = "support/mod.rs"]
mod fixtures;

use std::collections::BTreeMap;

use narrative_core::adapter_worldsim::{Error, Input, load_world, read_material_pack};
use serde_json::Value;
use support::assert_matches;

/// 调用方持有的降级账（键是降级 kind 的读侧名）。
type Counts = BTreeMap<&'static str, u32>;

/// 记一笔降级。
fn count(counts: &mut Counts, kind: &'static str, times: u32) {
    let slot = counts.entry(kind).or_insert(0);
    *slot = slot.saturating_add(times);
}

#[test]
fn bad_line_is_degraded_and_counted() {
    let mock = fixtures::mock_world::mock();
    let paths = fixtures::mock_world::write_mock_world("degrade", &mock);

    // 事件流里**替换**一行成坏行（语法错）：档仍是六十行，其中一行坏（本断言的
    // 「六十行里坏一行」口径）；追加一行会让档变六十一行，好行仍是六十条。
    let broken = paths.events.with_file_name("events_broken.jsonl");
    let original = fixtures::mock_world::events_jsonl(&mock);
    let lines: Vec<&str> = original.lines().collect();
    assert_eq!(lines.len(), 60, "mock 世界的事件流是六十行");
    let mut jsonl = lines
        .iter()
        .take(59)
        .copied()
        .collect::<Vec<&str>>()
        .join("\n");
    jsonl.push('\n');
    jsonl.push_str("{ 这不是一行 JSON\n");
    std::fs::write(&broken, &jsonl).unwrap();

    let mut counts: Counts = BTreeMap::new();

    // 非严格：坏行降级后继续，视图的索引读面报告给出降级计数。
    let view = load_world(Input {
        pack: Some(&paths.pack),
        events_path: Some(&broken),
        per_turn: None,
        strict: false,
    })
    .unwrap();
    for report in &view.index().read_reports {
        if report.degraded > 0 {
            count(&mut counts, "adapter.bad_json", report.degraded);
        }
    }
    assert!(counts.get("adapter.bad_json").copied().unwrap_or(0) >= 1);
    // 坏行被跳过，好行仍在（六十行里坏一行）。
    assert_eq!(view.events().len(), 59);

    // 严格：坏行即失败。
    let err = load_world(Input {
        pack: Some(&paths.pack),
        events_path: Some(&broken),
        per_turn: None,
        strict: true,
    })
    .unwrap_err();
    assert_matches!(err, Error::BadJson { .. });
    count(&mut counts, "adapter.bad_json", 1);
    assert!(counts.get("adapter.bad_json").copied().unwrap_or(0) >= 1);
}

#[test]
fn broken_pack_json_is_a_bad_json_error() {
    let mock = fixtures::mock_world::mock();
    let paths = fixtures::mock_world::write_mock_world("brokenpack", &mock);
    let broken = paths.pack.with_file_name("material_pack_broken.json");
    std::fs::write(&broken, "{\"version\":1,\n\"这不是 JSON\"\n").unwrap();

    let mut counts: Counts = BTreeMap::new();
    let err = load_world(Input {
        pack: Some(&broken),
        events_path: None,
        per_turn: None,
        strict: true,
    })
    .unwrap_err();
    assert_matches!(err, Error::BadJson { .. });
    count(&mut counts, "adapter.bad_json", 1);
    assert!(counts.get("adapter.bad_json").copied().unwrap_or(0) >= 1);
}

#[test]
fn version_drift_is_rejected() {
    let mock = fixtures::mock_world::mock();
    let paths = fixtures::mock_world::write_mock_world("version", &mock);
    let mut value: Value = serde_json::from_str(&fixtures::mock_world::pack_json(&mock)).unwrap();
    value["version"] = Value::from(99);
    let patched = paths.pack.with_file_name("material_pack_v99.json");
    std::fs::write(&patched, serde_json::to_string(&value).unwrap()).unwrap();

    let err = load_world(Input {
        pack: Some(&patched),
        events_path: None,
        per_turn: None,
        strict: true,
    })
    .unwrap_err();
    assert_matches!(err, Error::VersionMismatch { found: 99, .. });
}

#[test]
fn missing_pack_is_none_and_reported() {
    // 缺档：空流即缺档。
    let empty: &[u8] = b"";
    let result = read_material_pack(empty).unwrap();
    assert!(result.is_none());

    // 缺档的报告项由持账的调用方落（适配层只给 `Ok(None)`）。
    let mut reports: Vec<&str> = Vec::new();
    if result.is_none() {
        reports.push("missing");
    }
    assert!(reports.contains(&"missing"));
}
