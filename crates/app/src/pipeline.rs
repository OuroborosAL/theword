//! 项目 1：世界推演管线（`worldsim`）唯一门面。
//!
//! 边界契约：本模块只负责**世界初始化、回合推进、角色心智/成长演化与素材包导出**；
//! 下游小说生成（已拆出并移交他方）及画面层仅通过只读 `material_pack` / `events.jsonl` 消费世界产出。
//!
//! 注意：`mind::sim::agent_state::States` 在本管线中仅作**只读瞬态快照**，
//! 唯一角色状态写源仍为 `world::asm::world::World` + `kernel::store::state`。

use std::collections::BTreeMap;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::time::Duration;

use kernel::schema::material_pack::Persona;
use kernel::schema::port::{Ask, Cancel, Sink};
use mind::sim::bdi::BdiSnapshot;
use serde_json::Value;

pub use crate::wiring::{
    Args, build_world, derive_world_baseline, export_material_pack, export_material_pack_with_day,
    live_clock_day,
};

/// 本项目标识。
pub const PROJECT_NAME: &str = "worldsim";

/// 建卡期世界观常态基线落盘档名。
pub const WORLD_BASELINE_FILE: &str = "world_baseline.json";

/// 角色瞬态心智评估快照落盘档名（供下游只读消费与观测）。
pub const AGENT_EVAL_FILE: &str = "agent_eval.json";

/// `world_baseline.json` 与 `agent_eval.json` 的契约版本号。
pub const ARTIFACT_SCHEMA_VERSION: u32 = 1;

/// `agent_eval.json` 版本化信封结构（读取时同时向后兼容旧版裸数组）。
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct AgentEvalFile {
    /// Schema 版本号。
    #[serde(default)]
    pub schema_version: u32,
    /// 各角色瞬态评估列表。
    pub agents: Vec<AgentEval>,
}

/// 驱力越阈生成新目标的缺省阈值（供给匮乏度 `1 - supply >= threshold`）。
const DRIVE_SPAWN_THRESHOLD: f32 = 0.6;

/// 同场情绪传染权重（与 `soak_mind` 一致）。
const EVAL_CONTAGION_WEIGHT: f64 = 0.25;

/// 瞬态评估拍上的创伤衰减（与 `soak_mind` 一致）。
const EVAL_TRAUMA_DECAY: f64 = 0.08;

/// 新涌现意图写入意图簿的缺省优先级。
const DEFAULT_INTENT_PRIORITY: f32 = 0.6;

/// 无涌现目标时的兜底行动文案。
const DEFAULT_FALLBACK_ACTION: &str = "推进回合";

/// 单个角色的只读心智推演评估结果（驱力越阈目标 + 可选行动排序 + 意图簿计数）。
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct AgentEval {
    /// 角色名。
    pub agent: String,
    /// 本拍越阈涌现的新目标文案。
    pub spawned_goals: Vec<String>,
    /// 排序后的候选行动（按分数降序）。
    pub ranked_actions: Vec<(String, f32)>,
    /// 当前意图簿中待办总数。
    pub intent_count: usize,
}

/// 焦虑枚举 → 评估标量（既有四档口径：Calm 0.1 / Uneasy 0.4 / Anxious 0.7 / Panic 0.95 / 缺省 0.2）。
fn anxiety_scalar(anxiety: Option<kernel::schema::material_pack::Anxiety>) -> f32 {
    match anxiety {
        Some(kernel::schema::material_pack::Anxiety::Calm) => 0.1,
        Some(kernel::schema::material_pack::Anxiety::Uneasy) => 0.4,
        Some(kernel::schema::material_pack::Anxiety::Anxious) => 0.7,
        Some(kernel::schema::material_pack::Anxiety::Panic) => 0.95,
        None => 0.2,
    }
}

/// 启发式投影（只读瞬态评估，不回写状态仓）：
/// `libido_supply → food`, `1 - superego_pressure → rest`,
/// `narcissistic_supply → social`, `safety → safety`；四维统一钳制到 `0..=1`。
fn needs_from_row(row: &kernel::schema::material_pack::Row) -> (f32, f32, f32, f32) {
    match row.needs.as_ref() {
        Some(n) => (
            (n.libido_supply as f32).clamp(0.0, 1.0),
            ((1.0 - n.superego_pressure) as f32).clamp(0.0, 1.0),
            (n.narcissistic_supply as f32).clamp(0.0, 1.0),
            (n.safety as f32).clamp(0.0, 1.0),
        ),
        None => (0.5, 0.5, 0.5, 0.5),
    }
}

/// 第一条非空社交文本：低语优先，否则反思。
fn first_social_note(row: &kernel::schema::material_pack::Row) -> Option<&str> {
    row.whispers
        .iter()
        .map(String::as_str)
        .find(|text| !text.trim().is_empty())
        .or_else(|| {
            row.reflections
                .iter()
                .map(String::as_str)
                .find(|text| !text.trim().is_empty())
        })
}

/// 视图状态条目若带该角色 BDI 快照则解析；缺席或损坏则 `None`。
fn bdi_snapshot_from_view(
    view: &mind::adapter::adapter_worldsim::View,
    agent: &str,
) -> Option<BdiSnapshot> {
    let key = format!("agent/{agent}/bdi");
    let entry = view.state_entries().get(&key)?;
    let parsed = if let Some(text) = entry.value.as_str() {
        serde_json::from_str::<Value>(text).ok()
    } else {
        Some(entry.value.clone())
    };
    parsed
        .as_ref()
        .and_then(mind::sim::bdi::BdiSnapshot::from_json)
}

/// 评估拍使用的计划：有 BDI 快照则取全文（含 `stall` / `text` / `tried`），否则空计划。
#[must_use]
pub fn eval_drive_plan(
    view: &mind::adapter::adapter_worldsim::View,
    agent: &str,
) -> mind::sim::drives::Plan {
    bdi_snapshot_from_view(view, agent).map_or_else(
        || mind::sim::drives::Plan {
            text: String::new(),
            prog: 0.0,
            stall: false,
            steps: Vec::new(),
            since_replan: 0,
            tried: Vec::new(),
        },
        |snap| snap.plan.to_plan(),
    )
}

/// 停滞双源：`reported` 取规划器 `in_loop` 自报。不一致只记账，不丢目标。
pub fn note_plan_stall_sources(agent: &str, plan: &mind::sim::drives::Plan, reported: bool) {
    let _said = mind::sim::drives::self_report_stall(plan, reported);
    if mind::sim::drives::stall_sources_disagree(plan, reported) {
        tracing::info!(
            agent,
            stall = plan.stall,
            text = %plan.text,
            reported,
            "stall sources disagree"
        );
    }
}

/// 该角色最近一条相关事件折成洞识判定；无事件则 `None`（调用方仍走 `apply_insight`）。
fn latest_verdict_for(
    view: &mind::adapter::adapter_worldsim::View,
    agent: &str,
) -> Option<mind::sim::drives::Verdict> {
    let event = view
        .events()
        .iter()
        .rev()
        .find(|event| event.who.iter().any(|who| who == agent))?;
    // 事件面不单列超我违约；`is_major` 在判定侧由败或超我违约派生。
    let defeat = event.death == Some(true) || event.kind == "death";
    Some(mind::sim::drives::Verdict {
        kind: if defeat {
            mind::sim::drives::Kind::Defeat
        } else {
            mind::sim::drives::Kind::Hold
        },
        superego_violation: !defeat && event.is_major == Some(true),
    })
}

/// 有判定时微调排序分 / 目标序；无判定（「无判定」）不改排序。
fn fold_insight_into_eval(
    verdict: Option<&mind::sim::drives::Verdict>,
    spawned_goals: &mut Vec<String>,
    ranked_actions: &mut Vec<(String, f32)>,
) {
    let Some(verdict) = verdict else {
        return;
    };
    match verdict.kind {
        mind::sim::drives::Kind::Defeat => {
            bump_ranked_score(ranked_actions, "defend", 0.15);
            if let Some(idx) = spawned_goals
                .iter()
                .position(|goal| goal.starts_with("寻求安全"))
            {
                let safety = spawned_goals.remove(idx);
                spawned_goals.insert(0, safety);
            }
        }
        mind::sim::drives::Kind::Hold => {
            bump_ranked_score(ranked_actions, "observe", 0.05);
        }
    }
    if verdict.superego_violation {
        bump_ranked_score(ranked_actions, "talk", 0.05);
    }
    *ranked_actions = mind::sim::planning::rank_goals(ranked_actions);
}

fn bump_ranked_score(ranked: &mut [(String, f32)], action: &str, delta: f32) {
    if let Some((_, score)) = ranked.iter_mut().find(|(kind, _)| kind == action) {
        *score = (*score + delta).clamp(0.0, 1.0);
    }
}

/// 从只读 `View::agents()` 构建瞬态 `agent_state::States` 快照，
/// 驱动 `drives` / `planning` / `intents` 算出各角色的候选行动与涌现目标（零双写）。
///
/// 本拍在瞬态快照上接入既有驱力助手：同场情绪传染、创伤衰减偏置、态度注记、洞识与停滞双源。
/// 不落盘第二份状态仓，也不新增 LLM 调用。
#[must_use]
pub fn project_agent_eval(
    view: &mind::adapter::adapter_worldsim::View,
    pending_book: &mut mind::sim::intents::Book,
) -> Vec<AgentEval> {
    let rows = view.agents();
    // 第一遍：各角色焦虑标量（传染前）。
    let own_anx: Vec<f32> = rows.iter().map(|row| anxiety_scalar(row.anxiety)).collect();
    // 第二遍：同场传染。同伴取其他存活、地点非空且与自身相同的角色。
    let mut post_anx = own_anx.clone();
    for (idx, row) in rows.iter().enumerate() {
        let location = row.location.trim();
        if location.is_empty() {
            continue;
        }
        let mut peers = Vec::new();
        for (peer_idx, peer) in rows.iter().enumerate() {
            if peer_idx == idx || !peer.alive {
                continue;
            }
            if peer.location.trim() != location {
                continue;
            }
            if let Some(&peer_anx) = own_anx.get(peer_idx) {
                peers.push(f64::from(peer_anx));
            }
        }
        let mixed = mind::sim::drives::emotion_contagion(
            f64::from(own_anx.get(idx).copied().unwrap_or(0.2)),
            &peers,
            EVAL_CONTAGION_WEIGHT,
        );
        if let Some(slot) = post_anx.get_mut(idx) {
            *slot = (mixed as f32).clamp(0.0, 1.0);
        }
    }

    let turn = i64::from(view.turn());
    let mut states = mind::sim::agent_state::States::default();
    let mut out = Vec::with_capacity(rows.len());
    for (idx, row) in rows.iter().enumerate() {
        let (food, rest, social, safety) = needs_from_row(row);
        let aggr = (row.aggression.unwrap_or(0.0) as f32).clamp(0.0, 1.0);
        let anx_val = post_anx
            .get(idx)
            .copied()
            .unwrap_or_else(|| anxiety_scalar(row.anxiety));
        // 高焦虑视为应激：瞬态拍上先衰减再取偏置，从安全供给扣除并抬高 Drive，
        // 使重创伤更容易越阈生成安全目标并改变排序分。不落盘 trauma 键。
        let decayed = mind::sim::drives::apply_trauma_decay(f64::from(anx_val), EVAL_TRAUMA_DECAY);
        let trauma_bias = mind::sim::drives::trauma_drive_bias(decayed) as f32;
        let safety = (safety - trauma_bias).clamp(0.0, 1.0);
        let drive_score = (aggr + trauma_bias).clamp(0.0, 1.0);
        let need_avg = ((food + rest + social + safety) * 0.25).clamp(0.0, 1.0);
        states.write(&row.name, mind::sim::agent_state::Key::Drive, drive_score);
        states.write(&row.name, mind::sim::agent_state::Key::Anxiety, anx_val);
        states.write(&row.name, mind::sim::agent_state::Key::Need, need_avg);
        states.write(
            &row.name,
            mind::sim::agent_state::Key::Emotion,
            anx_val * 0.5,
        );
        // 有可用社交文本时走 attitude_note；否则仍写 `1.0 - aggression`。
        if let Some(note) = first_social_note(row) {
            mind::sim::drives::attitude_note(&mut states, &row.name, note);
        } else {
            states.write(&row.name, mind::sim::agent_state::Key::Attitude, 1.0 - aggr);
        }

        let mut drive = mind::sim::drives::Drive {
            agent: row.name.clone(),
            needs: mind::sim::drives::Needs {
                food,
                rest,
                social,
                safety,
            },
            pad: mind::sim::drives::Pad {
                p: 0.5 - anx_val * 0.5,
                a: anx_val,
                d: 0.5 + aggr * 0.3,
            },
            plan: eval_drive_plan(view, &row.name),
        };
        // 停滞双源：eval 无模型自报，仍走两条助手；BDI 在场时用快照 stall/text。
        note_plan_stall_sources(&row.name, &drive.plan, false);
        let mut spawned_goals =
            mind::sim::drives::spawn_goals_if_threshold(&mut drive, DRIVE_SPAWN_THRESHOLD);
        spawned_goals.retain(|goal| {
            !drive
                .plan
                .tried
                .iter()
                .any(|item| item.trim() == goal.trim())
        });
        for goal in &spawned_goals {
            pending_book.add(mind::sim::intents::Item {
                text: goal.clone(),
                status: mind::sim::intents::Status::Open,
                priority: DEFAULT_INTENT_PRIORITY,
                agent: row.name.clone(),
            });
        }
        let opts = mind::sim::planning::action_options(&states, &row.name);
        let raw_goals: Vec<(String, f32)> = opts
            .iter()
            .map(|cand| (cand.kind.as_str().to_string(), cand.score))
            .collect();
        let mut ranked_actions = mind::sim::planning::rank_goals(&raw_goals);
        let verdict = latest_verdict_for(view, &row.name);
        let _insight = mind::sim::drives::apply_insight(&row.name, &drive, verdict.as_ref(), turn);
        fold_insight_into_eval(verdict.as_ref(), &mut spawned_goals, &mut ranked_actions);
        let active_intents =
            mind::sim::intents::decide(pending_book, mind::sim::intents::Strategy::Full, &row.name);
        out.push(AgentEval {
            agent: row.name.clone(),
            spawned_goals,
            ranked_actions,
            intent_count: active_intents.len(),
        });
    }
    out
}

/// 荣格四层角色成长演化（`mind::persona::personality_evolution::evolve`）：
/// 经 `construction::judge` 单骨架判定，**仅允许修改 `jung.*` 三键**，失败记账并返回原值。
pub async fn evolve_persona_jung(
    port: &impl Ask,
    sink: &mut dyn Sink,
    persona: &Persona,
    trigger: &str,
) -> mind::persona::Shift {
    mind::persona::personality_evolution::evolve(port, sink, persona, trigger).await
}

/// 角色是否仍存活：`agent/<name>/alive` 显式为 `false` 即死亡；缺键或其它形状视为存活
/// （与世界侧 `agent_alive` 同口径：建档必写 `alive=true`，旧档缺键没有死亡概念）。
///
/// 读 `<run_dir>/state.json` 落盘面，不打开第二份状态仓，避免与活跃 `World` 抢句柄。
#[must_use]
pub fn agent_alive(run_dir: &Path, name: &str) -> bool {
    let Ok(raw) = std::fs::read_to_string(run_dir.join("state.json")) else {
        return true;
    };
    let Ok(snapshot) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return true;
    };
    snapshot
        .get("entries")
        .and_then(|entries| entries.get(&format!("agent/{name}/alive")))
        .and_then(|entry| entry.get("value"))
        .and_then(serde_json::Value::as_bool)
        != Some(false)
}

/// 仅在角色仍存活时做荣格演化；死者直接跳过，不派发 LLM。
pub async fn evolve_persona_jung_if_alive(
    run_dir: &Path,
    actor: &str,
    port: &impl Ask,
    sink: &mut dyn Sink,
    persona: &Persona,
    trigger: &str,
) -> Option<mind::persona::Shift> {
    evolve_persona_jung_if_alive_until(run_dir, actor, port, sink, persona, trigger, &Cancel::new())
        .await
}

/// 与 [`evolve_persona_jung_if_alive`] 同口径，但 Ask 与取消令牌竞速。
pub async fn evolve_persona_jung_if_alive_until(
    run_dir: &Path,
    actor: &str,
    port: &impl Ask,
    sink: &mut dyn Sink,
    persona: &Persona,
    trigger: &str,
    cancel: &Cancel,
) -> Option<mind::persona::Shift> {
    if cancel.is_cancelled() || !agent_alive(run_dir, actor) {
        return None;
    }
    race_cancel(cancel, evolve_persona_jung(port, sink, persona, trigger)).await
}

/// 使用心理配置补齐画像既有八键（`mind::persona::psyche_conf::{from_psyche, augment}`）。
pub async fn augment_persona_from_psyche(
    port: &impl Ask,
    sink: &mut dyn Sink,
    persona: &Persona,
    psyche: &mind::primitives::models::Psyche,
) -> Persona {
    let projected = mind::persona::psyche_conf::from_psyche(psyche);
    let base = if persona.jung_archetype.is_empty() {
        &projected
    } else {
        persona
    };
    mind::persona::psyche_conf::augment(port, sink, base, psyche).await
}

/// 用身份位点核对提案互动对象是否指向对方画像。
/// 一名对象走 `identity_single`，多名走 `identity_batch`（按对方画像逐人判定）。
/// 判定失败或回包不合形时保留该对象，不把身份位点故障升级成回合失败。
pub async fn filter_others_by_identity(
    port: &dyn Ask,
    sink: &mut dyn Sink,
    others: &[(String, Persona)],
    action: &str,
) -> Vec<String> {
    struct DynAsk<'a>(&'a dyn Ask);
    impl Ask for DynAsk<'_> {
        fn ask<'a>(
            &'a self,
            req: &'a kernel::schema::port::Request,
        ) -> kernel::schema::port::Pending<'a> {
            self.0.ask(req)
        }
    }
    let ask = DynAsk(port);
    let mut kept = Vec::new();
    if others.len() == 1 {
        let (name, persona) = &others[0];
        let input = format!("行动：{action}\n指称：{name}");
        match mind::persona::persona::identity_single(&ask, sink, persona, &input).await {
            Ok(reply) => {
                let same = reply
                    .get("same")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(true);
                if same {
                    kept.push(name.clone());
                }
            }
            Err(_) => kept.push(name.clone()),
        }
        return kept;
    }
    for (name, persona) in others {
        let input = format!("行动：{action}\n指称：{name}");
        match mind::persona::persona::identity_batch(&ask, sink, persona, &input).await {
            Ok(reply) => {
                let same = reply
                    .as_array()
                    .and_then(|rows| rows.first())
                    .and_then(|row| row.get("same"))
                    .and_then(serde_json::Value::as_bool)
                    .or_else(|| reply.get("same").and_then(serde_json::Value::as_bool))
                    .unwrap_or(true);
                if same {
                    kept.push(name.clone());
                }
            }
            Err(_) => kept.push(name.clone()),
        }
    }
    kept
}

/// 读取只读模板库中指定人格轴的行为提示（`mind::persona::persona_templates`）。
#[must_use]
pub fn persona_axis_templates(persona: &Persona) -> Vec<mind::persona::Template> {
    mind::persona::persona_templates::for_persona(persona)
}

/// 把人格轴模板压成规划提示词短句（`axis: guidance`）。
#[must_use]
pub fn persona_template_lines(persona: &Persona) -> Vec<String> {
    persona_axis_templates(persona)
        .into_iter()
        .map(|template| format!("{}: {}", template.axis.key(), template.guidance))
        .collect()
}

/// 从落盘画像 JSON 生成规划提示词模板短句；缺席或无法反序列化时为空数组。
#[must_use]
pub fn planner_persona_templates_from_json(raw: Option<Value>) -> Vec<String> {
    let Some(raw) = raw else {
        return Vec::new();
    };
    let Ok(persona) = serde_json::from_value::<Persona>(raw) else {
        return Vec::new();
    };
    persona_template_lines(&persona)
}

/// 读取角色当前画像并生成规划提示词模板短句；画像缺席时为空数组。
#[must_use]
pub fn planner_persona_templates(world: &mut world::World, actor: &str) -> Vec<String> {
    planner_persona_templates_from_json(world.agent_persona(actor))
}

/// 从画像字段合成最小 [`mind::primitives::models::Psyche`]（未知可选面填空默认）。
#[must_use]
pub fn psyche_from_persona(persona: &Persona) -> mind::primitives::models::Psyche {
    mind::primitives::models::Psyche {
        freud: mind::primitives::models::Freud {
            id: persona.freud_id.clone(),
            ego: String::new(),
            superego: persona.freud_superego.clone().unwrap_or_default(),
            core_conflict: persona.freud_core_conflict.clone(),
            defenses: persona
                .freud_defenses
                .iter()
                .map(|mechanism| (mechanism.clone(), String::new()))
                .collect(),
        },
        jung: mind::primitives::models::Jung {
            archetype: persona.jung_archetype.clone(),
            persona: String::new(),
            shadow: persona.jung_shadow.clone().unwrap_or_default(),
            functions: BTreeMap::new(),
            individuation_stage: persona.jung_individuation_stage.clone(),
        },
        consistency_rules: persona.consistency_rules.clone(),
        ooc_risks: Vec::new(),
        evidence: Vec::new(),
        state: BTreeMap::new(),
        ooc_canon_suspend: Vec::new(),
    }
}

/// 优先解析已存心理 JSON；失败或空对象时回落到画像合成。
#[must_use]
pub fn psyche_for_persona_augment(
    stored: Option<&Value>,
    persona: &Persona,
) -> mind::primitives::models::Psyche {
    if let Some(value) = stored
        && let Some(psyche) = mind::persona::psyche_conf::psyche_from_value(value)
    {
        return psyche;
    }
    psyche_from_persona(persona)
}

fn json_entry_value(entry: &Value) -> Option<Value> {
    if let Some(text) = entry.as_str() {
        return serde_json::from_str(text)
            .ok()
            .or_else(|| Some(entry.clone()));
    }
    if entry.is_object() || entry.is_array() {
        if let Some(inner) = entry.get("value") {
            return json_entry_value(inner);
        }
        return Some(entry.clone());
    }
    None
}

/// 读取角色已存心理 JSON：`state.json` → `cards.yaml` → `material_pack.json`。
#[must_use]
pub fn stored_psyche_json(run_dir: &Path, actor: &str) -> Option<Value> {
    if let Ok(raw) = std::fs::read_to_string(run_dir.join("state.json"))
        && let Ok(snapshot) = serde_json::from_str::<Value>(&raw)
        && let Some(entry) = snapshot
            .get("entries")
            .and_then(|entries| entries.get(format!("agent/{actor}/psyche")))
        && let Some(value) = json_entry_value(entry)
        && !value.is_null()
    {
        return Some(value);
    }
    if let Ok(raw) = std::fs::read_to_string(run_dir.join(crate::wiring::CARDS_FILE))
        && let Ok(rows) = yaml_serde::from_str::<Vec<yaml_serde::Value>>(&raw)
    {
        for row in rows {
            let Some(name) = row.get("name").and_then(yaml_serde::Value::as_str) else {
                continue;
            };
            if name != actor {
                continue;
            }
            if let Some(psyche) = row.get("psyche")
                && let Ok(value) = serde_json::to_value(psyche)
                && !value.is_null()
            {
                return Some(value);
            }
        }
    }
    if let Ok(raw) = std::fs::read_to_string(run_dir.join("material_pack.json"))
        && let Ok(pack) = serde_json::from_str::<Value>(&raw)
        && let Some(agents) = pack.get("agents").and_then(Value::as_array)
    {
        for row in agents {
            if row.get("name").and_then(Value::as_str) != Some(actor) {
                continue;
            }
            if let Some(psyche) = row.get("psyche")
                && !psyche.is_null()
            {
                return Some(psyche.clone());
            }
        }
    }
    None
}

/// 仅在角色仍存活时做心理增信；死者或取消直接跳过，不派发 LLM。
pub async fn augment_persona_from_psyche_if_alive_until(
    run_dir: &Path,
    actor: &str,
    port: &impl Ask,
    sink: &mut dyn Sink,
    persona: &Persona,
    psyche: &mind::primitives::models::Psyche,
    cancel: &Cancel,
) -> Option<Persona> {
    if cancel.is_cancelled() || !agent_alive(run_dir, actor) {
        return None;
    }
    race_cancel(
        cancel,
        augment_persona_from_psyche(port, sink, persona, psyche),
    )
    .await
}

fn persona_json_eq(left: &Persona, right: &Persona) -> bool {
    match (serde_json::to_value(left), serde_json::to_value(right)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// 把 `&dyn Ask` 包成 `Ask`，供增信 / 演化共用。
struct DynAsk<'a>(&'a dyn Ask);

impl Ask for DynAsk<'_> {
    fn ask<'a>(
        &'a self,
        req: &'a kernel::schema::port::Request,
    ) -> kernel::schema::port::Pending<'a> {
        self.0.ask(req)
    }
}

/// 单角色一次性心理增信：解析/合成 Psyche，调用 [`augment_persona_from_psyche`]，有差异才落盘。
///
/// 取消或死者跳过。判定失败时增信内部降级并保持原画像。
pub async fn maybe_augment_persona_once(
    world: &mut world::World,
    run_dir: &Path,
    actor: &str,
    port: &dyn Ask,
    ledger: &mut kernel::schema::port::Ledger,
    cancel: &Cancel,
) {
    if cancel.is_cancelled() || !agent_alive(run_dir, actor) {
        return;
    }
    let Some(raw_persona) = world.agent_persona(actor) else {
        return;
    };
    let Ok(persona) = serde_json::from_value::<Persona>(raw_persona) else {
        tracing::warn!(
            actor,
            "persona json failed to deserialize for psyche augment"
        );
        return;
    };
    let stored = stored_psyche_json(run_dir, actor);
    let psyche = psyche_for_persona_augment(stored.as_ref(), &persona);
    let Some(updated) = augment_persona_from_psyche_if_alive_until(
        run_dir,
        actor,
        &DynAsk(port),
        ledger,
        &persona,
        &psyche,
        cancel,
    )
    .await
    else {
        return;
    };
    if persona_json_eq(&persona, &updated) {
        return;
    }
    if let Ok(value) = serde_json::to_value(&updated)
        && world.set_agent_persona(actor, &value).is_err()
    {
        tracing::warn!(actor, "failed to persist psyche-augmented persona");
    }
}

/// 原子持久化建卡期世界观常态基线至 `<run_dir>/world_baseline.json`。
///
/// # Errors
///
/// 序列化或原子写盘失败时返回简短错误说明。
pub fn save_world_baseline(
    run_dir: &Path,
    baseline: &mind::sim::worldmodel::Baseline,
    ledger: &mut kernel::schema::port::Ledger,
) -> Result<PathBuf, String> {
    let value = serde_json::json!({
        "schema_version": ARTIFACT_SCHEMA_VERSION,
        "hour": baseline.hour,
        "daylight": baseline.daylight,
        "temperature": baseline.temperature,
        "crowd": baseline.crowd,
    });
    let text = kernel::schema::value::canonical_json(&value)
        .map_err(|err| format!("baseline canonical json: {err}"))?;
    let path = run_dir.join(WORLD_BASELINE_FILE);
    kernel::store::fsio::write_text(&path, &text, true, ledger)
        .map_err(|err| format!("write baseline: {err}"))?;
    Ok(path)
}

/// 原子持久化角色心智评估快照至 `<run_dir>/agent_eval.json`（含 `schema_version`）。
///
/// # Errors
///
/// 序列化或原子写盘失败时返回简短错误说明。
pub fn save_agent_eval(
    run_dir: &Path,
    evals: &[AgentEval],
    ledger: &mut kernel::schema::port::Ledger,
) -> Result<PathBuf, String> {
    let envelope = AgentEvalFile {
        schema_version: ARTIFACT_SCHEMA_VERSION,
        agents: evals.to_vec(),
    };
    let value = serde_json::to_value(envelope).map_err(|err| format!("agent_eval value: {err}"))?;
    let text = kernel::schema::value::canonical_json(&value)
        .map_err(|err| format!("agent_eval canonical json: {err}"))?;
    let path = run_dir.join(AGENT_EVAL_FILE);
    kernel::store::fsio::write_text(&path, &text, true, ledger)
        .map_err(|err| format!("write agent_eval: {err}"))?;
    Ok(path)
}

/// 读取既有 `<run_dir>/agent_eval.json`（兼容版本化信封与旧版裸数组；损坏时打印 `tracing::warn!`）。
#[must_use]
pub fn load_agent_eval(run_dir: &Path) -> Vec<AgentEval> {
    let path = run_dir.join(AGENT_EVAL_FILE);
    if !path.is_file() {
        return Vec::new();
    }
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(err) => {
            tracing::warn!(path = %path.display(), error = %err, "failed to read agent_eval.json");
            return Vec::new();
        }
    };
    if let Ok(envelope) = serde_json::from_str::<AgentEvalFile>(&text) {
        return envelope.agents;
    }
    match serde_json::from_str::<Vec<AgentEval>>(&text) {
        Ok(legacy) => legacy,
        Err(err) => {
            tracing::warn!(path = %path.display(), error = %err, "failed to parse agent_eval.json");
            Vec::new()
        }
    }
}

/// 一次性读取 `cards.yaml` 中的角色名列表（供多回合轮转复用，避免每回合重复读盘）。
#[must_use]
pub fn load_actor_names(run_dir: &Path) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(run_dir.join(crate::wiring::CARDS_FILE)) else {
        return Vec::new();
    };
    let Ok(rows) = yaml_serde::from_str::<Vec<yaml_serde::Value>>(&text) else {
        return Vec::new();
    };
    rows.iter()
        .filter_map(|row| row.get("name").and_then(yaml_serde::Value::as_str))
        .map(str::to_string)
        .collect()
}

/// 基于已缓存的角色名表生成回合计划（避免每回合重复读取与解析 `cards.yaml`）。
#[must_use]
pub fn plan_for_turn_with_actors(
    actors: &[String],
    turn_index: usize,
    evals: &[AgentEval],
) -> Option<world::asm::turn::Plan> {
    if actors.is_empty() {
        return None;
    }
    let actor = actors.get(turn_index % actors.len())?;
    let goal = evals
        .iter()
        .find(|e| e.agent == *actor)
        .and_then(|e| e.spawned_goals.first())
        .map_or(DEFAULT_FALLBACK_ACTION, String::as_str);
    Some(world::asm::turn::Plan::new(
        actor.clone(),
        world::asm::turn::Kind::Act,
        goal,
        Vec::new(),
        None,
    ))
}

/// 按回合轮转 `cards.yaml` 中的全部角色并生成回合计划；
/// 若存在该角色的涌现目标（来自 `project_agent_eval`），优先采用首个目标作为行动文本。
#[must_use]
pub fn plan_for_turn(
    run_dir: &Path,
    turn_index: usize,
    evals: &[AgentEval],
) -> Option<world::asm::turn::Plan> {
    let actors = load_actor_names(run_dir);
    plan_for_turn_with_actors(&actors, turn_index, evals)
}

/// 读取 `af_world.{yaml,json}` 中的时代标签 `world_class.era`（不存在或形状不符时返回空串）。
#[must_use]
pub fn read_world_era(run_dir: &Path) -> String {
    for name in [crate::wiring::AF_WORLD_FILE, "af_world.json"] {
        let Ok(raw) = std::fs::read_to_string(run_dir.join(name)) else {
            continue;
        };
        let era = if name.ends_with(".json") {
            let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
                continue;
            };
            val.get("world_class")
                .and_then(|wc| wc.get("era"))
                .and_then(serde_json::Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        } else {
            let Ok(val) = yaml_serde::from_str::<yaml_serde::Value>(&raw) else {
                continue;
            };
            val.get("world_class")
                .and_then(|wc| wc.get("era"))
                .and_then(yaml_serde::Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        };
        if let Some(era) = era {
            return era;
        }
    }
    String::new()
}

/// 本回合 BDI 进展 / 受阻判定。
///
/// `Voted::Ok` 只表示判定在场。Defeat / `major_event` 不算进展；判定通过且非重大失败时，
/// 未移动的交谈或观察也算推进。
#[must_use]
pub fn bdi_round_outcome(judge_ok: bool, major_event: bool) -> (bool, bool) {
    let blocked = !judge_ok || major_event;
    let progressed = judge_ok && !major_event;
    (progressed, blocked)
}

/// 规划器与 [`BdiSnapshot::step`] 共用的活跃目标串。
///
/// 已有计划文本优先；否则取首个尚未进入 `tried` 的涌现目标。
#[must_use]
pub fn active_bdi_goal(plan_text: &str, spawned_goals: &[String], tried: &[String]) -> String {
    let plan = plan_text.trim();
    if !plan.is_empty() {
        return plan.to_string();
    }
    spawned_goals
        .iter()
        .map(|goal| goal.trim())
        .find(|goal| !goal.is_empty() && !tried.iter().any(|item| item.trim() == *goal))
        .unwrap_or("")
        .to_string()
}

/// 规划器目标列表：活跃目标在首位；停滞提示附在其后，避免 fallback 把控制串写成行动。
#[must_use]
pub fn planner_goals_for_bdi(
    active_goal: &str,
    spawned_goals: &[String],
    stall: bool,
) -> Vec<String> {
    let mut out = Vec::new();
    let active = active_goal.trim();
    if !active.is_empty() {
        out.push(active.to_string());
    }
    for goal in spawned_goals {
        if out.iter().all(|item| item != goal) {
            out.push(goal.clone());
        }
    }
    if stall && !active.is_empty() {
        out.push(format!("[停滞-需调整] {active}"));
    }
    out
}

/// 从落盘 JSON 恢复 BDI。损坏且无上一份完好快照时返回 `None`（失败即停）。
#[must_use]
pub fn restore_agent_bdi(
    persisted: Option<&Value>,
    last_good: Option<&BdiSnapshot>,
    goal: &str,
) -> Option<BdiSnapshot> {
    BdiSnapshot::restore(persisted, last_good, goal)
}

/// 目标完成信号：本回合已推进，且活跃计划已不在当前涌现目标中（对应需求已回落）。
#[must_use]
pub fn bdi_goal_completed(plan_text: &str, spawned_goals: &[String], progressed: bool) -> bool {
    let plan = plan_text.trim();
    progressed
        && !plan.is_empty()
        && !spawned_goals.is_empty()
        && !spawned_goals.iter().any(|goal| goal.trim() == plan)
}

/// 将提案互动对象收束到当前同格存活角色，使规划社交集与移动后的见证格一致。
pub fn retain_colocated_others(others: &mut Vec<String>, co_located: &[String]) {
    others.retain(|name| co_located.iter().any(|peer| peer == name));
}

/// 纯本地刷新角色心智评估快照（零 LLM 调用，供多回合 `chain` / `resume` 回合间更新 `prior_evals`）。
///
/// # Errors
///
/// 导出失败、素材包缺失、`load_world` 失败或落盘失败时返回简短错误说明。
/// 调用方不得在失败后继续沿用旧的 `spawned_goals`。
pub fn refresh_agent_eval(
    run_dir: &Path,
    strict: bool,
    ledger: &mut kernel::schema::port::Ledger,
) -> Result<(Option<PathBuf>, Vec<AgentEval>), String> {
    let day = live_clock_day(run_dir);
    let Some(path) = export_material_pack_with_day(run_dir, day, ledger)? else {
        return Err("refresh_agent_eval: material_pack missing after export".to_string());
    };
    let view =
        mind::adapter::adapter_worldsim::load_world(mind::adapter::adapter_worldsim::Input {
            pack: Some(path.as_path()),
            events_path: None,
            per_turn: None,
            strict,
        })
        .map_err(|err| format!("load exported material_pack: {err}"))?;
    let mut intent_book = mind::sim::intents::Book::default();
    let evals = project_agent_eval(&view, &mut intent_book);
    save_agent_eval(run_dir, &evals, ledger)?;
    Ok((Some(path), evals))
}

/// `chain` 与 `resume` 共用的收尾导出：
/// `material_pack.json` → `world_baseline.json` → `agent_eval.json`（确保两入口产物始终一致）。
///
/// # Errors
///
/// 导出或落盘失败时返回简短错误说明。
pub async fn finalize_worldsim_artifacts(
    run_dir: &Path,
    asker: &dyn Ask,
    strict: bool,
    ledger: &mut kernel::schema::port::Ledger,
) -> Result<(Option<PathBuf>, Vec<AgentEval>), String> {
    finalize_worldsim_artifacts_with_day(run_dir, live_clock_day(run_dir), asker, strict, ledger)
        .await
}

/// 收尾导出，并在基线 Ask 上观察取消。
///
/// # Errors
///
/// 取消、导出或落盘失败时返回简短错误说明。
pub async fn finalize_worldsim_artifacts_until(
    run_dir: &Path,
    day: Option<u32>,
    asker: &dyn Ask,
    strict: bool,
    ledger: &mut kernel::schema::port::Ledger,
    cancel: &Cancel,
) -> Result<(Option<PathBuf>, Vec<AgentEval>), String> {
    if cancel.is_cancelled() {
        return Err("cancelled".to_string());
    }
    finalize_worldsim_artifacts_with_day_until(run_dir, day, asker, strict, ledger, cancel).await
}

/// `chain` 与 `resume` 共用的收尾导出（显式携带权威世界日序 `day`）。
///
/// # Errors
///
/// 导出或落盘失败时返回简短错误说明。
pub async fn finalize_worldsim_artifacts_with_day(
    run_dir: &Path,
    day: Option<u32>,
    asker: &dyn Ask,
    strict: bool,
    ledger: &mut kernel::schema::port::Ledger,
) -> Result<(Option<PathBuf>, Vec<AgentEval>), String> {
    let Some(path) = crate::wiring::export_material_pack_with_day(run_dir, day, ledger)? else {
        return Ok((None, Vec::new()));
    };
    let view =
        mind::adapter::adapter_worldsim::load_world(mind::adapter::adapter_worldsim::Input {
            pack: Some(path.as_path()),
            events_path: None,
            per_turn: None,
            strict,
        })
        .map_err(|err| format!("load exported material_pack: {err}"))?;
    let era = read_world_era(run_dir);
    let baseline = derive_world_baseline(asker, &era, ledger).await;
    save_world_baseline(run_dir, &baseline, ledger)?;
    let mut intent_book = mind::sim::intents::Book::default();
    let evals = project_agent_eval(&view, &mut intent_book);
    save_agent_eval(run_dir, &evals, ledger)?;
    Ok((Some(path), evals))
}

async fn finalize_worldsim_artifacts_with_day_until(
    run_dir: &Path,
    day: Option<u32>,
    asker: &dyn Ask,
    strict: bool,
    ledger: &mut kernel::schema::port::Ledger,
    cancel: &Cancel,
) -> Result<(Option<PathBuf>, Vec<AgentEval>), String> {
    let Some(path) = crate::wiring::export_material_pack_with_day(run_dir, day, ledger)? else {
        return Ok((None, Vec::new()));
    };
    let view =
        mind::adapter::adapter_worldsim::load_world(mind::adapter::adapter_worldsim::Input {
            pack: Some(path.as_path()),
            events_path: None,
            per_turn: None,
            strict,
        })
        .map_err(|err| format!("load exported material_pack: {err}"))?;
    let era = read_world_era(run_dir);
    let Some(baseline) = race_cancel(cancel, derive_world_baseline(asker, &era, ledger)).await
    else {
        return Err("cancelled".to_string());
    };
    save_world_baseline(run_dir, &baseline, ledger)?;
    let mut intent_book = mind::sim::intents::Book::default();
    let evals = project_agent_eval(&view, &mut intent_book);
    save_agent_eval(run_dir, &evals, ledger)?;
    Ok((Some(path), evals))
}

async fn wait_cancel_flag(cancel: &Cancel) {
    if cancel.is_cancelled() {
        return;
    }
    let mut ticker = tokio::time::interval(Duration::from_millis(50));
    loop {
        ticker.tick().await;
        if cancel.is_cancelled() {
            return;
        }
    }
}

async fn race_cancel<T>(cancel: &Cancel, fut: impl Future<Output = T>) -> Option<T> {
    tokio::select! {
        biased;
        () = wait_cancel_flag(cancel) => None,
        out = fut => Some(out),
    }
}
