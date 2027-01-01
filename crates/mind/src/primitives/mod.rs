//! `mind::primitives`：跨模块复用的纯原语（当前保留画像心理模型与相对/时辰时间解析）。

/// 心理配置数据模型（`Freud` / `Jung` / `Psyche`）。
pub mod models;

/// 叙事时间解析（相对式与日内时辰形，纯函数）。
pub mod temporal;
