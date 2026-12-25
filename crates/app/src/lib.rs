//! app：L7 组合根（唯一可执行入口）。
//!
//! 三个模块的职责分工：

#![forbid(unsafe_code)]
#![warn(unreachable_pub)]
#![warn(missing_debug_implementations)]
#![warn(missing_docs)]

pub mod cli;
pub mod config;
/// 阶段 C：自主行动规划器（LLM 结构化 `ActionProposal` + 确定性规则 fallback）。
pub mod planner;
pub mod roundlock;
pub mod wiring;
/// 项目 1：世界推演管线（`worldsim`）门面（小说生成 `novel` / `storygen` 已移出本仓）。
pub mod worldsim_pipe;
