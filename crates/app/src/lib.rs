//! app：L7 组合根（唯一可执行入口）。
//!
//! 三个模块的职责分工：

#![forbid(unsafe_code)]
#![warn(unreachable_pub)]
#![warn(missing_debug_implementations)]
#![warn(missing_docs)]

pub mod cli;
pub mod config;
/// 只读运行态观测器（`inspect`）。
pub mod inspect;
/// 结构化压测指标与涌现度报告（`audit/run_report.json`）。
pub mod metrics;
/// 项目 1：世界推演管线（`worldsim`）门面（小说生成 `novel` / `storygen` 已移出本仓）。
pub mod pipeline;
/// 阶段 C：自主行动规划器（LLM 结构化 `ActionProposal` + 确定性规则 fallback）。
pub mod planner;
/// 安全检查点回滚与备份（`rewind`）。
pub mod rewind;
pub mod roundlock;
/// 脚手架初始化与离线一次性预检（`init` / `validate`）。
pub mod scaffold;
pub mod wiring;
