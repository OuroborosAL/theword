//! 契约错误根：newtype，细分诊断由载荷字符串承载。
//!
//! 命名纪律：类型名单词化——本文件只有一个公开类型 `Error` 与一个别名 `Fallible`。

/// 契约错误根：newtype，细分诊断由载荷字符串承载（总纲 §3.2.2 表一）。
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct Error(pub String);

/// 契约校验结果别名：本 crate 的校验类失败一律走 [`Error`]。
pub type Fallible<T> = Result<T, Error>;
