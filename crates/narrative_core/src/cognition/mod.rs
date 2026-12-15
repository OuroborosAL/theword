//! `narrative_core::cognition` —— 子模块的 `mod` 声明与再导出（不聚合逻辑）。
//!
//! 纪律：
//!
//! - **本文件零自由函数**：逻辑一律落在 `ledger` / `mode` / `probability` 三个子模块
//!   （验收口径：本文件的自由函数声明计数为 0，spec:288）。
//! - **显式 `pub use` 白名单，禁通配**（`02-crate与目标文件.md:15`）：白名单逐字取
//!   spec:297-299 的三条 `pub use`，共 9 个名字（`Ledger` / `Mode` / `current_mode` /
//!   `Pct` / `Pool` / `Query` / `Table` / `query_action_probability` / `tally`）。
//!   注：规格正文（spec:287 与 spec:302）把这个数字记作「8」，而同一节的三条 `pub use`
//!   展开后是 9 名——规格自身的计数与清单不一致。本件按**清单**落（删任何一名都会丢掉
//!   规格点名的公开项），未按计数删项；此差异已记在本回执里供集成阶段核对。
//!
//! 落地口径（相对规格 `:292-300` 的一处显式偏离，与 `tasks/mod.rs` 同一取舍）：
//! 三个子模块声明为 `pub mod` 而不是私有 `mod`。理由是 `probability` 里的两个辅助类型
//! 按规格是 `pub`（spec:215、spec:222），却不在这份白名单里；私有 `mod` 下它们成为
//! 不可达 `pub` 项，触发 workspace 的 `unreachable_pub` 告警，而出口条件是
//! `cargo clippy --workspace -- -D warnings` 退出码 0（`11-验收判据.md:21`）。
//! 公开子模块路径既不增加 `pub use` 行（上列三条逐字不变），也让
//! `narrative_core::cognition::probability::Row` 成为可达的完整路径。
//! 总纲的模块路径写法同理（`05-涌现叙事与小说构造.md:232`）。

/// 判定台账：样本行的追加与读；只暴露概率表。
pub mod ledger;

/// 运行模式单源（全仓模式闭集的唯一定义点）。
pub mod mode;

/// 行动概率查询表：`Table` / `Pool` / `Pct` / `Query` 与两个统计入口。
pub mod probability;

pub use ledger::Ledger;
pub use mode::{Mode, current as current_mode};
pub use probability::{Pct, Pool, Query, Table, query_action_probability, tally};
