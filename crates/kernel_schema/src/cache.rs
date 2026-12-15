//! 缓存键算法单源：七占位符闭集。
//!
//! ```text
//! sha256("llmcache|2|<model>|<kind>|sha256(system)|sha256(user)|sha256(schema_json)|<temperature:.6>|<max_new>")
//! ```
//!
//! 三个内层 `sha256(...)` 是对应文本的摘要 hex（64 位小写、无 `sha256:` 前缀），
//! 取自 `crate::model::Digest::of_text(..).to_hex()`；最外层是对整条格式串的摘要。
//!
//! 公开面口径：本模块公开面恰两项——[`Parts`]（`cache_key` 的入参类型，必须 `pub`）
//! 与 [`cache_key`]；除这两项外无第三个公开项（规格附表口径差异 #2）。

use core::fmt::Write as _;

use crate::model::Digest;

/// 缓存键的入参面：七个占位符各自的值。
///
/// 字段面照规格 §3 `cache.rs` 的类型面逐字落地（七字段，一个不多一个不少）。
#[derive(Clone, Debug, PartialEq)]
pub struct Parts {
    /// 模型名。
    pub model: String,
    /// 位点标识（位点的落盘串）。
    pub kind: String,
    /// 系统提示词。
    pub system: String,
    /// 用户提示词。
    pub user: String,
    /// schema 的 JSON 文本。
    pub schema_json: String,
    /// 采样温度。
    pub temperature: f64,
    /// 单次回复的最大产出 token 数。
    pub max_new: u32,
}

/// 缓存键：七占位符闭集串的 sha256 摘要。
///
/// 纯函数，无 IO、无失败出口（内部摘要失败不可达）。温度按 `{:.6}` 定点格式化，
/// 保证浮点表示差异不改变键。
#[must_use]
pub fn cache_key(parts: &Parts) -> Digest {
    let mut key = String::with_capacity(256);
    // 格式化进已有 `String`，不产生中间 `String`（RUST-FEATURES.md「`format_into` / `write!`」）。
    // `String` 的 `fmt::Write` 实现不会失败，故此处显式丢弃 `Result`——不用 `unwrap`/`expect`，
    let _ = write!(
        key,
        "llmcache|2|{}|{}|{}|{}|{}|{:.6}|{}",
        parts.model,
        parts.kind,
        Digest::of_text(&parts.system).to_hex(),
        Digest::of_text(&parts.user).to_hex(),
        Digest::of_text(&parts.schema_json).to_hex(),
        parts.temperature,
        parts.max_new,
    );
    Digest::of_text(&key)
}
