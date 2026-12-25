//! Agent / Economy 契约类型（类型名与落点已定，字段面待总纲补齐）。

// —— 驱力键集与焦虑档（L1 单源） ——
//
// `narcissistic_supply` / `safety` / `superego_pressure`，对照面 `worldsim/schema.py:51`）
// 与 `:396`（`Mood`：四档闭集，落盘字面「无 / 现实 / 神经症 / 道德」，
// 对照面 `worldsim/schema.py:52`）；`Agent` 的字段面见 `specs/world_mech.md:442`。
//
// 这两个闭集**必须**落在 L1：`world::mech::agents` / `judge` / `consistency` 与
// `world_asm` 同取一份，任何下游都不得自持第二份驱力键集。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

crate::wire_closed_set!(Need {
    LibidoSupply => "libido_supply",
    NarcissisticSupply => "narcissistic_supply",
    Safety => "safety",
    SuperegoPressure => "superego_pressure",
});

crate::wire_closed_set!(Mood {
    None => "无",
    Realistic => "现实",
    Neurotic => "神经症",
    Moral => "道德",
});

/// Agent 契约类型：角色状态（名字 + 四驱力值 + 焦虑 / 攻击性）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Agent {
    /// 角色名（`agent/<名>/…` 的路径段）。
    pub name: String,
    /// 四驱力值（键集闭集 [`Need`]，值域 `[0, 1]`）。
    pub needs: BTreeMap<Need, f64>,
    /// 焦虑值（`[0, anxiety_max]`）。
    pub anxiety: f64,
    /// 攻击性（`[0, aggression_max]`）。
    pub aggression: f64,
}

/// Economy 契约类型：字段面待总纲 §5.2 登记行（`02-crate与目标文件.md:468`）补齐后再落。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Economy {}
