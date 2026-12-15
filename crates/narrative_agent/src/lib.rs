//! `narrative_agent`（L5）crate 根：十二条 `pub mod` 声明 + 按模块分组的显式 `pub use` 清单
//! + 内联 `pub mod error`。
//!
//! 导出面纪律（`02-crate与目标文件.md:15`）：本文件是库 crate 的唯一导出面，跨 crate 可见的
//! 名字一律以**显式 `pub use` 清单**登记，**只登记类型与常量**（规格原文「只导出类型 / 常量」），
//! **禁**通配再导出（`pub use <模块>::*` 形态命中 0）。自由函数（如 `combat_mc::preview`、
//! `combat_plan::arrange`）经模块路径取用。
//!
//! 清单只登记规格点名过、且确在对应模块里定义 / 转发的名字：本 crate 不发明规格以外的
//! 公开接口。**每个业务模块各有一条清单**（十二个模块 = 十二条），模块里若一个 `pub` 类型 /
//! 常量都没有才不配清单（本 crate 无此情形）。
//!
//! 同名消歧（`02-crate与目标文件.md:15` 的逐名白名单要求）：`psyche_conf::SITE` 与
//! `personality_evolution::SITE` 是两个不同位点的常量，在 crate 根撞名 ⇒ 按 `as` 别名
//! 各落一个单词名 `SCREEN` / `REFLECT`（先例：`novel` 的 `polish::Outcome as Polished`）。
//! 别名只改根上的名字，不影响两个模块各自的 `SITE`。
//!
//! 内联 `pub mod error` 不占 §5.4 的登记行（同口径 `00-实施总纲.md:476` 的内联 `pub mod cycle`）：
//! 三个错误类型各自只在这里定义一次（`01-契约与错误面.md:140`）。
//!
//! `Persona` 的定义点在 L1 `kernel_schema::material_pack`（`08-能力-底座与叙事侧.md:541-543-509`）；
//! 本 crate 不定义第二份 `Persona`（闭集唯一，`02-crate与目标文件.md:21`），crate 根按
//! `pub use persona::Persona;` 转发该名字（`:2154`）。

#![forbid(unsafe_code)]
#![warn(unreachable_pub)]
#![warn(missing_debug_implementations)]
#![warn(missing_docs)]

/// 战斗回合状态机：`Encounter` + 注入式随机端口 `Rng`；带预算闸 / 缓存键 / 降级。
pub mod combat;
/// Monte Carlo 战斗预演：`preview` 五形参与模块级错误闭集 `Error`。
pub mod combat_mc;
/// 战斗机器可算面：零 LLM、零文件写、零全局状态。
pub mod combat_plan;
/// 洞识判定：一个泛型 `judge` 骨架 + 一个错误枚举。
pub mod construction;
/// 龙套微 GOAP：动作闭集 `Action` + 抢占 / 回退结果面 `Outcome`（唯一生产面）。
pub mod mini_goap;
/// 叙事控制 + 节拍依赖：节拍面以本 crate 内的类型接收，不 `use narrative_sim::`。
pub mod narrative_control;
/// 画像四件事：转发 L1 的 `Persona`，本 crate 不定义第二份。
pub mod persona;
/// 人物行为模板库：数据面用 `const` / 函数返回的 owned 值，不携带动词词表。
pub mod persona_templates;
/// 荣格四层演化：演化对象是 `Persona` 的 `jung.*` 三键。
pub mod personality_evolution;
/// 画像增信：输入 `Persona`，输出回到 `Persona`（字段集恒为 8 键）。
pub mod psyche_conf;
/// 规则两类返回语义；失败面是 `Error::RuleKind { .. }`。
pub mod rules;
/// 张力形状校验：只校验，不复制上游窗口结构、不另立第二套闸结论类型。
pub mod tension_shape;

// 显式再导出清单（禁 `pub use <模块>::*`），只登记类型与常量：**每个业务模块一条**。
//
// 三个样例逐字取 `08-能力-底座与叙事侧.md:2150-2154`（`combat::{Rng, Encounter}` /
// `mini_goap::{Outcome, Report}` / `persona::Persona`）；其余条目按同一口径把各模块的
// `pub` 类型 / `pub` 常量逐名登记（`specs/narrative_agent.md:177`「每个业务模块配一条
// 显式 `pub use` 清单」）。自由函数不经此处登记，经模块路径取用。
//
// 同名消歧：`psyche_conf::SITE`（`construction.psychoanalytic_screen`）与
// `personality_evolution::SITE`（`personality.reflect`）是两个不同位点的同名常量，
// 在 crate 根撞名 ⇒ 各取一个单词别名（[`SCREEN`] / [`REFLECT`]，先例
// `novel` 的 `polish::Outcome as Polished`）；两个模块内部的 `SITE` 原名不动。
pub use combat::{Encounter, Fighter, ROUND_BUDGET, Rng, Segment};
pub use combat_mc::{Error, Forecast, Goal, Limits, MAX_SAMPLES, MIN_ROUNDS, MIN_SAMPLES, Step};
pub use combat_plan::Plan;
pub use construction::{ATTEMPTS, Profile};
pub use mini_goap::{Action, Move, Outcome, Report};
pub use narrative_control::{Control, Gap, Pulse};
pub use persona::Persona;
pub use persona_templates::{Axis, Template};
pub use personality_evolution::{SITE as REFLECT, Shift};
pub use psyche_conf::SITE as SCREEN;
pub use rules::{Body, Registry, Rule, Verdict};
pub use tension_shape::Shape;

/// 本 crate 的错误面：crate 级错误根 + 两个载荷闭集。
///
/// 一个错误面一个错误枚举（`01-契约与错误面.md:232`）；禁 `Other(String)` 兜底。
/// `Error` 不在这里——它落在 [`crate::combat_mc`]（`01-契约与错误面.md:187`）。
pub mod error {
    /// crate 级错误根（跨 crate 消费 ⇒ `#[non_exhaustive]`，`01-契约与错误面.md:233`）。
    #[derive(Debug, thiserror::Error)]
    #[non_exhaustive]
    pub enum Error {
        /// 规则面失败：`name` 是规则名闭集字面，`why` 是失败载荷。
        #[error("规则 {name} 失败：{why}")]
        RuleKind {
            /// 规则名（`&'static str`，不是动词词表）。
            name: &'static str,
            /// 失败载荷。
            why: Why,
        },
        /// 判定面失败：五个可判别情形之一。
        #[error("判定失败：{why}")]
        Judge {
            /// 失败载荷。
            why: Cause,
        },
    }

    /// 规则面失败载荷闭集（三变体，`01-契约与错误面.md:227`）。
    ///
    /// 闭集 enum **不加** `#[non_exhaustive]`：新增变体要让编译器在每处 `match` 报错。
    #[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
    pub enum Why {
        /// 规则类别不在闭集表内。
        #[error("未知规则类别 {name}")]
        UnknownKind {
            /// 规则名。
            name: &'static str,
        },
        /// 规则注册表已锁定，不再接受注册。
        #[error("规则注册表已锁定，拒绝 {name}")]
        RegistryLocked {
            /// 规则名。
            name: &'static str,
        },
        /// 规则返回值类型与声明不符。
        #[error("规则 {name} 的返回类型不符")]
        WrongReturnType {
            /// 规则名。
            name: &'static str,
        },
    }

    /// 判定面失败载荷闭集（五变体，`01-契约与错误面.md:227`）。
    ///
    /// 同因不同面不合并：端口不可用、应答反序列化失败、载荷语义为空、结构校验不过、重试耗尽
    /// 是五条可区分分支。闭集 enum 不加 `#[non_exhaustive]`。
    #[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
    pub enum Cause {
        /// 端口 / 传输层失败、零应答。
        #[error("判定端口不可用")]
        Unavailable,
        /// 应答反序列化失败。
        #[error("判定应答无法解析")]
        Malformed,
        /// 载荷语义为空。
        #[error("判定载荷为空")]
        Empty,
        /// 结构校验不过。
        #[error("判定结果与结构不符")]
        Mismatch,
        /// 重试耗尽。
        #[error("判定重试耗尽")]
        Exhausted,
    }

    impl kernel_schema::port::Error for Error {
        /// 恒为 [`kernel_schema::port::Class::Runtime`]：crate 级错误根承载不可恢复的失败
        /// （表一 `narrative_agent` 行的「可恢复」列 = 否，`01-契约与错误面.md:157`）。
        fn class(&self) -> kernel_schema::port::Class {
            kernel_schema::port::Class::Runtime
        }
    }
}

#[cfg(test)]
mod tests {
    // 本模块的测试不用 `unwrap` / `expect`（错误面全靠 `Display` 与 `class()` 判定），
    // 故不写 `#![expect(clippy::unwrap_used)]`——未兑现的 expect 在 `-D warnings` 下会报错。
    use kernel_schema::port::{Class, Error as PortError};

    use crate::error::{Cause, Error, Why};

    /// 错误根 trait 的实例化：漏 `impl` 编译不过（`01-契约与错误面.md:240`）。
    fn assert_project_error<E: PortError>() {}

    #[test]
    fn error_root_implements_project_error() {
        // 只有 crate 级错误根实现 `port::Error`：两个载荷闭集是判定 / 规则的载荷面，
        // 不是独立的错误类型（`01-契约与错误面.md:227` 把它们列在「载荷闭集」行）。
        assert_project_error::<Error>();
    }

    #[test]
    fn error_root_class_is_runtime() {
        let error = Error::Judge {
            why: Cause::Unavailable,
        };
        assert_eq!(error.class(), Class::Runtime);
    }

    #[test]
    fn rule_kind_error_message_carries_name() {
        let error = Error::RuleKind {
            name: "rule.consistency",
            why: Why::UnknownKind {
                name: "rule.consistency",
            },
        };
        let text = error.to_string();
        assert!(
            text.contains("rule.consistency"),
            "错误文案缺类别名：{text}"
        );
    }

    #[test]
    fn judge_why_five_variants_are_pairwise_distinct() {
        let all = [
            Cause::Unavailable,
            Cause::Malformed,
            Cause::Empty,
            Cause::Mismatch,
            Cause::Exhausted,
        ];
        for (index, left) in all.iter().enumerate() {
            for right in all.iter().skip(index + 1) {
                assert_ne!(left, right);
            }
        }
        // 穷尽 `match`：新增变体时本处编译报错（闭集不加 `#[non_exhaustive]`）。
        for why in all {
            let text = match why {
                Cause::Unavailable => why.to_string(),
                Cause::Malformed => why.to_string(),
                Cause::Empty => why.to_string(),
                Cause::Mismatch => why.to_string(),
                Cause::Exhausted => why.to_string(),
            };
            assert!(!text.is_empty(), "判定载荷缺文案：{why:?}");
        }
    }
}
