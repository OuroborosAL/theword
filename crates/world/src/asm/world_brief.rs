//! `world` 子模块：单角色感知快照（`Perception`）、全状态简报（`ActorBrief`）、
//! 判定环境上下文（`EnvCtx`）与回合轻量涌现计数（`TurnMetrics`）。

use super::*;

/// 供行动规划器消费的单角色只读感知快照（阶段 C：`perceive_snapshot`）。
#[derive(Clone, Debug, PartialEq)]
pub struct Perception {
    /// 行动者名。
    pub actor: String,
    /// 当前位置（未落位时 `None`）。
    pub location: Option<String>,
    /// 全部合法地点名表。
    pub places: Vec<String>,
    /// 其他在册存活角色名表。
    pub other_agents: Vec<String>,
    /// 与行动者同格的其他存活角色（规划器 `others` / 非 steal 交易对象的授权名册）。
    pub co_located_agents: Vec<String>,
    /// 当前环境天光（未知时 `None`）。
    pub ambient_light: Option<f64>,
    /// 当前声誉值。
    pub reputation: f64,
    /// 该角色亲眼目击过的最近历史事件摘要。
    pub memories: Vec<String>,
    /// 世界观约束规则（来自 `af_world`）。
    pub world_rules: Vec<String>,
    /// 当前天况强度（0.0–1.0+，来自 `weather`）。
    pub weather_level: f64,
    /// 当前五档天况文案（如 `无风` / `扬沙` / `沙尘暴`）。
    pub weather_text: String,
    /// 当前回合号。
    pub turn: i64,
    /// 当前日内小时（未知时 `None`）。
    pub hour: Option<f64>,
    /// 当前持有的具名物品。
    pub items: Vec<serde_json::Value>,
    /// 当前主观信念。
    pub beliefs: Vec<serde_json::Value>,
}

/// 单角色全状态只读认知/身体/社交投影（Batch 1 增量出口；不影响现有 `Perception` 字段面）。
#[derive(Clone, Debug, PartialEq)]
pub struct ActorBrief {
    /// 行动者名。
    pub actor: String,
    /// 当前位置（未落位时 `None`）。
    pub location: Option<String>,
    /// 当前阵营（缺省 `None`）。
    pub faction: Option<String>,
    /// 与行动者同格的其他存活角色。
    pub co_located_agents: Vec<String>,
    /// 其他在册存活角色全集。
    pub other_agents: Vec<String>,
    /// 关键驱力值映射（`libido_supply` 等四键）。
    pub needs: std::collections::BTreeMap<String, f64>,
    /// 当前资产余额映射（`钱` / `粮食` / `物料`，及非零存款/贷款）。
    pub balances: std::collections::BTreeMap<String, i64>,
    /// 当前未清债务条目（含 `due_turn` 与 `status`）。
    pub debts: Vec<serde_json::Value>,
    /// 耳闻/谣言摘要。
    pub whispers: Vec<String>,
    /// 有向信任映射：他人对行动者的信任 `rel/{other}/{actor}/trust`（与 settle 写入同向）。
    pub trust_map: std::collections::BTreeMap<String, f64>,
    /// 当前持有的具名物品（`World::items_of`；无物品时为空表）。
    pub items: Vec<serde_json::Value>,
    /// 当前主观信念（`World::beliefs_of`；无信念时为空表）。
    pub beliefs: Vec<serde_json::Value>,
    /// 本角色阵营对其他阵营的有向立场（无阵营时为空表）。
    pub faction_stances: std::collections::BTreeMap<String, f64>,
    /// 当前天气/沙尘暴露剂量。
    pub exposure_dose: f64,
    /// 当前声誉值。
    pub reputation: f64,
    /// 当前日序（0 起）。
    pub day: u32,
    /// 当前日内小时（未知时 `None`）。
    pub hour: Option<f64>,
    /// 当前回合号。
    pub turn: i64,
    /// 当前天况强度。
    pub weather_level: f64,
    /// 当前五档天况文案。
    pub weather_text: String,
    /// 当前环境天光（未知时 `None`）。
    pub ambient_light: Option<f64>,
}

/// 单回合轻量涌现计数器（供 Batch 2 接入 `metrics.rs`）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TurnMetrics {
    /// 本回合是否发生跨格移动。
    pub moved: bool,
    /// 本回合是否发生交易交割。
    pub traded: bool,
    /// 本回合新增债务条数。
    pub debts_added: u32,
    /// 本回合新触发逾期债务条数。
    pub debts_overdue: u32,
    /// 本回合是否产出重大事件。
    pub major_event: bool,
    /// 本回合死亡人数。
    pub deaths: u32,
    /// 本回合谣言传播条数。
    pub rumors_propagated: u32,
    /// 本回合天气暴露超阈扣减次数。
    pub exposure_penalties: u32,
}

impl World {
    /// 最近一回合的轻量涌现计数。
    #[must_use]
    pub fn last_turn_metrics(&self) -> &TurnMetrics {
        &self.last_metrics
    }

    /// 取出并重置最近一回合的轻量涌现计数（避免 `moved` 等跨回合残留）。
    pub fn take_turn_metrics(&mut self) -> TurnMetrics {
        std::mem::take(&mut self.last_metrics)
    }

    /// 构造供 `judge::Ctx` 使用的只读环境与约束上下文（不新增 LLM 票）。
    pub(crate) fn judge_env_ctx(&mut self, actor: &str) -> crate::mech::judge::EnvCtx {
        let location = self.agent_location(actor);
        let ambient_light = self.ambient_light();
        let exposure_dose = self.agent_exposure_dose(actor);
        let debts_count = self
            .agent_debts(actor)
            .into_iter()
            .filter(|v| v.get("status").and_then(serde_json::Value::as_str) != Some("settled"))
            .count();
        let mut needs = std::collections::BTreeMap::new();
        for need in kernel::schema::schema_actor::Need::ALL {
            if let Some(v) = self
                .store
                .state_mut()
                .read(&format!("agent/{actor}/{}", need.as_str()))
                .and_then(|e| e.value.as_f64())
                .filter(|v| v.is_finite())
            {
                needs.insert(need.as_str().to_string(), v);
            }
        }
        let rules = self
            .worldview
            .as_ref()
            .map(|view| view.constraints().to_vec())
            .unwrap_or_default();
        crate::mech::judge::EnvCtx {
            location,
            weather_text: Some(self.weather.text()),
            ambient_light,
            rules,
            needs,
            exposure_dose: (exposure_dose > 0.0).then_some(exposure_dose),
            debts_count,
        }
    }

    /// 构造单角色全状态认知/身体/社交只读投影（使用 `entries_with_prefix` 单次前缀读取）。
    pub fn actor_brief(&mut self, actor: &str) -> ActorBrief {
        let prefix = format!("agent/{actor}/");
        let entries = self.store.state_mut().entries_with_prefix(&prefix);
        let mut by_suffix: std::collections::BTreeMap<&str, &serde_json::Value> =
            std::collections::BTreeMap::new();
        for (k, entry) in &entries {
            if let Some(suffix) = k.strip_prefix(&prefix) {
                by_suffix.insert(suffix, &entry.value);
            }
        }
        let location = by_suffix
            .get("location")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let faction = by_suffix
            .get("faction")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .map(str::to_string);
        let mut needs = std::collections::BTreeMap::new();
        for need in kernel::schema::schema_actor::Need::ALL {
            if let Some(v) = by_suffix
                .get(need.as_str())
                .and_then(|val| val.as_f64())
                .filter(|v| v.is_finite())
            {
                needs.insert(need.as_str().to_string(), v);
            }
        }
        let debts = by_suffix
            .get("debts")
            .and_then(|v| v.as_array())
            .map(|items| {
                items
                    .iter()
                    .filter(|v| {
                        v.get("status").and_then(serde_json::Value::as_str) != Some("settled")
                    })
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        let whispers = by_suffix
            .get("whispers")
            .and_then(|v| v.as_array())
            .map(|items| {
                items
                    .iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        let exposure_dose = by_suffix
            .get("exposure_dose")
            .and_then(|v| v.as_f64())
            .filter(|v| v.is_finite() && *v >= 0.0)
            .unwrap_or(0.0);
        let reputation = by_suffix
            .get("reputation")
            .and_then(|v| v.as_f64())
            .filter(|v| v.is_finite())
            .unwrap_or(0.0);
        let inbound_suffix = format!("/{actor}/trust");
        let mut trust_map = std::collections::BTreeMap::new();
        for (k, entry) in self.store.state_mut().entries_with_prefix("rel/") {
            if let Some(other) = k
                .strip_prefix("rel/")
                .and_then(|rest| rest.strip_suffix(&inbound_suffix))
                && !other.is_empty()
                && !other.contains('/')
                && let Some(v) = entry.value.as_f64()
                && v.is_finite()
            {
                trust_map.insert(other.to_string(), v);
            }
        }
        let mut other_agents = Vec::new();
        let mut co_located_agents = Vec::new();
        for name in self.agent_registry() {
            if name == actor || !self.agent_alive(&name) {
                continue;
            }
            if location.is_some() && self.agent_location(&name) == location {
                co_located_agents.push(name.clone());
            }
            trust_map.entry(name.clone()).or_insert(0.0);
            other_agents.push(name);
        }
        let balances = self.economy.balances_of(actor);
        let ambient_light = self.ambient_light();
        let items = self.items_of(actor);
        let beliefs = self.beliefs_of(actor);
        let mut faction_stances = std::collections::BTreeMap::new();
        if let Some(own) = faction.as_deref() {
            let mut other_factions = std::collections::BTreeSet::new();
            for name in &other_agents {
                if let Some(other_faction) = self.agent_faction(name)
                    && other_faction != own
                {
                    other_factions.insert(other_faction);
                }
            }
            for other_faction in other_factions {
                let stance = self.faction_stance(own, &other_faction);
                faction_stances.insert(other_faction, stance);
            }
        }
        ActorBrief {
            actor: actor.to_string(),
            location,
            faction,
            co_located_agents,
            other_agents,
            needs,
            balances,
            debts,
            whispers,
            trust_map,
            items,
            beliefs,
            faction_stances,
            exposure_dose,
            reputation,
            day: self.clock.day(),
            hour: self.clock.hour(),
            turn: self.clock.turn(),
            weather_level: self.weather.level(),
            weather_text: self.weather.text(),
            ambient_light,
        }
    }

    /// 构造供阶段 C 行动规划器消费的只读感知快照（严格基于私有记忆与环境真值）。
    pub fn perceive_snapshot(&mut self, actor: &str, mem_limit: usize) -> Perception {
        let location = self.agent_location(actor);
        let ambient_light = self.ambient_light();
        let reputation = self.agent_reputation(actor);
        let memories = self.recall_agent_memory(actor, mem_limit);
        let mut other_agents = Vec::new();
        let mut co_located_agents = Vec::new();
        for name in self.agent_registry() {
            if name != actor && self.agent_alive(&name) {
                if location.is_some() && self.agent_location(&name) == location {
                    co_located_agents.push(name.clone());
                }
                other_agents.push(name);
            }
        }
        let world_rules = self
            .worldview
            .as_ref()
            .map(|view| view.constraints().to_vec())
            .unwrap_or_default();
        Perception {
            actor: actor.to_string(),
            location,
            places: self.places.clone(),
            other_agents,
            co_located_agents,
            ambient_light,
            reputation,
            memories,
            world_rules,
            weather_level: self.weather.level(),
            weather_text: self.weather.text(),
            turn: self.clock.turn(),
            hour: self.clock.hour(),
            items: self.items_of(actor),
            beliefs: self.beliefs_of(actor),
        }
    }
}
