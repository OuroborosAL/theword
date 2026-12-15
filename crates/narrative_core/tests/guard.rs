//! 出境闸薄壳的用例：本域错误映射 + 再导出面保持上游行为。
//!
//! 注：本文件刻意不写出被禁的定义点字面（载荷闸与短截函数的定义点命中集合必须
//! ⊆ `{narrative_primitives/src/guard.rs}`），故下文一律用「载荷闸」/「短截函数」
//! 指称。

#![expect(clippy::unwrap_used, reason = "测试")]

use narrative_core::guard::{Error, INPUT_CAP, check_payload, clip_input, payload_gate};
use narrative_primitives::guard::Error as PrimitiveError;
use serde_json::json;
use support::assert_matches;

#[test]
fn accepts_small_payload() {
    let payload = json!({ "text": "柳娘在擦刀", "n": 1 });
    assert_eq!(check_payload(&payload, "narrative", INPUT_CAP).unwrap(), ());
}

#[test]
fn rejects_over_cap_payload_with_the_domain_error() {
    let long = "x".repeat(INPUT_CAP + 1);
    let payload = json!({ "text": long });
    let err = check_payload(&payload, "narrative", INPUT_CAP).unwrap_err();
    assert_matches!(err, Error::Payload(..));
}

#[test]
fn reexported_gate_keeps_the_forbidden_dimension() {
    // 禁表键维度由调用方以 `forbidden` 入参给出（上游公开面），本 crate 零字面。
    let payload = json!({ "system": "x" });
    let err = payload_gate(&payload, "narrative", INPUT_CAP, &["system"]).unwrap_err();
    assert_matches!(err, PrimitiveError::ForbiddenKey { .. });
}

#[test]
fn clip_and_cap_are_reexported_unchanged() {
    assert_eq!(clip_input("柳娘在擦刀", 3), "柳娘在");
    assert_eq!(clip_input("柳娘", 10), "柳娘");
    assert_eq!(INPUT_CAP, 300);
}
