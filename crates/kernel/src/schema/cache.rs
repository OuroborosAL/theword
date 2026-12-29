//! 缓存键算法单源：九占位符闭集。
//!
//! ```text
//! sha256("llmcache|4|<model>|<kind>|sha256(system)|sha256(user)|sha256(schema_json)|<temperature:.6>|<reasoning_effort>|<seed>")
//! ```
//!
//! 三个内层 `sha256(...)` 是对应文本的摘要 hex（64 位小写、无 `sha256:` 前缀），
//! 取自 `crate::schema::model::Digest::of_text(..).to_hex()`；最外层是对整条格式串的摘要。
//! `reasoning_effort` 缺席（线上省略该字段）时落空串；`seed` 缺席时落空串，在场时落十进制。
//!
//! 公开面口径：本模块公开面恰两项——[`Parts`]（`cache_key` 的入参类型，必须 `pub`）
//! 与 [`cache_key`]；除这两项外无第三个公开项（规格附表口径差异 #2）。

use core::fmt::Write as _;

use crate::schema::model::Digest;

/// 缓存键的入参面：八个输入字段（第 9 段为固定版本字面 `4`）。
///
/// 字段面在原六字段上补入会改变回包的 `reasoning_effort` 与 `seed`。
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
    /// 线上 `reasoning_effort`；省略该字段时为空串。
    pub reasoning_effort: String,
    /// 线上采样 `seed`；省略该字段时为 `None`。
    pub seed: Option<u64>,
}

/// 缓存键：九占位符闭集串的 sha256 摘要。
///
/// 纯函数，无 IO、无失败出口（内部摘要失败不可达）。温度按 `{:.6}` 定点格式化，
/// 保证浮点表示差异不改变键。
#[must_use]
pub fn cache_key(parts: &Parts) -> Digest {
    let mut key = String::with_capacity(320);
    let seed = match parts.seed {
        Some(value) => value.to_string(),
        None => String::new(),
    };
    // 格式化进已有 `String`，不产生中间 `String`（RUST-FEATURES.md「`format_into` / `write!`」）。
    // `String` 的 `fmt::Write` 实现不会失败，故此处显式丢弃 `Result`——不用 `unwrap`/`expect`，
    let _ = write!(
        key,
        "llmcache|4|{}|{}|{}|{}|{}|{:.6}|{}|{}",
        parts.model,
        parts.kind,
        Digest::of_text(&parts.system).to_hex(),
        Digest::of_text(&parts.user).to_hex(),
        Digest::of_text(&parts.schema_json).to_hex(),
        parts.temperature,
        parts.reasoning_effort,
        seed,
    );
    Digest::of_text(&key)
}
