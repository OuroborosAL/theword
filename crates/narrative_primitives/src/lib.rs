//! `narrative_primitives`：跨叙事 crate 共用的纯原语件（L5 叙事基础件）。
//!
//! 职责（逐字抄 `02-crate与目标文件.md:222`）：纯原语——载荷闸、叙事时间三函数、并发宽度、
//! 批窗分组、常态基线统计、文本规范化与稳定 id、实体本体、比例帽、闸维度与漂移类型的闭集
//! enum；零状态、零 IO、零账本。本 crate 只 `use` `kernel_schema::` 与 `std`
//! （`00-实施总纲.md:451` 的 S0 行），十个模块之间零 crate 内 `use`。
//!
//! crate 根只做两件事：`pub mod` 声明与**显式** `pub use` 白名单（禁通配再导出，
//! `02-crate与目标文件.md:15`）。本文件不含任何逻辑。
//!
//! 本片（crate 骨架 + 闭集型面）只声明三个模块：`textsets` / `models` / `ontology`；
//! 后续片只做**追加式**编辑（只追加 `pub mod` 与 `pub use` 行，不重排既有行），
//! 最终形态在 crate-root-and-gates 片核对（`02-crate与目标文件.md:56`、`:449`：
//! crate 根无 §5.4 登记行，但文件必须实建，且是本 crate 唯一的导出面）。

#![forbid(unsafe_code)]
#![warn(unreachable_pub)]
#![warn(missing_debug_implementations)]
#![warn(missing_docs)]

/// 闸维度与漂移类型的闭集（[`textsets::Dim`] / [`textsets::Kind`]；零词表）。
pub mod textsets;

/// 统一数据模型（14 型 + 三个摘要型）。
pub mod models;

/// 实体类型本体（编译期 `const` 表 + 规范化函数；零 IO）。
pub mod ontology;

/// 比例帽公式（全仓唯一出处；纯函数）。
pub mod caps;

/// 文本规范化与索引映射；句级来源锚（纯函数）。
pub mod textnorm;

/// 创作链时序适配；时序解析（纯函数）。
pub mod temporal;

/// 载荷闸（纯函数、零 IO）；本 crate 唯一的错误面在这里。
pub mod guard;

/// 常态基线派生核 + 并发宽度纯派生（纯函数）。
pub mod baseline;

/// 批窗分组纯核 / 出站 schema / 回包行对齐（纯函数；派发与降级不落本 crate）。
pub mod batchwin;

/// 任务级保序并发映射（首错 + 尾取消 + 显式归因）。
pub mod runtime_utils;

// —— 显式再导出清单（禁通配再导出：`pub use <模块>::*` 命中 = 0，02-crate与目标文件.md:15）——
//
// （decon 侧 `use narrative_primitives::Span;` 共 8 处）。其余条目一律由消费方
// 走**模块全路径**——`narrative_primitives::models::Digest`、
// `narrative_primitives::guard::Error`、`narrative_primitives::textsets::Dim`、
// `narrative_primitives::runtime_utils::map_concurrent` 等，故不再挂到 crate 根：
// 根短名 `Digest` / `Kind` 与 `kernel_schema::model::Digest` /
// `kernel_schema::model::Kind` 同名，glob 导入即歧义。指纹 newtype 本身是
// `kernel_schema::model::Digest`（L1 唯一处，`01-契约与错误面.md:28`），本 crate
// 不另立第二个指纹 newtype（`specs/narrative_primitives.md` §3 `models.rs` 测试清单 ④）。
//
// 新增根再导出前先确认有跨 crate 根路径消费者；无消费者的条目留模块路径。
pub use models::Span;
