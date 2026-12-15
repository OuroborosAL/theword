//! 小说域错误根：`novel` 的单一 `thiserror` 枚举 + 项目错误根 trait 的实现。
//!
//! 两条结构纪律：
//!
//! 1. **本模块是 `novel` 的最底模块**（`00-实施总纲.md:458-463` 的 S7–S9 子层表旁注）：
//!    它不得 `use crate::` 任何同胞，因此六个 `#[from]` 一律写内联全路径
//!    `crate::arc_rehearsal::Error` 之类，而不是先 `use` 再引用短名。
//! 2. **IO 失败只此一条**：`Error::Io` 是 `novel` 唯一的 IO 承载，六个模块级错误枚举
//!    （`arc_rehearsal` / `chapter_gate` / `revision` / `reconcile` / `template_runtime` /
//!    `worldlayers`）里不再各带一个 `Io` 变体（`09-能力-小说与解构链.md:151-153-133`）。
//!
//! 七个变体**统一不可恢复**（`01-契约与错误面.md:156` 的「可恢复」列为「否」），因此
//! `kernel_schema::port::Error::class` 恒返回 `kernel_schema::port::Class::Runtime`，
//! 与硬失败型错误 `Loud` 同口径（`01-契约与错误面.md:150`、`:205`）。四值分类只服务于
//! 边界处的一处转换（CLI 退出码、对拍时的错误归类），不服务于 catch（`01-契约与错误面.md:152`）。

/// `novel` 的 crate 级错误根：七个 `#[from]` 变体，一个错误面一个错误枚举。
///
/// 闭集，不加 `#[non_exhaustive]`：新增变体时每一处 `match` 由编译器报出未处理点
/// （`01-契约与错误面.md:156-160-143` 的 §3.2.2 规则 1–5）。
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// 弧线级预演失败，承载 `crate::arc_rehearsal::Error` 的五个变体
    /// （章号不连续 / 空章 / 重名 / 覆盖不全 / 字段为空）。
    #[error(transparent)]
    ArcRehearsal(#[from] crate::arc_rehearsal::Error),
    /// 世界设定分层失败，承载 `crate::worldlayers::Error` 的三个变体
    /// （非法桶 / 删不存在条目 / 新实体无正文出处）。
    #[error(transparent)]
    StorygenLore(#[from] crate::worldlayers::Error),
    /// 章节闸入参不成形，承载 `crate::chapter_gate::Error` 的唯一变体
    /// `BadChapter { field }`；闸本身的失败不是失败面，落 `Outcome::Rejected`。
    #[error(transparent)]
    ChapterGate(#[from] crate::chapter_gate::Error),
    /// 修订候选不成形，承载 `crate::revision::Error` 的唯一变体
    /// `BadCandidate { field }`；闸拒落 `revision::Result::Failed { why }`，不是失败面。
    #[error(transparent)]
    Revision(#[from] crate::revision::Error),
    /// 现实原则对账失败，承载 `crate::reconcile::Error` 的两个变体
    /// （`UnknownEid { eid }` / `EmptyEvents`）。
    #[error(transparent)]
    Reconcile(#[from] crate::reconcile::Error),
    /// 模板树键面越界，承载 `crate::template_runtime::Error` 的唯一变体
    /// `BadTemplate { key }`。
    #[error(transparent)]
    Template(#[from] crate::template_runtime::Error),
    /// `novel` 的 IO 失败只此一条；六个模块级错误枚举里不再各带一个 `Io` 变体。
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
}

impl kernel_schema::port::Error for Error {
    /// 七个变体恒为 `kernel_schema::port::Class::Runtime`：不可恢复即须冒到进程边界的
    /// 硬失败，与 `Loud::class()` 同口径。
    fn class(&self) -> kernel_schema::port::Class {
        kernel_schema::port::Class::Runtime
    }
}
