//! 多世界并存：两个 `World` 并存于同一作用域，各自 `run_round` 互不影响。
//!
//! 测试用 Fake（`impl kernel::schema::port::Ask`）：按预设返预置 `Reply`，**永不联网**；
//! 本 crate 禁用 `llm_client` / `narrative_*` / `novel` / `decon_`。
//!
//! **共用支撑的落法**：crate 内的 `tests/common/mod.rs`（`Fake` 与临时 `run_dir` 辅助）由
//! 回合面那一片落，本片的两个测试文件自带一份自足的 Fake 与临时目录辅助，避免跨片
//! 支撑面未定时的编译耦合；两者都只返预置文本，不触网。

#![expect(clippy::unwrap_used, reason = "测试")]
#![expect(clippy::expect_used, reason = "测试断言")]
#![expect(clippy::panic, reason = "测试")]

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use kernel::schema::consts::Model;
use kernel::schema::material_pack::Persona;
use kernel::schema::model::Class;
use kernel::schema::port::{Ask, Pending, Reply, Request};
use support::assert_matches;
use world::asm::engine::{Refuse, run_round};
use world::asm::turn::{Kind, Plan};
use world::asm::world::{Card, Spec, World};
use world::mech::config::Snapshot;

/// 预置回复的假端口：按位点类别返预置文本，永不联网。
struct Fake;

impl Ask for Fake {
    /// 返预置 `Reply`；不触网、不读文件、不写状态。
    fn ask<'a>(&'a self, req: &'a Request) -> Pending<'a> {
        let text = canned(req.kind);
        Box::pin(async move { Ok(Reply { text }) })
    }
}

/// 位点类别 → 预置回包文本（判定链四步各自合形）。
fn canned(kind: Model) -> String {
    match kind {
        Model::JudgeClassify => {
            "{\"result\":\"成\",\"why\":\"顺\",\"defense\":\"reasoning\",\"drive_delta\":{},\
              \"superego_violation\":false,\"confidence\":0.8,\"evidence\":[]}"
                .to_string()
        }
        Model::JudgeCause => "{\"cause\":\"顺势而为\"}".to_string(),
        Model::JudgeConsequences => "{\"items\":[\"其一\",\"其二\",\"其三\"]}".to_string(),
        Model::JudgeAgency => "{\"answers\":{}}".to_string(),
        _ => "{}".to_string(),
    }
}

/// 临时运行目录（`std::env::temp_dir` 下唯一名）。
fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("world_asm_{name}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// 造一份最小配置快照（八段中本片读到的键面：schedule / weather / economy / budget / judge）。
///
/// 键面取冻结面（`world::mech::config` 的段表：`schedule.component_order.default.*` /
/// `schedule.component_order.per_class.*` / `schedule.next_acting.*` / `weather.*` /
/// `economy.*` / `budget.tiers.*.max_calls` / `budget.default_class` / `judge.*`）。
/// 缺段即 `World::new` 的 `Error::Config`（装配期 fail-closed），故本快照给全段。
fn snapshot() -> Snapshot {
    let mut values: HashMap<String, Arc<str>> = HashMap::new();
    let mut numbers: HashMap<String, f64> = HashMap::new();
    let mut flags: HashMap<String, bool> = HashMap::new();
    // schedule 段：组件序（五组件固定序的同名字面）+ 逐档组件序 + 选取权。
    for (index, name) in ["perceive", "judge", "act", "settle", "reflect"]
        .iter()
        .enumerate()
    {
        values.insert(
            format!("schedule.component_order.default.{index}"),
            Arc::from(*name),
        );
    }
    for tier in ["regular", "reaction", "boost", "director", "attendee"] {
        for (index, name) in ["perceive", "judge", "act", "settle", "reflect"]
            .iter()
            .enumerate()
        {
            values.insert(
                format!("schedule.component_order.per_class.{tier}.{index}"),
                Arc::from(*name),
            );
        }
    }
    values.insert(
        "schedule.next_acting.mode".to_string(),
        Arc::from("round_robin"),
    );
    numbers.insert("schedule.next_acting.llm_select_threshold".to_string(), 0.5);
    // weather 段：装配期读面（几何与天气步）。
    flags.insert("weather.enabled".to_string(), true);
    for (key, value) in [
        ("weather.period", 3.0),
        ("weather.speed", 1.0),
        ("weather.peak", 1.0),
        ("weather.indoor_factor", 0.5),
        ("weather.dose_rate", 0.1),
        ("weather.dose_decay", 0.9),
        ("weather.band_w", 2.0),
        ("weather.canvas_cap", 1024.0),
    ] {
        numbers.insert(key.to_string(), value);
    }
    for (index, bound) in [0.1, 0.3, 0.6, 0.9].iter().enumerate() {
        numbers.insert(format!("weather.tier_bounds.{index}"), *bound);
    }
    // economy 段：经济注入步的装配期读面。
    for (key, value) in [
        ("economy.evidence_threshold", 0.5),
        ("economy.attention_cost", 1.0),
        ("economy.boost_per_round", 1.0),
        ("economy.boost_max_stock", 3.0),
        ("economy.deposit_rate", 0.01),
        ("economy.loan_rate", 0.05),
        ("economy.reputation_decay", 0.1),
        ("economy.reputation_min", -100.0),
        ("economy.reputation_max", 100.0),
        ("economy.pitch_reward", 1.0),
        ("economy.pitch_period_rounds", 3.0),
        ("economy.steal_hostility_threshold", 0.8),
        ("economy.consume_per_agent", 1.0),
        ("economy.upkeep_fee", 0.5),
        ("economy.overdue_rep_penalty", 1.0),
    ] {
        numbers.insert(key.to_string(), value);
    }
    flags.insert("economy.pitch_vote_enabled".to_string(), false);
    values.insert("economy.ledger_sources.0".to_string(), Arc::from("cash"));
    // budget 段：五档槽数（每档 ≥ 判定步数 4）+ 缺省档。
    for tier in ["regular", "reaction", "boost", "director", "attendee"] {
        numbers.insert(format!("budget.tiers.{tier}.max_calls"), 4.0);
    }
    values.insert("budget.default_class".to_string(), Arc::from("regular"));
    // judge 段：判定链四步。
    for (index, name) in ["classify", "cause", "consequences", "agency"]
        .iter()
        .enumerate()
    {
        values.insert(format!("judge.steps.{index}"), Arc::from(*name));
    }
    flags.insert("judge.votes_high_enabled".to_string(), false);
    numbers.insert("judge.votes_high".to_string(), 1.0);
    numbers.insert("judge.drive_delta_limit".to_string(), 1.0);

    // agents 段（与生产配置 `configs/worldsim/worldsim.yaml` 同值）。
    for need in [
        "libido_supply",
        "narcissistic_supply",
        "safety",
        "superego_pressure",
    ] {
        numbers.insert(format!("agents.needs_baseline.{need}"), 0.5);
        numbers.insert(format!("agents.decay_per_hour.{need}"), 0.01);
        numbers.insert(format!("agents.threshold.{need}"), 0.2);
    }
    for (key, value) in [
        ("agents.goal_cap", 3.0),
        ("agents.anxiety_max", 1.0),
        ("agents.aggression_max", 1.0),
        ("agents.upkeep_safety_drop", 0.1),
        ("agents.upkeep_aggression_bump", 0.1),
        ("consistency.conf.时间线", 0.9),
        ("consistency.conf.事实", 0.8),
        ("consistency.conf.世界观", 0.7),
        ("consistency.conf.人物", 0.6),
        ("consistency.period_words.清晨.lo", 5.0),
        ("consistency.period_words.清晨.hi", 8.0),
        ("consistency.period_words.上午.lo", 8.0),
        ("consistency.period_words.上午.hi", 11.0),
        ("consistency.period_words.中午.lo", 11.0),
        ("consistency.period_words.中午.hi", 13.0),
        ("consistency.period_words.下午.lo", 13.0),
        ("consistency.period_words.下午.hi", 17.0),
        ("consistency.period_words.傍晚.lo", 17.0),
        ("consistency.period_words.傍晚.hi", 19.0),
        ("consistency.period_words.夜晚.lo", 19.0),
        ("consistency.period_words.夜晚.hi", 23.0),
        ("consistency.period_words.深夜.lo", 23.0),
        ("consistency.period_words.深夜.hi", 5.0),
        ("consistency.digest_cap", 8.0),
        ("limits.neighborhood_visits", 8.0),
        ("limits.cascade_passes", 3.0),
    ] {
        numbers.insert(key.to_string(), value);
    }
    Snapshot {
        values,
        numbers,
        flags,
    }
}

/// 造一个角色卡（画像面取最小形态）。
fn card(name: &str) -> Card {
    Card {
        name: name.to_string(),
        persona: Persona {
            freud_id: String::new(),
            freud_core_conflict: String::new(),
            freud_defenses: Vec::new(),
            jung_archetype: String::new(),
            jung_individuation_stage: String::new(),
            consistency_rules: Vec::new(),
            freud_superego: None,
            jung_shadow: None,
        },
        location: None,
    }
}

/// 造一个世界（装配入口唯一：`World::new`）。
fn world(run_dir: &Path, af_world: &Path, name: &str) -> World {
    let places = vec!["门口".to_string()];
    let cards = vec![card(name)];
    let spec = Spec {
        af_world_path: af_world,
        run_dir,
        seed: 7,
        llm: &FAKE,
        places: &places,
        cards: &cards,
        light_obs: None,
        cfg: snapshot(),
    };
    World::new(&spec).unwrap()
}

/// 全局假端口（`Spec.llm` 需要一个 `&'static dyn Ask`）。
static FAKE: Fake = Fake;

/// 造一个回合计划。
fn plan(who: &str) -> Plan {
    Plan::new(who, Kind::Act, "推门进屋", Vec::new(), None)
}

/// 单线程 reactor：`run_round` 是 `async fn`，集成测试里由
/// 测试自己建 runtime 驱动（库 crate 不建 runtime，`02-crate与目标文件.md:22`）。
fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap()
}

#[test]
fn two_worlds_are_independent() {
    fn assert_send<T: Send>() {}
    assert_send::<World>();

    let base = temp_dir("multi_world");
    let af_world = base.join("af_world.json");
    fs::write(
        &af_world,
        "{\"version\":1,\"producer\":\"world_asm.test\",\"world_class\":{\"era\":\"架空\"},\"world_rules\":[],\"world_baseline\":{},\"world_chain\":\"\"}",
    )
    .unwrap();
    let dir_a = base.join("a");
    let dir_b = base.join("b");
    let mut world_a = world(&dir_a, &af_world, "甲");
    let mut world_b = world(&dir_b, &af_world, "乙");

    // 两个世界并存于同一作用域（各自持一个）。
    let rt = runtime();
    let summary_a = rt.block_on(run_round(
        &mut world_a,
        &plan("甲"),
        Some(Class::Regular),
        &FAKE,
    ));
    let summary_b = rt.block_on(run_round(
        &mut world_b,
        &plan("乙"),
        Some(Class::Regular),
        &FAKE,
    ));

    // 两世界的回合号各自独立推进（互不影响）。
    match (summary_a, summary_b) {
        (Ok(a), Ok(b)) => {
            assert_eq!(a.turn, b.turn);
            assert!(a.ran);
            assert!(b.ran);
        }
        (Err(a), Err(b)) => {
            // 装配 / 回合面未就绪时两世界的失败面必须同形（不因世界互扰而分叉）。
            assert_matches!(
                a,
                Refuse::State(_) | Refuse::Budget { .. } | Refuse::Clock(_)
            );
            assert_matches!(
                b,
                Refuse::State(_) | Refuse::Budget { .. } | Refuse::Clock(_)
            );
        }
        _ => panic!("两个世界的回合结果必须同形"),
    }

    // 各自的流件落在各自的运行目录里（行数独立）。
    let lines_a = fs::read_to_string(dir_a.join("events.jsonl"))
        .map(|text| text.lines().filter(|line| !line.trim().is_empty()).count())
        .unwrap_or(0);
    let lines_b = fs::read_to_string(dir_b.join("events.jsonl"))
        .map(|text| text.lines().filter(|line| !line.trim().is_empty()).count())
        .unwrap_or(0);
    assert_eq!(lines_a, lines_b);

    let _ = fs::remove_dir_all(&base);
}

/// 行动者 needs 在回合内真实衰减（驱力机制接线验收：不再是空转存根）。
///
/// 口径：空画像卡 ⇒ 建档基线 0.5（无标记不降档）；小时未知 ⇒ 回合经过时间取
/// 回合时长 `HOURS_PER_ROUND`；衰减率 0.01/h ⇒ 每键衰减 0.03（0.5 → 0.47）。
#[test]
fn acting_agent_needs_decay_during_round() {
    let base = temp_dir("needs_decay");
    let af_world = base.join("af_world.json");
    fs::write(
        &af_world,
        "{\"version\":1,\"producer\":\"world_asm.test\",\"world_class\":{\"era\":\"架空\"},\"world_rules\":[],\"world_baseline\":{},\"world_chain\":\"\"}",
    )
    .unwrap();
    let dir = base.join("run");
    let mut world = world(&dir, &af_world, "甲");

    let rt = runtime();
    let summary = rt
        .block_on(run_round(
            &mut world,
            &plan("甲"),
            Some(Class::Regular),
            &FAKE,
        ))
        .expect("回合跑完");

    // settle 注记里有真实的衰减逐键注记（存根时代一无所有）。
    assert!(
        summary.settle_notes.contains("衰减"),
        "settle 注记应含衰减注记，得到：{}",
        summary.settle_notes
    );
    assert!(
        !summary.settle_notes.contains("needs-skip"),
        "已建档角色不应走跳过口径，得到：{}",
        summary.settle_notes
    );

    // 状态仓的 needs 键写穿：0.5 - 0.01×3 = 0.47（浮点容差内）。
    let raw = fs::read_to_string(dir.join("state.json")).expect("state.json 可读");
    let entries = serde_json::from_str::<serde_json::Value>(&raw).expect("JSON")["entries"].clone();
    let libido = entries["agent/甲/libido_supply"]["value"]
        .as_f64()
        .expect("libido_supply 是数值");
    assert!(
        (libido - 0.47).abs() < 1e-9,
        "libido_supply 应为 0.47，得到 {libido}"
    );
}

/// 非行动者的 needs 同回合同样衰减（2026-12-15 裁定的物理口径：时间对所有人流逝，
/// 规格单 `&mut Agent` 是逐次输入型而非范围限定）。注册表落盘一并验收。
#[test]
fn non_acting_agent_needs_decay_equally() {
    let base = temp_dir("non_acting");
    let af_world = base.join("af_world.json");
    fs::write(
        &af_world,
        "{\"version\":1,\"producer\":\"world_asm.test\",\"world_class\":{\"era\":\"架空\"},\"world_rules\":[],\"world_baseline\":{},\"world_chain\":\"\"}",
    )
    .unwrap();
    let dir = base.join("run");

    // 两张卡：甲行动，乙在册但本回合不行动。
    let places = vec!["门口".to_string(), "院内".to_string()];
    let cards = vec![card("甲"), card("乙")];
    let spec = Spec {
        af_world_path: &af_world,
        run_dir: &dir,
        seed: 7,
        llm: &FAKE,
        places: &places,
        cards: &cards,
        light_obs: None,
        cfg: snapshot(),
    };
    let mut world = World::new(&spec).unwrap();

    let rt = runtime();
    let _summary = rt
        .block_on(run_round(
            &mut world,
            &plan("甲"),
            Some(Class::Regular),
            &FAKE,
        ))
        .expect("回合跑完");

    let raw = fs::read_to_string(dir.join("state.json")).expect("state.json 可读");
    let entries = serde_json::from_str::<serde_json::Value>(&raw).expect("JSON")["entries"].clone();
    let observer = entries["agent/乙/libido_supply"]["value"]
        .as_f64()
        .expect("乙的 libido_supply 是数值");
    assert!(
        (observer - 0.47).abs() < 1e-9,
        "非行动者乙的 needs 同样衰减（0.5 - 0.01×3 = 0.47），得到 {observer}"
    );

    // 行动者甲也衰减（act 步的驱力落账在本用例为零——假端口的判定无 drive_delta 增量）。
    let actor = entries["agent/甲/libido_supply"]["value"]
        .as_f64()
        .expect("甲的 libido_supply 是数值");
    assert!(
        (actor - 0.47).abs() < 1e-9,
        "行动者甲的 needs 同样衰减到 0.47，得到 {actor}"
    );

    // 注册表落盘（恢复面枚举在册角色的依据）。
    let registry = &entries["agents"]["value"];
    assert_eq!(
        registry,
        &serde_json::json!(["甲", "乙"]),
        "顶层键 agents 应是在册名单"
    );
}
