//! `world`：世界推演大模组。
//!
//! 将原 `world_mech` 与 `world_asm` 归并为「机制层 + 装配回合引擎」双子模组：
//! - [`mech`]：世界机制层（角色、经济、判定、缓存、审计、一致性、天气、视线、世界观、观察面）
//! - [`asm`]：世界装配与五步固定回合引擎（World、Turn 状态机、Engine 主循环）

#![forbid(unsafe_code)]
#![warn(unreachable_pub)]
#![warn(missing_debug_implementations)]
#![warn(missing_docs)]

/// 世界机制层（原 `world_mech`）。
pub mod mech;

/// 世界装配与固定五步回合引擎（原 `world_asm`）。
pub mod asm;

// 面向主干（`app`）的高层便捷出口。
pub use asm::engine::Summary;
pub use asm::world::{Perception, World};
