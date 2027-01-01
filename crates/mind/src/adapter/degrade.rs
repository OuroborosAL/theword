//! 创作侧降级适配层：把三键降级上下文转发给**注入的**账本，自持零状态。
//!
//! 纪律：
//!
//! - **本件不定义任何 `struct` / `enum`**：账本本体在 L1 `kernel::schema::port::Ledger`，
//!   本 crate 不 `new` 第二个实例、也不写第二份 `Sink`；四类名字只**再导出**。
//! - **一次调用只写一本账**：两条出口都只碰形参里的那一个 `&mut dyn Sink`，不持任何
//!   隐式账本（`01-契约与错误面.md:346`）。
//! - **出声面唯一**：`tracing::warn!` 只在本文件的 [`strict`] 出现
//!   （`11-验收判据.md:168` 的命中集合 ⊆ 具名文件清单，`10-能力-画面组合根与门禁.md:722-651`
//!   的 `WARN_ALLOWLIST` 含 `"narrative_core/src/degrade.rs"`）。
//! - **零环境变量、零 `static`**：严格开关是调用点的注入值，不是模块级状态。

pub use kernel::schema::port::{Ctx, Error, Kind, Sink};

// `Loud` 只出现在两条出口的返回型里，**不再导出**：规格 `specs/narrative_core.md:122`
// 把再导出清单钉死为 `{Ctx, Sink, Kind, Error}` 四个名字（`02-crate与目标文件.md:15`
// 不许发明规格没有的公开接口），消费方按 `kernel::schema::port::Loud` 命名该类型。
use kernel::schema::port::Loud;

/// 非严格出口：三键（`kind` / `ctx` / `note`）写进注入的账本，恒返回 `Ok(())`。
///
/// 签名逐字取 `08-能力-底座与叙事侧.md:1835-1840`；投影到 L1 的
/// [`Sink::degrade`]（该方法的语义是「计数 + 有界明细 + 镜像；永不失败」）。
///
/// 调用点按注入的严格取值选本出口或 [`strict`]：两态写进 `Entry` 的三键逐字相同
/// （`08-能力-底座与叙事侧.md:1843`）。
pub fn degrade_with(sink: &mut dyn Sink, kind: Kind, ctx: Ctx<'_>, note: &str) -> Result<(), Loud> {
    sink.degrade(kind, ctx, note);
    Ok(())
}

/// 严格出口：先出声（`tracing::warn!`）再走 [`Sink::fail`]，把该
/// [`kernel::schema::port::Loud`] 原样上抛。
///
/// `Sink::fail` 的契约是「先记账，再返回可 `Err` 的 [`kernel::schema::port::Loud`]」（L1 定义，
/// `kernel_schema/src/port.rs:315`），故账本里同样落三键，与 [`degrade_with`] 逐字相同。
pub fn strict(sink: &mut dyn Sink, kind: Kind, ctx: Ctx<'_>, note: &str) -> Result<(), Loud> {
    tracing::warn!(
        kind = kind.as_str(),
        note,
        "叙事侧严格模式降级出口：记一笔后按硬失败上抛"
    );
    Err(sink.fail(kind, ctx, note))
}
