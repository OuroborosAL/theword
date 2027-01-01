//! `project_agent_eval` 把既有驱力助手接入零 LLM 评估路径的回归用例。
//!
//! 全程离线：夹具是本地装配的最小素材包，不触网、不调模型。

#![expect(clippy::expect_used, reason = "测试：夹具装配失败即测试失败")]

use std::collections::BTreeMap;

use kernel::schema::consts::SCHEMA_VERSION;
use kernel::schema::material_pack::{
    Anxiety, Authority, Index, Needs, Pack, Row, project_log_tail,
};
use kernel::schema::model::{Entry, Event, Snapshot, When};
use mind::adapter::adapter_worldsim::load_material_pack;
use mind::sim::drives::Aim;
use serde_json::json;

/// 评估夹具：一名角色的可变字段。
struct AgentSpec {
    name: &'static str,
    location: &'static str,
    anxiety: Anxiety,
    aggression: f64,
    safety: f64,
    whispers: Vec<String>,
    reflections: Vec<String>,
}

impl AgentSpec {
    fn calm(name: &'static str, location: &'static str) -> Self {
        Self {
            name,
            location,
            anxiety: Anxiety::Calm,
            aggression: 0.0,
            safety: 0.9,
            whispers: Vec::new(),
            reflections: Vec::new(),
        }
    }
}

fn row_of(spec: &AgentSpec) -> Row {
    Row {
        name: spec.name.to_string(),
        alive: true,
        location: spec.location.to_string(),
        needs: Some(Needs {
            libido_supply: spec.safety,
            narcissistic_supply: spec.safety,
            safety: spec.safety,
            superego_pressure: 1.0 - spec.safety,
        }),
        anxiety: Some(spec.anxiety),
        aggression: Some(spec.aggression),
        persona: None,
        goals: Vec::new(),
        psyche: json!({}),
        orders: Vec::new(),
        reflections: spec.reflections.clone(),
        trajectory: Vec::new(),
        debts: Vec::new(),
        whispers: spec.whispers.clone(),
        state_authority: Authority::Simulation,
        psyche_authority: Authority::Absent,
    }
}

fn view_of(specs: &[AgentSpec], events: Vec<Event>) -> mind::adapter::adapter_worldsim::View {
    view_of_with_entries(specs, events, BTreeMap::new())
}

fn view_of_with_entries(
    specs: &[AgentSpec],
    events: Vec<Event>,
    entries: BTreeMap<String, Entry>,
) -> mind::adapter::adapter_worldsim::View {
    let agents: Vec<Row> = specs.iter().map(row_of).collect();
    let log_tail = project_log_tail(&events, None);
    let n_agents = u32::try_from(agents.len()).expect("角色数可落入 u32");
    let n_events = u32::try_from(events.len()).expect("事件数可落入 u32");
    let n_turns = if events.is_empty() { 0 } else { 1 };
    let turn_from = events.first().map(|event| event.when.turn).unwrap_or(0);
    let turn_to = events.last().map(|event| event.when.turn).unwrap_or(0);
    let eid_from = events.first().map(|event| event.eid).unwrap_or(0);
    let eid_to = events.last().map(|event| event.eid).unwrap_or(0);
    let clock = When {
        turn: 1,
        hour: Some(8.0),
        tick: 0,
        day: None,
    };
    let snapshot = Snapshot {
        version: SCHEMA_VERSION,
        turn: 1,
        hour: Some(8.0),
        tick: 0,
        entries,
    };
    let index = Index {
        n_agents,
        n_events,
        n_edges: 0,
        n_atoms: 0,
        n_turns,
        turn_from,
        turn_to,
        eid_from,
        eid_to,
        per_turn: None,
        truncated: false,
        unmapped: Vec::new(),
        read_reports: Vec::new(),
    };
    let pack = Pack::new(
        SCHEMA_VERSION,
        Authority::Simulation,
        clock,
        snapshot,
        agents,
        events,
        Vec::new(),
        Vec::new(),
        log_tail,
        index,
    )
    .expect("素材包可装配");
    let bytes = serde_json::to_vec(&pack).expect("素材包可序列化");
    load_material_pack(bytes.as_slice()).expect("素材包可装载为只读视图")
}

fn eval_of(view: &mind::adapter::adapter_worldsim::View) -> Vec<app::pipeline::AgentEval> {
    let mut book = mind::sim::intents::Book::default();
    app::pipeline::project_agent_eval(view, &mut book)
}

fn action_score(eval: &app::pipeline::AgentEval, action: &str) -> f32 {
    eval.ranked_actions
        .iter()
        .find(|(kind, _)| kind == action)
        .map(|(_, score)| *score)
        .expect("排序结果应含该行动")
}

fn agent_eval<'a>(
    evals: &'a [app::pipeline::AgentEval],
    name: &str,
) -> &'a app::pipeline::AgentEval {
    evals
        .iter()
        .find(|eval| eval.agent == name)
        .expect("评估结果应含该角色")
}

/// 同场恐慌同伴应抬高较平静角色的防御分；同伴缺席或不同场时保持自身焦虑。
#[test]
fn contagion_raises_calmer_agent_when_panicked_peer_is_colocated() {
    let mut calm = AgentSpec::calm("甲", "门口");
    calm.safety = 0.9;
    let mut panic = AgentSpec::calm("乙", "门口");
    panic.anxiety = Anxiety::Panic;
    panic.safety = 0.9;

    let together = eval_of(&view_of(&[calm, panic], Vec::new()));
    let calm_alone = AgentSpec::calm("甲", "门口");
    let mut panic_away = AgentSpec::calm("乙", "后院");
    panic_away.anxiety = Anxiety::Panic;
    let apart = eval_of(&view_of(&[calm_alone, panic_away], Vec::new()));

    let together_defend = action_score(agent_eval(&together, "甲"), "defend");
    let apart_defend = action_score(agent_eval(&apart, "甲"), "defend");
    assert!(
        together_defend > apart_defend,
        "同场恐慌同伴应经情绪传染抬高较平静角色的防御分：together={together_defend} apart={apart_defend}"
    );
}

/// 有低语时态度走 `attitude_note`，观察分不再等于 `1.0 - aggression`。
#[test]
fn attitude_note_is_used_when_whispers_exist() {
    let mut silent = AgentSpec::calm("甲", "门口");
    silent.aggression = 0.0;
    let mut whispered = AgentSpec::calm("甲", "门口");
    whispered.aggression = 0.0;
    whispered.whispers = vec!["++++乙".to_string()];

    let silent_eval = eval_of(&view_of(&[silent], Vec::new()));
    let whispered_eval = eval_of(&view_of(&[whispered], Vec::new()));
    let silent_observe = action_score(agent_eval(&silent_eval, "甲"), "observe");
    let whispered_observe = action_score(agent_eval(&whispered_eval, "甲"), "observe");
    assert!(
        (silent_observe - 1.0).abs() < 1e-6,
        "无社交注记时应保持 1.0 - aggression：{silent_observe}"
    );
    assert!(
        (whispered_observe - silent_observe).abs() > 1e-6,
        "有低语时应走 attitude_note，观察分应不同于 1.0 - aggression：whisper={whispered_observe} silent={silent_observe}"
    );
}

/// 相同需求下，高焦虑经创伤偏置改变涌现目标或排序，对照低焦虑。
#[test]
fn trauma_bias_changes_spawn_or_rank_for_same_needs() {
    let mut calm = AgentSpec::calm("甲", "门口");
    calm.safety = 0.5;
    calm.anxiety = Anxiety::Calm;
    let mut panic = AgentSpec::calm("甲", "门口");
    panic.safety = 0.5;
    panic.anxiety = Anxiety::Panic;

    let calm_eval = eval_of(&view_of(&[calm], Vec::new()));
    let panic_eval = eval_of(&view_of(&[panic], Vec::new()));
    let calm_agent = agent_eval(&calm_eval, "甲");
    let panic_agent = agent_eval(&panic_eval, "甲");
    let safety_goal = Aim::Safety.as_str();
    let calm_spawned_safety = calm_agent
        .spawned_goals
        .iter()
        .any(|goal| goal == safety_goal);
    let panic_spawned_safety = panic_agent
        .spawned_goals
        .iter()
        .any(|goal| goal == safety_goal);
    let spawn_changed = calm_spawned_safety != panic_spawned_safety
        || calm_agent.spawned_goals != panic_agent.spawned_goals;
    let rank_changed = calm_agent.ranked_actions != panic_agent.ranked_actions;
    assert!(
        spawn_changed || rank_changed,
        "相同需求下高创伤应改变涌现目标或排序：calm_spawn={:?} panic_spawn={:?} calm_rank={:?} panic_rank={:?}",
        calm_agent.spawned_goals,
        panic_agent.spawned_goals,
        calm_agent.ranked_actions,
        panic_agent.ranked_actions
    );
    assert!(
        panic_spawned_safety,
        "高焦虑创伤偏置应使安全供给越阈并生成安全目标：{:?}",
        panic_agent.spawned_goals
    );
    assert!(
        !calm_spawned_safety,
        "低焦虑同需求不应仅因创伤生成安全目标：{:?}",
        calm_agent.spawned_goals
    );
}

/// 状态条目带 BDI JSON 时，评估拍读取 `plan.stall` / `plan.text`，且停滞不丢目标。
#[test]
fn eval_uses_bdi_stall_when_state_entries_contain_bdi_json() {
    let mut panic = AgentSpec::calm("甲", "门口");
    panic.safety = 0.5;
    panic.anxiety = Anxiety::Panic;

    let without = eval_of(&view_of(&[panic], Vec::new()));
    let without_agent = agent_eval(&without, "甲");
    assert!(
        !without_agent.spawned_goals.is_empty(),
        "对照拍应涌现目标：{:?}",
        without_agent.spawned_goals
    );

    let mut snap = mind::sim::bdi::BdiSnapshot::new("守夜");
    snap.plan.stall = true;
    snap.plan.text = "守夜".to_string();
    let mut entries = BTreeMap::new();
    entries.insert(
        "agent/甲/bdi".to_string(),
        Entry {
            value: snap.to_json(),
            etype: "map".to_string(),
            rev: 1,
            last_aid: None,
        },
    );
    let mut panic_bdi = AgentSpec::calm("甲", "门口");
    panic_bdi.safety = 0.5;
    panic_bdi.anxiety = Anxiety::Panic;
    let view = view_of_with_entries(&[panic_bdi], Vec::new(), entries);
    let plan = app::pipeline::eval_drive_plan(&view, "甲");
    assert!(plan.stall, "BDI JSON 在场时评估计划应读取 stall=true");
    assert_eq!(plan.text, "守夜");
    assert!(
        mind::sim::drives::stall_sources_disagree(&plan, false),
        "机械停滞且无自报时应判定双源不一致"
    );

    let with_bdi = eval_of(&view);
    let with_agent = agent_eval(&with_bdi, "甲");
    assert_eq!(
        with_agent.spawned_goals, without_agent.spawned_goals,
        "停滞双源不一致时不得丢弃涌现目标：without={:?} with={:?}",
        without_agent.spawned_goals, with_agent.spawned_goals
    );
}
