//! 小说验收汇总面：闸名 → 结论的单一汇总体 + 六变体的闸名闭集。
//!
//! 三条结构纪律：
//!
//! 1. **没有构造函数，也没有转发函数**：五个字段全 `pub`，调用点用结构体字面量直接构造；
//!    本模块不提供那个以「验收」为名的转发函数（`novel.md:1108`：六个形参里 `chapter` 在结构体里
//!    没有对应字段，该函数等价于一次字面量）。判据见 `novel.md:981`：`src/` 下该函数名的
//!    定义命中 0（grep 判据由集成阶段执行）。
//! 2. **五键顶层固定**：字段带 `#[serde(deny_unknown_fields)]`，多一个键在反序列化期就失败
//!    （`05-涌现叙事与小说构造.md:615`、`novel.md:968`）。
//! 3. **没有失败面**：汇总是纯构造，不跑闸、不调 LLM、不读文件（`05-涌现叙事与小说构造.md:472`），
//!    因此本模块不持错误枚举、也不 `use crate::error`——「只依赖闸结果类型」是本模块的实际
//!    `use` 面（`00-实施总纲.md:504` 的放行条）。本模块零 `std::fs`、零 `Port`、零异步。
//!
//! 派生面依赖（跨模块、非本模块可定）：[`Report`] 的 `Serialize` / `Deserialize` 派生要求
//! `crate::chapter_gate::Outcome`、`crate::constory::Report`、`crate::reconcile::Report`、
//! `crate::prose_signals::Signals`、`crate::drift::Entry` 五个宿主类型同样可双向序列化
//! （`novel.md:968`：`Name` 因 `Report` 的 serde 派生而须同时可 `Serialize` / `Deserialize`，
//! 同一条推导适用于上述五个字段类型）。

use serde::{Deserialize, Serialize};

use crate::chapter_gate::Outcome;
use crate::constory;
use crate::drift;
use crate::prose_signals;
use crate::reconcile;

kernel_schema::wire_closed_set!(Name {
    Capacity => "capacity",
    SixDim => "six_dim",
    Reconcile => "reconcile",
    Constory => "constory",
    Prose => "prose",
    Style => "style",
});

/// 小说验收汇总体：五个字段全 `pub`，顶层键集恰为 `gates` / `constory` / `reconcile` /
/// `prose` / `drift`（`novel.md:957-966`，逐字抄自 `09-能力-小说与解构链.md:159-169`）。
///
/// 闸结论只有一个类型（`05-涌现叙事与小说构造.md:471`）：`gates` 的每一条都是
/// [`Outcome`]，不另立第二套结论类型。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Report {
    /// 逐闸结论：闸名 → 该闸的结论（同一闸名可多次出现，如六维门逐维各一条）。
    pub gates: Vec<(Name, Outcome)>,
    /// 五维一致性（ConStory）的报告（`crate::constory::Report`）。
    pub constory: constory::Report,
    /// 现实原则对账的报告（`crate::reconcile::Report`）。
    pub reconcile: reconcile::Report,
    /// 去 AI 味的规则信号（`crate::prose_signals::Signals`）。
    pub prose: prose_signals::Signals,
    /// 跨章漂移账的条目（`crate::drift::Entry`）。
    pub drift: Vec<drift::Entry>,
}
