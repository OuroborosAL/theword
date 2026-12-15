//! kernel_engine：L2 确定性核心。
//!
//! 本文件是 crate 根：零 `struct` / `enum` 定义，只做 `pub mod` 声明与**显式** `pub use`
//! 登记（禁通配再导出；02-crate与目标文件.md:19）。
//!
//! 再导出清单的取舍（规格 §3「lib.rs」:144、:149、:153 并列了三个同名 `Error`，Rust 不
//! 允许同名再导出）：按 `_plan/kernel_engine-plan.json` 的 notes 第 1 条（方案 A），
//! **crate 根不再导出同名错误项**，各错误类型留在定义模块——`clock::Error` /
//! `rng::Error` / `rng_book::Error` / `schedule::Error` / `space::Exceeded`；调用方写
//! 全路径。

#![forbid(unsafe_code)]
#![warn(unreachable_pub)]
#![warn(missing_debug_implementations)]
#![warn(missing_docs)]

// 模块声明按依赖方向排序（规格 §2 依赖边：daylight ← clock ← {timeenv, schedule}；
// rng ← rng_book；space 独立；face 依赖 daylight；lib 声明全部）。
pub mod clock;
pub mod daylight;
pub mod face;
pub mod rng;
pub mod rng_book;
pub mod schedule;
pub mod space;
pub mod timeenv;

// 显式再导出清单（禁通配再导出）。
pub use clock::{Clock, Fallible};
pub use daylight::{phase_of, time_info};
pub use face::{Frame, Hour, canonical_json};
pub use rng::Mt;
pub use rng_book::{Book, RNG_DERIVE_VERSION, Registry, State, Stream, derive_seed, stream_names};
pub use schedule::{Config, Order, Queue, budget_for, component_order};
pub use space::{Layer, Object, Space};
pub use timeenv::Authority;
