//! `narrative_core::cognition::mode` —— 运行模式单源。
//!
//! 纪律：
//!
//! - **零环境变量、零跨进程文件**：取值只来自注入的 [`Config`]
//!   （`10-能力-画面组合根与门禁.md:165`、`:269`：库件不读 env；参照实现在 `:36-42`
//!   读 `CFG`，把 env 求值留在配置构造期）。
//! - **零模块级 `static`**：模式是纯函数派生值，不缓存、不热切换
//!   （参照实现 `storygen/cognition/mode.py:6` 的「模式本身不热切换」语义保留）。
//! - **全仓唯一定义点**：本 `enum` 是全仓运行模式的唯一类型
//!   （`02-crate与目标文件.md:21` 闭集唯一、`:549` 登记行）。

use crate::config::Config;

/// 运行模式闭集：纯本地 / 云端配合两档，`match` 穷尽。
///
/// 依据 spec:274（`pub enum Mode { Local, Cloud }`）与参照实现
/// `storygen/cognition/mode.py:17-32` 的 `STRATEGY` 两键。
///
/// 闭集声明方式：本件按规格的公开面**手写** `enum`（规格只给变体，没有 `ALL` / `WIRE` /
/// `as_str` 词面），不用 `kernel_schema::wire_closed_set!` 展开——该宏会额外产出
/// `ALL` / `WIRE` / `as_str` / `TryFrom<&str>` 四个公开项，超出规格公开面
/// （`02-crate与目标文件.md:15` 不许发明规格没有的公开接口）。同一裁决适用于
/// `cognition::probability::Pool`（`_plan/narrative_core-plan.json` notes 第 5 条）。
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Mode {
    /// 纯本地：外部辅助模型未启用或基址未配置。
    Local,
    /// 云端配合：外部辅助模型已启用且基址已配置。
    Cloud,
}

/// 当前运行模式：取自**注入的配置**，不读环境变量、不读跨进程模式文件。
///
/// 纯函数：同一 `cfg` 两次调用返回同值；配置变则模式随之变——本件不缓存、不观察文件。
pub fn current(cfg: &Config) -> Mode {
    if cfg.aux_enabled && !cfg.aux_api_base.trim().is_empty() {
        Mode::Cloud
    } else {
        Mode::Local
    }
}
