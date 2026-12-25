//! `crate::mech::degrade` —— 本域降级账本的再导出面 + crate 级错误根的 `Error` 形面。
//!
//! 纪律：

use crate::mech::Error;

/// 本域降级账本的本地名（本体在 L1 `kernel::schema::port::Ledger`）。
///
/// 规格代码块里的 `pub use` 与 `pub type Ledger = ..` 两行同名字面并存会触发模块内同名，
/// 故只落 `pub use` 再导出一种（`_plan/world_mech-plan.json` notes 第 4 条）。
pub use kernel::schema::port::Ledger;

impl kernel::schema::port::Error for Error {
    /// 错误分类：只服务于边界处的一处转换（CLI 退出码、对拍时的错误归类），不服务于 catch。
    ///
    /// 分类口径：**可恢复 ⇒ `Class::Value`；不可恢复 ⇒ `Class::Runtime`**。依据是契约表
    /// `01-契约与错误面.md:154` 给本 crate 五个变体逐条标出的「可恢复」列
    /// （`BudgetExhausted` 与 `AfWorldReject` 是，其余否），以及 L1 两行的同款推导：
    /// `kernel::schema::error::Error`（可恢复的值级失败面）恒 `Value`
    /// （`kernel_schema/src/port.rs:352-362`）、`kernel::schema::port::Loud`（不可恢复、必须
    /// 冒到进程边界的硬失败）恒 `Runtime`（`kernel_schema/src/port.rs:346-350`、
    /// `01-契约与错误面.md:150`）。
    fn class(&self) -> kernel::schema::port::Class {
        match self {
            // 不可恢复：须冒到进程边界（与 `Loud` 同口径）。
            Self::Config { .. } | Self::Economy { .. } | Self::Audit { .. } => {
                kernel::schema::port::Class::Runtime
            }
            // 可恢复：可被上层吸收，不冒进程边界（值级失败面）。
            Self::BudgetExhausted { .. } | Self::AfWorldReject { .. } => {
                kernel::schema::port::Class::Value
            }
        }
    }
}
