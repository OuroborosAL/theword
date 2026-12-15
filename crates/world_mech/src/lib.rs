//! `world_mech`：世界机制（L3）——经济交割、K 票 × 四步判定（经注入的判定端口）、
//! 角色状态机、审计与成本台账、事中一致性哨兵、天气、光场与视线、世界观接线、
//! 书载观察面、LLM 答案缓存。
//!
//! 本文件是 crate 根，做三件事：
//!
//! 依赖面（`02-crate与目标文件.md:163`）：工作区 `kernel_schema` / `kernel_engine` /
//! `kernel_store`；第三方 `serde` / `serde_json` / `serde_yaml` / `thiserror` / `tracing`。
//! **禁用** `llm_client` / `narrative_*` / `novel` / `decon`：判定只经注入的
//! `&dyn kernel_schema::port::Ask`，本 crate 的依赖表里没有 `llm_client`。

#![forbid(unsafe_code)]
#![warn(unreachable_pub)]
#![warn(missing_debug_implementations)]
#![warn(missing_docs)]

/// 本域降级账本的再导出面：账本本体是 L1 的 `kernel_schema::port::Ledger`，
/// 本 crate 只持有一个实例；本模块另实现 crate 级错误根的 `Error` 形面。
pub mod degrade;

/// 配置单源：八段 YAML 装配期一次反序列化进不可变快照（`config::Snapshot`）。
pub mod config;

/// 角色建档与驱力 / needs 状态。
pub mod agents;

/// 唯一交割台：两闸 + 结算单点 + 交割行。
pub mod economy;

/// 判定层：K 票 × 四步判定链，判定只经注入的判定端口。
pub mod judge;

/// LLM 答案缓存：键取 L1 的 `kernel_schema::cache::cache_key`。
pub mod llmcache;

/// 对账 / 回滚留痕 / 成本台账；守恒面是本 crate 唯一的 `Audit` 错误面。
pub mod audit;

/// 事中一致性哨兵：四类判据纯函数，零 LLM。
pub mod consistency;

/// 天气推进：强度曲线、五档文案、室内掩码。
pub mod weather;

/// 光场与视线：传播核、目击者判定（观察者 / 目标用两个 newtype 区分）。
pub mod sight;

/// AfWorld 背景接线：四键只读视图 + 三态诊断。
pub mod worldview;

/// 书载观察承接面：气候档位覆盖、书载天光、行表校验。
pub mod obsface;

//
// crate 级错误面定义在本文件的私有模块 `root` 里，经此清单登记到 crate 根：
// 外界只经 `world_mech::Error` / `world_mech::Config` /
// `world_mech::Reject` / `world_mech::Trade` / `world_mech::Reconcile`
// 五个短名取用；12 个模块的公开面走模块限定路径（`world_mech::config::Snapshot` 等），
// 不在 crate 根重复登记。
pub use root::{Config, Error, Reconcile, Reject, Trade};

/// crate 级错误面的私有定义模块：crate 级错误根与四个载荷闭集。
mod root {
    use std::path::PathBuf;

    /// crate 级错误根（五变体；契约表 `01-契约与错误面.md:154`）。
    ///
    /// `#[non_exhaustive]`：跨 crate 消费的错误枚举一律加此标记
    /// （`01-契约与错误面.md:234`）；crate 内仍可穷尽匹配（编译器在 crate 内不要求
    /// 通配臂，新增变体时 crate 内的 `match` 全部报错）。
    #[derive(Debug, thiserror::Error)]
    #[non_exhaustive]
    pub enum Error {
        /// 配置错误：八段 YAML 的语法 / 结构 / 值域问题。
        #[error("配置错误：{origin}:{line}（{why:?}）")]
        Config {
            /// 出错的配置文件路径。
            origin: PathBuf,
            /// 出错行号（从 1 起）。
            line: u32,
            /// 失败面。
            why: Config,
        },
        /// 预算耗尽：判定链的预算闸取不到票（由上层吸收成失败票）。
        #[error("预算耗尽：回合类 {turn_class:?}")]
        BudgetExhausted {
            /// 回合类（L1 `kernel_schema::model::Class` 五档）。
            turn_class: kernel_schema::model::Class,
        },
        /// af_world 背景拒收：一律拒收，不出半截对象。
        #[error("af_world 拒收：{path}（{why:?}）")]
        AfWorldReject {
            /// 被拒收的产物路径。
            path: PathBuf,
            /// 拒收面。
            why: Reject,
        },
        /// 经济交割失败。
        #[error("经济交割失败：{why:?}")]
        Economy {
            /// 失败面。
            why: Trade,
        },
        /// 审计 / 对账失败：守恒不平只由 `audit::check_conservation` 产出。
        #[error("审计失败：{why:?}")]
        Audit {
            /// 失败面。
            why: Reconcile,
        },
    }

    /// 配置失败面（五变体；契约表 `01-契约与错误面.md:223`）。
    ///
    /// 八段 YAML 的语法与结构错误面。**不加** `#[non_exhaustive]`：本闭集在 crate 内
    /// 要穷尽匹配（`01-契约与错误面.md:234` 只给「跨 crate 消费的**错误类型**」加标记，
    /// 载荷闭集不加）。
    ///
    /// 闭集手写而不走 `kernel_schema::wire_closed_set!`：该宏只展开**无载荷**变体，
    /// 本闭集四个变体带载荷（`Syntax { line: u32 }` 等），宏的表形状表达不了。
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub enum Config {
        /// YAML 语法错。
        Syntax {
            /// 出错行号（从 1 起）。
            line: u32,
        },
        /// 必填键缺失。
        MissingKey {
            /// 缺失的键名。
            key: &'static str,
        },
        /// 未知键（表外键）。
        UnknownKey {
            /// 表外的键名。
            key: String,
        },
        /// 类型不符。
        BadType {
            /// 类型不符的键名。
            key: &'static str,
        },
        /// 值越界（如每档槽数小于判定步数 4）。
        OutOfRange {
            /// 越界的键名。
            key: &'static str,
        },
    }

    /// af_world 拒收面（三变体；契约表 `01-契约与错误面.md:224`）。
    ///
    /// 三个变体分别对应：生产面缺 / 陈腐 / 形状不符。
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Reject {
        /// 产物缺失。
        Missing,
        /// 产物陈腐。
        Stale,
        /// 形状不符。
        ShapeMismatch,
    }

    /// 经济失败面（八变体；契约表 `01-契约与错误面.md:225`）。
    ///
    /// 守恒不平**不在**本闭集内：守恒不平的唯一错误面是
    /// `Error::Audit { why: Reconcile::NotConserved }`（`02-crate与目标文件.md:170`）。
    ///
    /// 闭集手写而不走 `kernel_schema::wire_closed_set!`：该宏只展开无载荷变体，
    /// 本闭集两个变体带载荷（`BadAccount(&'static str)` /
    /// `NegativeBalance { account: &'static str, got: i64 }`）。
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub enum Trade {
        /// 交易台未装。
        Uninstalled,
        /// 交易台重复安装。
        AlreadyInstalled,
        /// 账目串不可解析。
        BadAccount(&'static str),
        /// 余额转负。
        NegativeBalance {
            /// 账目名。
            account: &'static str,
            /// 结算后的余额（负值）。
            got: i64,
        },
        /// mode 表外。
        BadMode(&'static str),
        /// 交割要素不合法（数量 ≤ 0 / 货品为空 / 转移口缺端点）。
        BadDeal,
        /// 转移口两端同名。
        SameEndpoint,
        /// 助推物不在闭集内。
        BadBoostItem,
    }

    /// 审计失败面（四变体；契约表 `01-契约与错误面.md:226`）。
    ///
    /// 闭集手写而不走 `kernel_schema::wire_closed_set!`：该宏只展开无载荷变体，
    /// 本闭集两个变体带载荷（`BadRow { field: &'static str }` /
    /// `UnknownRollbackKind { kind: String }`）。
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub enum Reconcile {
        /// 守恒不平（唯一产出点：`audit::check_conservation`）。
        NotConserved,
        /// 回滚未留痕。
        SilentRollback,
        /// 账行字段不合形。
        BadRow {
            /// 不合形的字段名。
            field: &'static str,
        },
        /// 回滚 kind 不在闭集内。
        UnknownRollbackKind {
            /// 表外的回滚 kind。
            kind: String,
        },
    }
}
