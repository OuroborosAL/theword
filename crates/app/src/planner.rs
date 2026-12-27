//! 阶段 C：自主行动规划器（LLM 结构化 `ActionProposal` + 确定性规则 fallback）。
//!
//! - 离线/解析失败/复读熔断时，诚实回退至 [`deterministic_fallback`] 并标记
//!   [`ProposalSource::Fallback`]（不伪装 LLM 输出）。
//! - 实时 LLM 窗口到来后，无需改动调用方即可输出结构化移动/交易/言说/行动提案。

use kernel::schema::consts::Model;
use kernel::schema::port::{Ask, Request};
use serde::{Deserialize, Serialize};
use world::asm::turn::{Kind, Plan};
use world::asm::world::Perception;

/// 规划来源：区分真 LLM 提案与离线确定性规则回退。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProposalSource {
    /// 由 LLM 返回并通过校验的结构化提案。
    Llm,
    /// 离线或解析失败时的确定性规则回退。
    Fallback,
}

/// 可选经济交易提案（交由 `World::apply_trade` 过两闸执行）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TradeProposal {
    /// 交易模式（如 `"transfer"` / `"trade"` / `"gift"` / `"steal"`）。
    pub mode: String,
    /// 接收方角色名。
    pub dst: String,
    /// 货品名（`"钱"` / `"粮食"` / `"物料"`）。
    pub good: String,
    /// 正整数数量。
    pub qty: i64,
}

/// 结构化行动提案：由规划器生成，驱动移动、判定、言说与交易。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionProposal {
    /// `"act"` 或 `"speech"`。
    pub kind: String,
    /// 具体行动或台词内容。
    pub action: String,
    /// 在场互动对象（自动过滤至合法存活名册）。
    #[serde(default)]
    pub others: Vec<String>,
    /// 若需先跨格移动，填写目标地点名（必须位于 `places`）。
    #[serde(default)]
    pub target_location: Option<String>,
    /// 若判定通过后需执行交易，填写交易提案。
    #[serde(default)]
    pub trade: Option<TradeProposal>,
}

/// 规划器默认采样温度。
pub const PLANNER_TEMPERATURE: f64 = 0.4;

/// 日志预览最大字符数（避免长文本刷屏）。
const LOG_PREVIEW_CHARS: usize = 160;

/// 经济系统合法货品闭集（与 `world::mech::economy` 同口径）。
const VALID_GOODS: [&str; 3] = ["钱", "粮食", "物料"];

const PROPOSAL_SCHEMA: &str = r#"{"type":"object","required":["kind","action"],"properties":{"kind":{"type":"string","enum":["act","speech"]},"action":{"type":"string"},"others":{"type":"array","items":{"type":"string"}},"target_location":{"type":["string","null"]},"trade":{"type":["object","null"],"required":["mode","dst","good","qty"],"properties":{"mode":{"type":"string"},"dst":{"type":"string"},"good":{"type":"string"},"qty":{"type":"integer"}}}}}"#;

/// 生成本回合行动提案：优先调用注入的 `Ask` 端口，失败或非法时回退至确定性规则。
pub async fn propose_action(
    perception: &Perception,
    goals: &[String],
    port: &dyn Ask,
    model: &str,
) -> (ActionProposal, ProposalSource) {
    let prompt = serde_json::json!({
        "actor": perception.actor,
        "location": perception.location,
        "places": perception.places,
        "other_agents": perception.other_agents,
        "ambient_light": perception.ambient_light,
        "reputation": perception.reputation,
        "memories": perception.memories,
        "world_rules": perception.world_rules,
        "weather_level": perception.weather_level,
        "weather_text": perception.weather_text,
        "goals": goals,
        "turn": perception.turn,
        "hour": perception.hour,
    });
    let user = match serde_json::to_string(&prompt) {
        Ok(text) => text,
        Err(_) => {
            return (
                deterministic_fallback(perception, goals),
                ProposalSource::Fallback,
            );
        }
    };
    let req = Request {
        model: model.to_string(),
        kind: Model::JudgeAgency,
        system: "你是世界推演的角色行动规划器。仅输出合法 JSON ActionProposal，禁止额外说明。"
            .to_string(),
        user,
        schema_json: Some(PROPOSAL_SCHEMA.to_string()),
        temperature: PLANNER_TEMPERATURE,
        timeout: None,
    };
    match port.ask(&req).await {
        Ok(reply) => {
            if let Some(proposal) = parse_proposal(&reply.text, perception) {
                (proposal, ProposalSource::Llm)
            } else {
                let preview: String = reply.text.chars().take(LOG_PREVIEW_CHARS).collect();
                tracing::warn!(
                    actor = %perception.actor,
                    turn = perception.turn,
                    preview = %preview,
                    "planner falling back after invalid LLM proposal"
                );
                (
                    deterministic_fallback(perception, goals),
                    ProposalSource::Fallback,
                )
            }
        }
        Err(err) => {
            tracing::warn!(
                actor = %perception.actor,
                turn = perception.turn,
                error = %err,
                "planner falling back after LLM request error"
            );
            (
                deterministic_fallback(perception, goals),
                ProposalSource::Fallback,
            )
        }
    }
}

/// 严格清洗并校验 LLM 返回的 JSON 提案（剥除思考段与 Markdown 围栏，拦截非法地点/角色/交易/复读）。
#[must_use]
pub fn parse_proposal(raw: &str, perception: &Perception) -> Option<ActionProposal> {
    let (cleaned, tripped) = crate::wiring::sanitize_reply_text(raw);
    if tripped.is_some() {
        return None;
    }
    let unfenced = llm::parse::strip_fence(cleaned.trim());
    let mut proposal: ActionProposal = serde_json::from_str(unfenced).ok()?;
    proposal.action = proposal.action.trim().to_string();
    if proposal.action.is_empty() {
        return None;
    }
    proposal.kind = match proposal.kind.trim() {
        "speech" => "speech".to_string(),
        "act" => "act".to_string(),
        _ => return None,
    };
    // 过滤非法/自身互动对象并保序去重。
    let mut seen = std::collections::HashSet::new();
    proposal.others.retain(|name| {
        name != &perception.actor
            && perception.other_agents.iter().any(|other| other == name)
            && seen.insert(name.clone())
    });
    if let Some(dest) = proposal.target_location.as_ref()
        && (Some(dest.as_str()) == perception.location.as_deref()
            || !perception.places.iter().any(|place| place == dest))
    {
        tracing::debug!(
            actor = %perception.actor,
            dest = %dest,
            current = ?perception.location,
            "planner dropped redundant or invalid target_location"
        );
        proposal.target_location = None;
    }
    if let Some(trade) = proposal.trade.as_ref() {
        let mode_ok = world::mech::economy::Mode::try_from(trade.mode.trim()).is_ok();
        let good_ok = VALID_GOODS.contains(&trade.good.trim());
        let dst_ok = trade.dst != perception.actor
            && perception.other_agents.iter().any(|o| o == &trade.dst);
        if !mode_ok || !good_ok || trade.qty <= 0 || !dst_ok {
            tracing::debug!(
                actor = %perception.actor,
                mode = %trade.mode,
                dst = %trade.dst,
                good = %trade.good,
                qty = trade.qty,
                "planner dropped invalid trade proposal"
            );
            proposal.trade = None;
        }
    }
    Some(proposal)
}

/// 离线确定性规则规划器：依据目标、私有记忆、在场角色与地点给出合理行动。
///
/// 仅当目标文本**显式包含某个具体地点名**时才生成跨格移动提案，避免 `"寻求补给"` 等
/// 驱力目标因模糊匹配 `"寻"` 字而在 `places[0]`/`places[1]` 间无意义往返。
#[must_use]
pub fn deterministic_fallback(perception: &Perception, goals: &[String]) -> ActionProposal {
    if let Some(goal) = goals.first().filter(|g| !g.trim().is_empty()) {
        let target_location = perception.places.iter().find(|place| {
            perception.location.as_deref() != Some(place.as_str()) && goal.contains(place.as_str())
        });
        return ActionProposal {
            kind: "act".to_string(),
            action: goal.clone(),
            others: Vec::new(),
            target_location: target_location.cloned(),
            trade: None,
        };
    }
    if let Some(mem) = perception.memories.first()
        && let Some(other) = perception.other_agents.first()
    {
        return ActionProposal {
            kind: "speech".to_string(),
            action: format!("提及所见：{mem}"),
            others: vec![other.clone()],
            target_location: None,
            trade: None,
        };
    }
    ActionProposal {
        kind: "act".to_string(),
        action: "观察四周动静".to_string(),
        others: Vec::new(),
        target_location: None,
        trade: None,
    }
}

/// 将已校验的 [`ActionProposal`] 转换为 `world::asm::turn::Plan`。
#[must_use]
pub fn to_plan(actor: &str, proposal: &ActionProposal, cause_eid: Option<i64>) -> Plan {
    let kind = if proposal.kind == "speech" {
        Kind::Speech
    } else {
        Kind::Act
    };
    Plan::new(
        actor,
        kind,
        proposal.action.as_str(),
        proposal.others.clone(),
        cause_eid,
    )
}
