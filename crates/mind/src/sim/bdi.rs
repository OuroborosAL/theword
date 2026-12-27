//! 跨回合可序列化的 BDI（Belief-Desire-Intention）计划与意图快照。
//!
//! 解决 `agent_eval.json` 每次从空 `Plan` 重建、无法跨回合推进/停滞/重规划的缺口：
//! - [`BdiSnapshot`]：带 `schema_version` 的可持久化快照（`Serialize`/`Deserialize`）；
//! - [`BdiSnapshot::step`]：串联既有 [`crate::sim::planning::stall_update`]、
//!   [`crate::sim::planning::should_replan`] 与 [`crate::sim::drives::plan_tick`]，
//!   不修改既有 `planning.rs` / `intents.rs` 公开签名；
//! - [`BdiSnapshot::from_json`] / [`BdiSnapshot::to_json`]：安全 JSON 往返。

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::sim::drives::{Plan, plan_tick};
use crate::sim::intents::{Item, Status};
use crate::sim::planning::{should_replan, stall_update};

/// 跨回合 BDI 意图条目快照（与 [`Item`] 字段同源，可序列化）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct IntentSnapshot {
    /// 待办正文。
    pub text: String,
    /// 当前状态（`open` / `doing` / `done` / `dropped`）。
    pub status: Status,
    /// 优先级（`0.0..=1.0`）。
    pub priority: f32,
    /// 所属角色名。
    pub agent: String,
}

impl IntentSnapshot {
    /// 转为既有 [`Item`]（优先级非有限时回落 `0.5`，否则钳制到 `[0.0, 1.0]`）。
    #[must_use]
    pub fn to_item(&self) -> Item {
        Item {
            text: self.text.clone(),
            status: self.status,
            priority: sanitize_priority(self.priority),
            agent: self.agent.clone(),
        }
    }

    /// 自既有 [`Item`] 构造快照。
    #[must_use]
    pub fn from_item(item: &Item) -> Self {
        Self {
            text: item.text.clone(),
            status: item.status,
            priority: sanitize_priority(item.priority),
            agent: item.agent.clone(),
        }
    }
}

/// 跨回合计划状态快照（精确镜像 [`Plan`] 六字段）。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PlanSnapshot {
    /// 当前计划文本（空串表示尚未立计划）。
    pub text: String,
    /// 计划进展净值（与 `planning::stall_update` 同口径）。
    pub prog: f32,
    /// 滞后停滞标记。
    pub stall: bool,
    /// 当前计划步骤列表。
    #[serde(default)]
    pub steps: Vec<String>,
    /// 距上次重规划经过的回合数。
    #[serde(default)]
    pub since_replan: u32,
    /// 已尝试并放弃的目标历史。
    #[serde(default)]
    pub tried: Vec<String>,
}

impl PlanSnapshot {
    /// 自既有 [`Plan`] 构造快照。
    #[must_use]
    pub fn from_plan(plan: &Plan) -> Self {
        Self {
            text: plan.text.clone(),
            prog: sanitize_finite(plan.prog),
            stall: plan.stall,
            steps: plan.steps.clone(),
            since_replan: plan.since_replan,
            tried: plan.tried.clone(),
        }
    }

    /// 转为既有 [`Plan`] 供 `planning` / `drives` 函数直接消费。
    #[must_use]
    pub fn to_plan(&self) -> Plan {
        Plan {
            text: self.text.clone(),
            prog: sanitize_finite(self.prog),
            stall: self.stall,
            steps: self.steps.clone(),
            since_replan: self.since_replan,
            tried: self.tried.clone(),
        }
    }
}

/// 单次 [`BdiSnapshot::step`] 的状态转移结论。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BdiTransition {
    /// 本回合取得推进。
    Progressed,
    /// 本回合受阻或无进展，但尚未触发重规划阈值。
    Stalled,
    /// 已满足滞后停滞与防抖双条件，需要重规划新目标。
    ReplanRequired,
    /// 目标已标记完成。
    Completed,
    /// 目标已标记放弃。
    Abandoned,
}

/// 跨回合可序列化的角色 BDI 状态快照。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BdiSnapshot {
    /// 快照模式版本号（当前为 [`BdiSnapshot::SCHEMA_VERSION`]）。
    pub schema_version: u32,
    /// 当前计划状态（镜像 [`Plan`]）。
    pub plan: PlanSnapshot,
    /// 当前活跃意图列表。
    #[serde(default)]
    pub active_intents: Vec<IntentSnapshot>,
    /// 累计完成目标数。
    #[serde(default)]
    pub completed_count: u64,
    /// 累计放弃/重规划目标数。
    #[serde(default)]
    pub abandoned_count: u64,
}

impl Default for BdiSnapshot {
    fn default() -> Self {
        Self {
            schema_version: Self::SCHEMA_VERSION,
            plan: PlanSnapshot::default(),
            active_intents: Vec::new(),
            completed_count: 0,
            abandoned_count: 0,
        }
    }
}

impl BdiSnapshot {
    /// 当前 BDI 快照模式版本号。
    pub const SCHEMA_VERSION: u32 = 1;

    /// 以初始目标文本创建空 BDI 快照。
    #[must_use]
    pub fn new(goal: &str) -> Self {
        let mut snap = Self::default();
        let trimmed = goal.trim();
        if !trimmed.is_empty() {
            snap.plan.text = trimmed.to_owned();
        }
        snap
    }

    /// 从 JSON 值安全反序列化；版本不匹配或形状损坏时返回 `None`（不 panic）。
    #[must_use]
    pub fn from_json(value: &Value) -> Option<Self> {
        let mut snap: Self = serde_json::from_value(value.clone()).ok()?;
        if snap.schema_version != Self::SCHEMA_VERSION {
            return None;
        }
        snap.plan.prog = sanitize_finite(snap.plan.prog);
        for intent in &mut snap.active_intents {
            intent.priority = sanitize_priority(intent.priority);
        }
        Some(snap)
    }

    /// 序列化为 JSON 值（内部保证浮点字段有限）。
    #[must_use]
    pub fn to_json(&self) -> Value {
        let mut clean = self.clone();
        clean.plan.prog = sanitize_finite(clean.plan.prog);
        for intent in &mut clean.active_intents {
            intent.priority = sanitize_priority(intent.priority);
        }
        serde_json::to_value(clean).unwrap_or(Value::Null)
    }

    /// 推进一步跨回合 BDI 状态机（串联既有 `planning` 停滞/重规划判定与 `drives::plan_tick`）。
    ///
    /// - 当前无计划且传入非空 `goal` 时，自动接纳该目标并重置节拍；
    /// - `progressed && !blocked` ⇒ 推进净进展并记 [`BdiTransition::Progressed`]；
    /// - 否则（受阻或无进展）⇒ 推进滞后停滞；满足 `should_replan` 双条件时将旧目标记入
    ///   `tried`、递增 `abandoned_count`、清空当前计划并返回 [`BdiTransition::ReplanRequired`]，
    ///   否则返回 [`BdiTransition::Stalled`]。
    pub fn step(&mut self, goal: &str, progressed: bool, blocked: bool) -> BdiTransition {
        let mut plan = self.plan.to_plan();
        let trimmed_goal = goal.trim();

        if plan.text.trim().is_empty() && !trimmed_goal.is_empty() {
            plan.text = trimmed_goal.to_owned();
            plan.prog = 0.0;
            plan.stall = false;
            plan.since_replan = 0;
        }

        if plan.text.trim().is_empty() && plan.steps.is_empty() {
            self.plan = PlanSnapshot::from_plan(&plan);
            return BdiTransition::ReplanRequired;
        }

        let stalled = blocked || !progressed;
        stall_update(&mut plan, stalled);
        plan_tick(&mut plan);

        if !stalled {
            for intent in &mut self.active_intents {
                if intent.text == plan.text && intent.status == Status::Open {
                    intent.status = Status::Doing;
                }
            }
            self.plan = PlanSnapshot::from_plan(&plan);
            return BdiTransition::Progressed;
        }

        if should_replan(&plan, true) {
            let old = plan.text.trim().to_owned();
            if !old.is_empty() && !plan.tried.contains(&old) {
                plan.tried.push(old.clone());
            }
            self.mark_intent_terminal(&old, Status::Dropped);
            self.abandoned_count = self.abandoned_count.saturating_add(1);
            plan.text.clear();
            plan.steps.clear();
            plan.prog = 0.0;
            plan.stall = false;
            plan.since_replan = 0;
            self.plan = PlanSnapshot::from_plan(&plan);
            return BdiTransition::ReplanRequired;
        }

        self.plan = PlanSnapshot::from_plan(&plan);
        BdiTransition::Stalled
    }

    /// 显式标记指定目标完成，更新活跃意图并递增 `completed_count`。
    pub fn mark_completed(&mut self, goal: &str) -> BdiTransition {
        let trimmed = goal.trim();
        self.mark_intent_terminal(trimmed, Status::Done);
        self.completed_count = self.completed_count.saturating_add(1);
        if self.plan.text.trim() == trimmed {
            self.plan.text.clear();
            self.plan.steps.clear();
            self.plan.prog = 0.0;
            self.plan.stall = false;
            self.plan.since_replan = 0;
        }
        BdiTransition::Completed
    }

    /// 显式标记指定目标放弃，记入 `tried`、更新活跃意图并递增 `abandoned_count`。
    pub fn mark_abandoned(&mut self, goal: &str) -> BdiTransition {
        let trimmed = goal.trim();
        if !trimmed.is_empty() && !self.plan.tried.iter().any(|t| t == trimmed) {
            self.plan.tried.push(trimmed.to_owned());
        }
        self.mark_intent_terminal(trimmed, Status::Dropped);
        self.abandoned_count = self.abandoned_count.saturating_add(1);
        if self.plan.text.trim() == trimmed {
            self.plan.text.clear();
            self.plan.steps.clear();
            self.plan.prog = 0.0;
            self.plan.stall = false;
            self.plan.since_replan = 0;
        }
        BdiTransition::Abandoned
    }

    fn mark_intent_terminal(&mut self, goal: &str, terminal: Status) {
        if goal.is_empty() {
            return;
        }
        self.active_intents.retain(|intent| {
            if intent.text.trim() != goal {
                return true;
            }
            let mut item = intent.to_item();
            let _ = item.transition(terminal);
            false
        });
    }
}

fn sanitize_finite(value: f32) -> f32 {
    if value.is_finite() { value } else { 0.0 }
}

fn sanitize_priority(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.5
    }
}

#[cfg(test)]
mod tests {
    use super::{BdiSnapshot, BdiTransition, IntentSnapshot};
    use crate::sim::intents::Status;

    #[test]
    fn bdi_progress_stall_and_replan_across_turns() {
        let mut bdi = BdiSnapshot::new("护送商队");
        bdi.active_intents.push(IntentSnapshot {
            text: "护送商队".to_owned(),
            status: Status::Open,
            priority: 0.8,
            agent: "林".to_owned(),
        });

        // Turn 1: progresses -> intent transitions Open -> Doing.
        assert_eq!(bdi.step("护送商队", true, false), BdiTransition::Progressed);
        assert_eq!(bdi.active_intents[0].status, Status::Doing);
        assert_eq!(bdi.plan.since_replan, 1);

        // Turns 2..=5: blocked turns drain prog from +1 -> 0 -> -1 -> -2 -> -3 (STALL_LIMIT = 3).
        assert_eq!(bdi.step("护送商队", false, true), BdiTransition::Stalled);
        assert_eq!(bdi.step("护送商队", false, true), BdiTransition::Stalled);
        assert_eq!(bdi.step("护送商队", false, true), BdiTransition::Stalled);
        assert_eq!(
            bdi.step("护送商队", false, true),
            BdiTransition::ReplanRequired
        );
        assert_eq!(bdi.abandoned_count, 1);
        assert!(bdi.active_intents.is_empty());
        assert_eq!(bdi.plan.tried, vec!["护送商队".to_owned()]);
        assert!(bdi.plan.text.is_empty());

        // Turn 6: new goal is adopted cleanly after replan.
        assert_eq!(bdi.step("改走水路", true, false), BdiTransition::Progressed);
        assert_eq!(bdi.plan.text, "改走水路");
        assert_eq!(bdi.mark_completed("改走水路"), BdiTransition::Completed);
        assert_eq!(bdi.completed_count, 1);
        assert!(bdi.plan.text.is_empty());
    }

    #[test]
    fn bdi_json_roundtrip_and_version_guard() {
        let mut bdi = BdiSnapshot::new("调查码头");
        bdi.active_intents.push(IntentSnapshot {
            text: "调查码头".to_owned(),
            status: Status::Doing,
            priority: 1.5,
            agent: "陈".to_owned(),
        });
        bdi.completed_count = 2;
        bdi.abandoned_count = 1;

        let json = bdi.to_json();
        let restored = BdiSnapshot::from_json(&json);
        assert!(restored.is_some());
        if let Some(restored) = restored {
            assert_eq!(restored.schema_version, BdiSnapshot::SCHEMA_VERSION);
            assert_eq!(restored.plan.text, "调查码头");
            assert_eq!(restored.active_intents.len(), 1);
            assert!((restored.active_intents[0].priority - 1.0).abs() < f32::EPSILON);
            assert_eq!(restored.completed_count, 2);
            assert_eq!(restored.abandoned_count, 1);
        }

        let mut bad_ver = json;
        bad_ver["schema_version"] = serde_json::json!(999);
        assert!(BdiSnapshot::from_json(&bad_ver).is_none());
        assert!(BdiSnapshot::from_json(&serde_json::json!("bad")).is_none());
    }
}
