//! 出境闸薄壳：`narrative_primitives::guard::payload_gate` 的**转调**，不是第二份实现。
//!
//! 本件**零实现**：禁表键表、超长串判定、递归下探全在 `narrative_primitives::guard`
//! 一处；本件只做**本域错误映射**（`narrative_primitives::guard::Error` ⇒ 本域
//! [`Error`]），不复制实现、不私藏禁表键字面、零 L6 依赖。

use narrative_primitives::guard::Error as PrimitiveError;

pub use narrative_primitives::guard::{INPUT_CAP, clip_input, payload_gate};

/// 本域错误映射：载荷闸的失败面（只此一个变体，禁 `Other(String)` 兜底）。
///
/// 变体 `Payload` 包住上游 `narrative_primitives::guard::Error`（`ForbiddenKey` /
/// `TooLong` 两变体，跨 crate 消费故上游带 `#[non_exhaustive]`）。
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// 载荷闸拒绝：载荷含禁表键，或某个字符串超过长度帽。
    #[error(transparent)]
    Payload(#[from] PrimitiveError),
}

/// 载荷闸的本域错误映射面：转调 `narrative_primitives::guard::payload_gate`，
/// 并把上游错误映射成本域 [`Error`]。
///
/// 失败面：本域 [`Error`]（唯一变体 `Payload`）。
pub fn check_payload(payload: &serde_json::Value, r#where: &str, cap: usize) -> Result<(), Error> {
    payload_gate(payload, r#where, cap, &[]).map_err(Error::Payload)
}
