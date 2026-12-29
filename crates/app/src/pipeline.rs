//! 项目 1：世界推演管线（`worldsim`）唯一门面。
//!
//! 边界契约：本模块只负责**世界初始化、回合推进、角色心智/成长演化与素材包导出**；
//! 下游小说生成（已拆出并移交他方）及画面层仅通过只读 `material_pack` / `events.jsonl` 消费世界产出。
//!
//! 注意：`mind::sim::agent_state::States` 在本管线中仅作**只读瞬态快照**，
//! 唯一角色状态写源仍为 `world::asm::world::World` + `kernel::store::state`。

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

/// 从只读 `View::agents()` 构建瞬态 `agent_state::States` 快照，
/// 驱动 `drives` / `planning` / `intents` 算出各角色的候选行动与涌现目标（零双写）。
#[must_use]
pub fn project_agent_eval(
    view: &mind::adapter::adapter_worldsim::View,
    pending_book: &mut mind::sim::intents::Book,
) -> Vec<AgentEval> {
    let mut states = mind::sim::agent_state::States::default();
    let mut out = Vec::with_capacity(view.agents().len());
    for row in view.agents() {
        // 启发式投影（只读瞬态评估，不回写状态仓）：
        // `libido_supply → food`, `1 - superego_pressure → rest`,
        // `narcissistic_supply → social`, `safety → safety`；四维统一钳制到 `0..=1`。
        let (food, rest, social, safety) = match row.needs.as_ref() {
            Some(n) => (
                (n.libido_supply as f32).clamp(0.0, 1.0),
                ((1.0 - n.superego_pressure) as f32).clamp(0.0, 1.0),
                (n.narcissistic_supply as f32).clamp(0.0, 1.0),
                (n.safety as f32).clamp(0.0, 1.0),
            ),
            None => (0.5, 0.5, 0.5, 0.5),
        };
        let aggr = (row.aggression.unwrap_or(0.0) as f32).clamp(0.0, 1.0);
        let anx_val = match row.anxiety {
            Some(kernel::schema::material_pack::Anxiety::Calm) => 0.1,
            Some(kernel::schema::material_pack::Anxiety::Uneasy) => 0.4,
            Some(kernel::schema::material_pack::Anxiety::Anxious) => 0.7,
            Some(kernel::schema::material_pack::Anxiety::Panic) => 0.95,
            None => 0.2,
        };
        let need_avg = ((food + rest + social + safety) * 0.25).clamp(0.0, 1.0);
        states.write(&row.name, mind::sim::agent_state::Key::Drive, aggr);
        states.write(&row.name, mind::sim::agent_state::Key::Anxiety, anx_val);
        states.write(&row.name, mind::sim::agent_state::Key::Need, need_avg);
        states.write(
            &row.name,
            mind::sim::agent_state::Key::Emotion,
            anx_val * 0.5,
        );
        states.write(&row.name, mind::sim::agent_state::Key::Attitude, 1.0 - aggr);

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
            plan: mind::sim::drives::Plan {
                text: String::new(),
                prog: 0.0,
                stall: false,
                steps: Vec::new(),
                since_replan: 0,
                tried: Vec::new(),
            },
        };
        let spawned_goals =
            mind::sim::drives::spawn_goals_if_threshold(&mut drive, DRIVE_SPAWN_THRESHOLD);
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
        let ranked_actions = mind::sim::planning::rank_goals(&raw_goals);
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

/// 读取只读模板库中指定人格轴的行为提示（`mind::persona::persona_templates`）。
#[must_use]
pub fn persona_axis_templates(persona: &Persona) -> Vec<mind::persona::Template> {
    mind::persona::persona_templates::for_persona(persona)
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
