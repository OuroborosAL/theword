//! 心理配置数据模型：`Freud` / `Jung` / `Psyche`（纯数据面，零 IO、零状态、零账本）。

use std::collections::BTreeMap;

/// 弗洛伊德三层（本我 / 自我 / 超我）。
#[derive(Clone, Debug, PartialEq)]
pub struct Freud {
    /// 本我。
    pub id: String,
    /// 自我。
    pub ego: String,
    /// 超我。
    pub superego: String,
    /// 核心冲突。
    pub core_conflict: String,
    /// 防御机制与其证据（`{mechanism, evidence}` 对）。
    pub defenses: Vec<(String, String)>,
}

/// 荣格四层。
#[derive(Clone, Debug, PartialEq)]
pub struct Jung {
    /// 原型。
    pub archetype: String,
    /// 人格面具。
    pub persona: String,
    /// 阴影。
    pub shadow: String,
    /// 主导 / 态度 / 劣势功能。
    pub functions: BTreeMap<String, String>,
    /// 个体化阶段。
    pub individuation_stage: String,
}

/// 动力画像 + 防御检查的运行时状态。
#[derive(Clone, Debug, PartialEq)]
pub struct Psyche {
    /// 弗洛伊德三层。
    pub freud: Freud,
    /// 荣格四层。
    pub jung: Jung,
    /// 一致性规则。
    pub consistency_rules: Vec<String>,
    /// 越界风险。
    pub ooc_risks: Vec<String>,
    /// 证据（`{quote, interpretation}` 对）。
    pub evidence: Vec<(String, String)>,
    /// 推演运行时状态（`mood` / `location` / `defense_active`）。
    pub state: BTreeMap<String, String>,
    /// 挂起标志（`{evidence, confidence}` 对）。
    pub ooc_canon_suspend: Vec<(String, String)>,
}
