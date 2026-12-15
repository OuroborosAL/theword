//! world_asm：L4 装配层。
//!
//! 再导出清单的两处取舍：
//!
//! - crate 级错误根是 `turn::Error`（唯一变体 `State(#[from] Fault)`）；
//!   `world::Error` 只经 `world_asm::world::Error` 路径可达——crate 级根落 `world_asm::turn`，
//!   不走 `error` 聚合模块（`01-契约与错误面.md:160` / `:178`）。`turn::Error` 与
//!   `world::Error` 同名，故 `error` 聚合模块内只再导出 `turn::Error` 一份 `Error`。
//! - `Summary` 同名两处：crate 根只再导出 `engine::Summary`（六键回合摘要），
//!   `turn::Summary`（回合提交面）走 `world_asm::turn::Summary` 模块路径。
//!
//! ```compile_fail
//! use world_asm::world::World;
//!
//! fn main() {
//!     // World 不实现 Default：素材进世界只有 world::World::new 一条路径。
//!     let _ = World::default();
//! }
//! ```
//!
//! ```compile_fail
//! use kernel_engine::clock::Clock;
//!
//! fn main() {
//!     // Clock 同样不实现 Default：构造只经 Clock::new 的校验路径。
//!     let _ = Clock::default();
//! }
//! ```

#![forbid(unsafe_code)]
#![warn(unreachable_pub)]
#![warn(missing_debug_implementations)]
#![warn(missing_docs)]

// 模块声明（specs/world_asm.md §2 模块清单：`engine` / `world` / `turn`；登记模块数仍是 3）。
/// 回合与恢复引擎：`begin_turn` / `run_turn` / `commit_turn` / `resume` / `run_round`。
pub mod engine;
/// 回合机器与门序：`Turn` 的状态迁移唯一实现点。
pub mod turn;
/// 世界聚合体：`World` / `Spec` / `Card` / `Row` 与三个写口的持有者。
pub mod world;

/// crate 级错误面：
/// 错误枚举各定义一次（分别定义在 `crate::turn` 与 `crate::engine`），此处只做再导出。
///
/// `world::Error` 不在此聚合——crate 级根落 `world_asm::turn`，`world::Error` 走
/// `world_asm::world::Error` 路径；同名的两个 `Error` 不在同一模块作用域内并存。
pub mod error {
    /// 回合主口的错误（`engine::Refuse`）。
    pub use crate::engine::Refuse;
    /// 断点恢复面的错误（`engine::Rewind`）。
    pub use crate::engine::Rewind;
    /// crate 级错误根（`turn::Error`，唯一变体 `State(#[from] Fault)`）。
    pub use crate::turn::Error;
    /// 回合状态机的四个可判别变体（`turn::Fault`）。
    pub use crate::turn::Fault;
    /// 计划面错误（`turn::Snag`）。
    pub use crate::turn::Snag;
    /// 名册构造错误（`turn::Vacant`）。
    pub use crate::turn::Vacant;
}

/// 跨 crate 可见的名字（显式清单，禁通配再导出；`02-crate与目标文件.md:15`）。
///
/// 回合主口与断点恢复（`engine` 侧）。
pub use engine::{Refuse, Rewind, Summary, resume, run_round};
/// 回合状态机、计划面与 crate 级错误根（`turn` 侧）。
pub use turn::{Error, Fault, Kind, Machine, Plan, Roster, Snag, Vacant};
/// 装配面输入类型与唯一世界值（`world` 侧）。
pub use world::{Card, Row, Spec, World};
