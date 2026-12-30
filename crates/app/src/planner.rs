//! 阶段 C：自主行动规划器（LLM 结构化 `ActionProposal` + 确定性规则 fallback）。
//!
//! - 离线/解析失败/复读熔断时，诚实回退至 [`deterministic_fallback`] 并标记
//!   [`ProposalSource::Fallback`]（不伪装 LLM 输出）。
//! - 实时 LLM 窗口到来后，无需改动调用方即可输出结构化移动/交易/言说/行动提案。

use kernel::schema::consts::Model;
use kernel::schema::port::{Ask, Request};
use serde::{Deserialize, Serialize};
use world::asm::turn::{Kind, Plan};
use world::asm::world::{ActorBrief, Perception};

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
#[serde(deny_unknown_fields)]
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
#[serde(deny_unknown_fields)]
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
    /// 模型自报本回合是否在重复同一计划（停滞双源的自报通道）。
    #[serde(default)]
    pub in_loop: bool,
    /// 动作类别：走动、交谈、交易、劳作、观察。空串表示由规划结果事后归类。
    #[serde(default)]
    pub verb: String,
}

/// 规划器提示词版本号（KV 缓存前缀稳定标识）。
pub const PROMPT_VERSION: &str = "worldsim-planner-v2";

/// 规划器 `user` 提示词字符预算上限（超限按确定性顺序裁剪尾部项，避免爆窗）。
pub const PLANNER_PROMPT_CHAR_BUDGET: usize = 6_000;

/// 规划器默认采样温度。
pub const PLANNER_TEMPERATURE: f64 = 0.4;

/// 静态系统提示词前缀（固定不变，最大化服务端 KV 缓存前缀命中）。
const PLANNER_SYSTEM_PREFIX: &str = "prompt_version=worldsim-planner-v2\n\
你是世界推演的角色行动规划器。仅输出合法 JSON ActionProposal，禁止额外说明与围栏。\n\
输出要求：kind 取 \"act\" 或 \"speech\"；action 简明可执行；others 仅选在场存活角色；\
如需跨格移动才填 target_location（须位于 places）；如需交易才填 trade（mode 仅 transfer/trade/gift/steal，dst 须同格存活，steal 可指向邻格）；\
若本回合只是重复同一计划，把 in_loop 设为 true。";

/// 日志预览最大字符数（避免长文本刷屏）。
const LOG_PREVIEW_CHARS: usize = 160;

/// 经济系统合法货品闭集（与 `world::mech::economy` 同口径）。
const VALID_GOODS: [&str; 3] = ["钱", "粮食", "物料"];

const PROPOSAL_SCHEMA: &str = r#"{"type":"object","additionalProperties":false,"required":["kind","action"],"properties":{"kind":{"type":"string","enum":["act","speech"]},"action":{"type":"string"},"others":{"type":"array","items":{"type":"string"}},"target_location":{"type":["string","null"]},"trade":{"type":["object","null"],"additionalProperties":false,"required":["mode","dst","good","qty"],"properties":{"mode":{"type":"string","enum":["transfer","trade","gift","steal"]},"dst":{"type":"string"},"good":{"type":"string"},"qty":{"type":"integer"}}},"in_loop":{"type":"boolean"}}}"#;

/// 规划器可授权的角色交易模式（转移口子集；Produce/Destroy 铸币销毁一律拒绝）。
const PLANNER_TRADE_MODES: [&str; 4] = ["transfer", "trade", "gift", "steal"];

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
        "co_located_agents": perception.co_located_agents,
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
        kind: Model::PlannerPropose,
        system: PLANNER_SYSTEM_PREFIX.to_string(),
        user,
        schema_json: Some(PROPOSAL_SCHEMA.to_string()),
        temperature: PLANNER_TEMPERATURE,
        timeout: None,
    };
    dispatch_proposal_request(req, perception, goals, port).await
}

/// 按 **KV 缓存友好顺序**构造包含完整 `ActorBrief` 的结构化 `user` 文本，并在超出字符预算时
/// 依次裁剪 `memories` 尾项、`whispers` 尾项与 `world_rules` 尾项；尾项清空后仍超预算时再裁
/// `persona_templates`、再裁 `beliefs`、再裁 `items`（保留核心身份/位置/目标/在场/驱力/余额与派系立场）。
///
/// 无人格模板时写入空数组，保持提示词 JSON 形状稳定。
#[must_use]
pub fn build_brief_prompt_json(
    perception: &Perception,
    brief: &ActorBrief,
    goals: &[String],
    char_budget: usize,
) -> String {
    build_brief_prompt_json_with_templates(perception, brief, goals, &[], char_budget)
}

/// 与 [`build_brief_prompt_json`] 同口径，并把人格轴模板短句写入 `persona_templates`。
#[must_use]
pub fn build_brief_prompt_json_with_templates(
    perception: &Perception,
    brief: &ActorBrief,
    goals: &[String],
    persona_templates: &[String],
    char_budget: usize,
) -> String {
    let mut world_rules = perception.world_rules.clone();
    let mut memories = perception.memories.clone();
    let mut whispers = brief.whispers.clone();
    let mut templates = persona_templates.to_vec();
    let mut beliefs = brief.beliefs.clone();
    let mut items = brief.items.clone();

    let render = |rules: &[String],
                  mems: &[String],
                  whis: &[String],
                  template_rows: &[String],
                  belief_rows: &[serde_json::Value],
                  item_rows: &[serde_json::Value]|
     -> String {
        let mut out = String::with_capacity(512);
        // 1) 静态前缀段：版本与合法地点/世界规则
        out.push_str("{\"prompt_version\":");
        push_json_str(&mut out, PROMPT_VERSION);
        out.push_str(",\"places\":");
        push_json_val(&mut out, &perception.places);
        out.push_str(",\"world_rules\":");
        push_json_val(&mut out, rules);
        // 2) 半静态身份段：角色、阵营、当前位置
        out.push_str(",\"actor\":");
        push_json_str(&mut out, &brief.actor);
        out.push_str(",\"faction\":");
        push_json_val(&mut out, &brief.faction);
        out.push_str(",\"location\":");
        push_json_val(&mut out, &brief.location);
        // 3) 动态尾部段：同格角色、驱力、余额、债务、信任、物品/信念/派系立场、耳闻、记忆、环境、时钟、目标、人格模板
        out.push_str(",\"co_located_agents\":");
        push_json_val(&mut out, &brief.co_located_agents);
        out.push_str(",\"other_agents\":");
        push_json_val(&mut out, &brief.other_agents);
        out.push_str(",\"needs\":");
        push_json_val(&mut out, &brief.needs);
        out.push_str(",\"balances\":");
        push_json_val(&mut out, &brief.balances);
        out.push_str(",\"debts\":");
        push_json_val(&mut out, &brief.debts);
        out.push_str(",\"trust_map\":");
        push_json_val(&mut out, &brief.trust_map);
        out.push_str(",\"reputation\":");
        push_json_val(&mut out, &brief.reputation);
        out.push_str(",\"items\":");
        push_json_val(&mut out, item_rows);
        out.push_str(",\"beliefs\":");
        push_json_val(&mut out, belief_rows);
        out.push_str(",\"faction_stances\":");
        push_json_val(&mut out, &brief.faction_stances);
        out.push_str(",\"whispers\":");
        push_json_val(&mut out, whis);
        out.push_str(",\"memories\":");
        push_json_val(&mut out, mems);
        out.push_str(",\"ambient_light\":");
        push_json_val(&mut out, &brief.ambient_light);
        out.push_str(",\"weather_level\":");
        push_json_val(&mut out, &brief.weather_level);
        out.push_str(",\"weather_text\":");
        push_json_str(&mut out, &brief.weather_text);
        out.push_str(",\"exposure_dose\":");
        push_json_val(&mut out, &brief.exposure_dose);
        out.push_str(",\"day\":");
        push_json_val(&mut out, &brief.day);
        out.push_str(",\"hour\":");
        push_json_val(&mut out, &brief.hour);
        out.push_str(",\"turn\":");
        push_json_val(&mut out, &brief.turn);
        out.push_str(",\"goals\":");
        push_json_val(&mut out, goals);
        out.push_str(",\"persona_templates\":");
        push_json_val(&mut out, template_rows);
        out.push('}');
        out
    };

    let mut rendered = render(
        &world_rules,
        &memories,
        &whispers,
        &templates,
        &beliefs,
        &items,
    );
    while rendered.chars().count() > char_budget {
        if memories.pop().is_some() || whispers.pop().is_some() || world_rules.pop().is_some() {
            rendered = render(
                &world_rules,
                &memories,
                &whispers,
                &templates,
                &beliefs,
                &items,
            );
            continue;
        }
        if templates.pop().is_some() {
            rendered = render(
                &world_rules,
                &memories,
                &whispers,
                &templates,
                &beliefs,
                &items,
            );
            continue;
        }
        if beliefs.pop().is_some() || items.pop().is_some() {
            rendered = render(
                &world_rules,
                &memories,
                &whispers,
                &templates,
                &beliefs,
                &items,
            );
            continue;
        }
        break;
    }
    rendered
}

/// 生成本回合行动提案（完整 `ActorBrief` + KV 友好前缀排序 + 动态预算裁剪）。
///
/// 无人格模板时写入空 `persona_templates` 数组，既有调用点无需改签名。
pub async fn propose_action_with_brief(
    perception: &Perception,
    brief: &ActorBrief,
    goals: &[String],
    port: &dyn Ask,
    model: &str,
) -> (ActionProposal, ProposalSource) {
    propose_action_with_brief_templates(perception, brief, goals, &[], port, model).await
}

/// 与 [`propose_action_with_brief`] 同口径，并把人格轴模板短句写入规划提示词。
pub async fn propose_action_with_brief_templates(
    perception: &Perception,
    brief: &ActorBrief,
    goals: &[String],
    persona_templates: &[String],
    port: &dyn Ask,
    model: &str,
) -> (ActionProposal, ProposalSource) {
    let user = build_brief_prompt_json_with_templates(
        perception,
        brief,
        goals,
        persona_templates,
        PLANNER_PROMPT_CHAR_BUDGET,
    );
    let req = Request {
        model: model.to_string(),
        kind: Model::PlannerPropose,
        system: PLANNER_SYSTEM_PREFIX.to_string(),
        user,
        schema_json: Some(PROPOSAL_SCHEMA.to_string()),
        temperature: PLANNER_TEMPERATURE,
        timeout: None,
    };
    dispatch_proposal_request(req, perception, goals, port).await
}

/// 公共出站与校验回退路径（`propose_action` / `propose_action_with_brief` 共用）。
async fn dispatch_proposal_request(
    req: Request,
    perception: &Perception,
    goals: &[String],
    port: &dyn Ask,
) -> (ActionProposal, ProposalSource) {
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

/// 向确定性 JSON 字符串缓冲追加转义字符串值。
fn push_json_str(out: &mut String, s: &str) {
    if let Ok(encoded) = serde_json::to_string(s) {
        out.push_str(&encoded);
    } else {
        out.push_str("\"\"");
    }
}

/// 向确定性 JSON 字符串缓冲追加任意可序列化字段。
fn push_json_val<T: Serialize + ?Sized>(out: &mut String, value: &T) {
    if let Ok(encoded) = serde_json::to_string(value) {
        out.push_str(&encoded);
    } else {
        out.push_str("null");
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
    if proposal.verb.trim().is_empty() {
        proposal.verb = if proposal.target_location.is_some() {
            "走动".to_string()
        } else if proposal.trade.is_some() {
            "交易".to_string()
        } else if proposal.kind == "speech" {
            "交谈".to_string()
        } else {
            "观察".to_string()
        };
    }
    // 过滤非法/自身互动对象并保序去重；互动对象必须同格。
    let mut seen = std::collections::HashSet::new();
    let mut others = Vec::new();
    for name in proposal.others {
        let name = name.trim().to_string();
        if name.is_empty()
            || name == perception.actor
            || !perception
                .co_located_agents
                .iter()
                .any(|other| other == &name)
            || !seen.insert(name.clone())
        {
            continue;
        }
        others.push(name);
    }
    proposal.others = others;
    if let Some(dest) = proposal.target_location.as_mut() {
        *dest = dest.trim().to_string();
    }
    if let Some(dest) = proposal.target_location.as_ref()
        && (dest.is_empty()
            || Some(dest.as_str()) == perception.location.as_deref()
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
    if let Some(trade) = proposal.trade.as_mut() {
        trade.mode = trade.mode.trim().to_string();
        trade.dst = trade.dst.trim().to_string();
        trade.good = trade.good.trim().to_string();
        let mode_ok = PLANNER_TRADE_MODES.contains(&trade.mode.as_str())
            && world::mech::economy::Mode::try_from(trade.mode.as_str()).is_ok();
        let good_ok = VALID_GOODS.contains(&trade.good.as_str())
            || perception.items.iter().any(|item| {
                item.get("id").and_then(serde_json::Value::as_str) == Some(trade.good.as_str())
                    || item.get("name").and_then(serde_json::Value::as_str)
                        == Some(trade.good.as_str())
            });
        let steal = trade.mode == "steal";
        let dst_ok = trade.dst != perception.actor
            && if steal {
                perception.other_agents.iter().any(|o| o == &trade.dst)
            } else {
                perception.co_located_agents.iter().any(|o| o == &trade.dst)
            };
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
            in_loop: false,
            verb: if target_location.is_some() { "走动".to_string() } else { "劳作".to_string() },
        };
    }
    if let Some(mem) = perception.memories.first()
        && let Some(other) = perception.co_located_agents.first()
    {
        return ActionProposal {
            kind: "speech".to_string(),
            action: format!("提及所见：{mem}"),
            others: vec![other.clone()],
            target_location: None,
            trade: None,
            in_loop: false,
            verb: "交谈".to_string(),
        };
    }
    ActionProposal {
        kind: "act".to_string(),
        action: "观察四周动静".to_string(),
        others: Vec::new(),
        target_location: None,
        trade: None,
        in_loop: false,
        verb: "观察".to_string(),
    }
}

/// 从世界私有记忆记录中经 `mind::sim::memory` 相关性排序并压实溢出旧记忆。
///
/// - 调 `world.recall_agent_memory_records(actor, 64)` 拉取候选；
/// - 转为 `MemoryCandidate`（`"seen" -> Seen`, `"heard" -> Heard`, 其他 -> `Whisper`）；
/// - 调 `rank_memories` 取得 `limit` 条最相关记忆；
/// - 若总候选数 `> limit`，对溢出旧记忆调 `compact_summary(..., 2)` 附在末尾。
#[must_use]
pub fn rank_planner_memories(
    world: &mut world::World,
    actor: &str,
    brief: &ActorBrief,
    goals: &[String],
    limit: usize,
) -> Vec<String> {
    use mind::sim::memory::{
        MemoryCandidate, MemoryQuery, MemorySource, compact_summary, rank_memories,
    };

    if limit == 0 {
        return Vec::new();
    }
    let records = world.recall_agent_memory_records(actor, 64);
    if records.is_empty() {
        return Vec::new();
    }
    let candidates: Vec<MemoryCandidate> = records
        .into_iter()
        .map(|rec| {
            let source = match rec.source.as_str() {
                "seen" => MemorySource::Seen,
                "heard" => MemorySource::Heard,
                _ => MemorySource::Whisper,
            };
            MemoryCandidate {
                eid: rec.eid,
                text: rec.text,
                turn: rec.turn,
                is_major: rec.is_major,
                source,
                actors: rec.actors,
                location: rec.location,
            }
        })
        .collect();
    let keywords: Vec<String> = goals
        .iter()
        .flat_map(|g| {
            g.split(|c: char| {
                c.is_whitespace() || matches!(c, ':' | '：' | ',' | '，' | '。' | '；' | ';')
            })
        })
        .map(str::trim)
        .filter(|tok| !tok.is_empty())
        .map(str::to_string)
        .collect();
    let query = MemoryQuery {
        current_turn: brief.turn,
        location: brief.location.as_deref(),
        actors: &brief.co_located_agents,
        keywords: &keywords,
        limit,
    };
    let top = rank_memories(&candidates, &query);
    let top_eids: std::collections::BTreeSet<i64> = top.iter().map(|c| c.eid).collect();
    let mut out: Vec<String> = top
        .into_iter()
        .map(|item| {
            if item.source == MemorySource::Heard {
                format!("[耳闻] {}", item.text)
            } else {
                item.text.clone()
            }
        })
        .collect();
    if candidates.len() > limit {
        let overflow: Vec<MemoryCandidate> = candidates
            .into_iter()
            .filter(|c| !top_eids.contains(&c.eid))
            .collect();
        for summary in compact_summary(&overflow, 2) {
            out.push(format!("[摘要] {summary}"));
        }
    }
    out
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
