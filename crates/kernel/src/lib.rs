//! `kernel`：底座内核大模组。
//!
//! 将原三个零散 crate 归并为一个清晰的分层底座：
//! - [`schema`]：共享契约底座（闭集、数据模型、错误根、原子 IO、端口 trait、素材包十三闸）
//! - [`engine`]：确定性内核（逻辑钟、天光曲线、6 流 PRNG、空间网格与寻路、调度队列）
//! - [`store`]：流件与状态真源（atoms / edges / events、Store 唯一写入口、分区检查点、包导出）

#![forbid(unsafe_code)]
#![warn(unreachable_pub)]
#![warn(missing_debug_implementations)]
#![warn(missing_docs)]

/// 共享契约底座（原 `kernel_schema`）。
pub mod schema;

/// 确定性内核（原 `kernel_engine`）。
pub mod engine;

/// 流件与状态真源（原 `kernel_store`）。
pub mod store;
