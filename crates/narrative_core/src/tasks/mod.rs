//! `tasks` 子模块：模块声明 + 显式再导出白名单。
//!
//! 本文件只做声明与白名单：无自有类型、无自由函数、无逻辑。
//!
//! 落地口径（相对规格 `08-能力-底座与叙事侧.md:1980-1987` 的一处显式偏离）：
//! 三个子模块声明为 `pub mod`，而不是私有 `mod`。理由有二：
//!
//! 1. 总纲的跨文件引用写的就是模块路径——`narrative_core::tasks::overrides::run_task(..)`
//!    （`05-涌现叙事与小说构造.md:232`）与 `narrative_core::tasks::psyche::check_consistency`
//!    （`08-能力-底座与叙事侧.md:1996`）；私有声明下这些路径在 crate 外不可达。
//! 2. 两个子模块各有同名类型面（本模块的 `Outcome` 与 `overrides` 的 `Outcome`），私有声明
//!    下若把两个类型一并再导出到本层会撞名；模块路径公开即可各走各的路径。
//!
//! 再导出白名单与规格逐字一致（外加 `05-涌现叙事与小说构造.md:232` 点名的 `run_task`）。

/// 分块修订任务面：任一块失败保留原文。
pub mod batched;

/// 意象任务注册与说话人批判任务面：注册表、提示词与两个派发口。
pub mod overrides;

/// 人格核验任务面：事实 / 性格 / 世界规则三分类。
pub mod psyche;

pub use batched::revise_chunked;
pub use overrides::{TASK_TABLE, attribute_speakers_batch, run_task, sys_prompt};
pub use psyche::run;
