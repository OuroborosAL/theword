//! 叙事基础 crate 的根：包标记 + `pub mod` 声明 + 显式再导出清单。
//!
//! 四条 crate 属性：`#![forbid(unsafe_code)]` / `#![warn(unreachable_pub)]` /
//! `#![warn(missing_debug_implementations)]` / `#![warn(missing_docs)]`
//! （本 crate 不 `deny(missing_docs)`：该强制只对 `kernel_schema`）。
//!
//! crate 根**不设 crate 级别名**：本 crate 的跨 crate 消费一律走模块路径
//! （`narrative_core::config::Config`、`narrative_core::llm::…`、
//! `narrative_core::guard::…` 等），总纲里没有一条 crate 根路径的跨 crate 消费点，
//! 故再导出清单为空集（落地口径见 §1.6 D6）；禁通配再导出。
//!
//! 模块声明按 §2 的依赖顺序补齐（自底向上）：S0 四件（`config` / `degrade` / `jsonio` /
//! `stagereport`）在最前，其后依次是 S1（`llm` / `guard`）、S2（`cognition` / `tasks`）、
//! S3（`quote_attr`）、S10（`adapter_worldsim` / `minigen_example`）；各片写手按自己的片
//! 增量补写本文件的 `pub mod` 声明，只追加、不重写。

#![forbid(unsafe_code)]
#![warn(unreachable_pub)]
#![warn(missing_debug_implementations)]
#![warn(missing_docs)]

/// 创作侧配置单源：`Config` 与知识压缩预算常量（S0）。
pub mod config;

/// 创作侧降级适配层：不持账本，只转发注入的 `Sink`（S0）。
pub mod degrade;

/// LLM 门面：叙事侧 LLM 调用的单一出口（S1）。
pub mod llm;

/// 只读视图适配层：素材包 → 叙事侧只读世界视图（S10；零 crate 内同胞依赖）。
pub mod adapter_worldsim;

/// 叙事任务面：人格核验、分块修订、意象任务注册与说话人批判（S2）。
pub mod tasks;

/// 认知三件：行动概率查询表、判定台账、运行模式单源（S2）。
pub mod cognition;
