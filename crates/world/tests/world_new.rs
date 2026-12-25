//! `World::new` 的 fail-closed 闸与八步装配序（`specs/world_asm.md` §4.2 的
//! `cargo test -p world_asm --test world_new`）。
//!
//! 全部用例零网络：判定端口用假实现（返预置回复），世界背景是测试自造的最小文件，
//! 配置快照是测试自造的最小构造。

#![expect(clippy::expect_used, reason = "测试断言用的期望")]

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use kernel::schema::material_pack::Persona;
use kernel::schema::port::{Ask, Pending, Reply, Request};
use support::assert_matches;
use world::asm::world::{Card, Error, Row, Spec, World};
use world::mech::config::Snapshot;

/// 八步装配序的期望标记（与 `world::asm::world` 的步序标记逐条对应）。
const EXPECTED_STEPS: [&str; 8] = [
    "clock", "rng", "store", "view", "geometry", "agents", "economy", "dispatch",
];

/// 假判定端口：返预置回复，永不联网。
struct Fake {
    /// 预置回复文本。
    reply: String,
}

impl Ask for Fake {
    fn ask<'a>(&'a self, _req: &'a Request) -> Pending<'a> {
        let text = self.reply.clone();
        Box::pin(async move { Ok(Reply { text }) })
    }
}

/// 临时目录（唯一名；测试自造，不依赖工作区外的第三方临时目录 crate）。
fn temp_dir(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("world_asm_{tag}_{}_{nanos}", std::process::id()));
    fs::create_dir_all(&dir).expect("临时目录可创建");
    dir
}

/// 最小世界背景文件（`af_world`）：可读且非空即过装载闸。
fn background(dir: &Path) -> PathBuf {
    let path = dir.join("af_world.json");
    fs::write(
        &path,
        "{\"version\":1,\"producer\":\"world_asm.test\",\"world_class\":{},\
\"world_rules\":[],\"world_baseline\":{},\"world_chain\":{}}",
    )
    .expect("背景文件可写");
    path
}

/// 最小八段配置快照（组件序 / 天气段 / 经济段）。
fn snapshot() -> Snapshot {
    let mut values: HashMap<String, Arc<str>> = HashMap::new();
    let mut numbers: HashMap<String, f64> = HashMap::new();
    let mut flags: HashMap<String, bool> = HashMap::new();

    let order = ["perceive", "judge", "act", "settle", "reflect"];
    for (i, name) in order.iter().enumerate() {
        values.insert(
            format!("schedule.component_order.default.{i}"),
            Arc::from(*name),
        );
    }
    for tier in ["regular", "reaction", "boost", "director", "attendee"] {
        for (i, name) in order.iter().enumerate() {
            values.insert(
                format!("schedule.component_order.per_class.{tier}.{i}"),
                Arc::from(*name),
            );
        }
    }
    values.insert("schedule.next_acting.mode".to_string(), Arc::from("fifo"));
    numbers.insert("schedule.next_acting.llm_select_threshold".to_string(), 0.5);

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
    for (i, bound) in [0.1, 0.3, 0.6, 0.9].iter().enumerate() {
        numbers.insert(format!("weather.tier_bounds.{i}"), *bound);
    }

    for (key, value) in [
        ("economy.evidence_threshold", 0.5),
        ("economy.attention_cost", 1.0),
        ("economy.boost_per_round", 2.0),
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
    ] {
        numbers.insert(key.to_string(), value);
    }
    Snapshot {
        values,
        numbers,
        flags,
    }
}

/// 最小角色画像。
fn persona() -> Persona {
    Persona {
        freud_id: "id".to_string(),
        freud_core_conflict: "conflict".to_string(),
        freud_defenses: vec!["rationalization".to_string()],
        jung_archetype: "sage".to_string(),
        jung_individuation_stage: "middle".to_string(),
        consistency_rules: vec!["rule".to_string()],
        freud_superego: None,
        jung_shadow: None,
    }
}

/// 最小角色卡。
fn card(name: &str) -> Card {
    Card {
        name: name.to_string(),
        persona: persona(),
        location: None,
    }
}

/// 最小地点表。
fn places() -> Vec<String> {
    vec!["门厅".to_string(), "后院".to_string()]
}

/// 一次成功装配的用例骨架（返回装配好的世界）。
fn assemble_ok(dir: &Path) -> World {
    let bg = background(dir);
    let run = dir.join("run");
    let fake = Fake {
        reply: "ok".to_string(),
    };
    let places = places();
    let cards = vec![card("阿澜")];
    let spec = Spec {
        af_world_path: &bg,
        run_dir: &run,
        seed: 7,
        llm: &fake,
        places: &places,
        cards: &cards,
        light_obs: None,
        cfg: snapshot(),
    };
    World::new(&spec).expect("装配成功")
}

#[test]
fn assembles_in_fixed_eight_step_order() {
    let dir = temp_dir("ok");
    let world = assemble_ok(&dir);
    assert_eq!(world.assembly_log(), &EXPECTED_STEPS[..]);
}

#[test]
fn empty_places_is_rejected() {
    let dir = temp_dir("places");
    let bg = background(&dir);
    let run = dir.join("run");
    let fake = Fake {
        reply: "ok".to_string(),
    };
    let places: Vec<String> = Vec::new();
    let cards = vec![card("阿澜")];
    let spec = Spec {
        af_world_path: &bg,
        run_dir: &run,
        seed: 7,
        llm: &fake,
        places: &places,
        cards: &cards,
        light_obs: None,
        cfg: snapshot(),
    };
    let err = World::new(&spec).expect_err("空地点表被拒");
    assert_matches!(err, Error::EmptyPlaces);
}

#[test]
fn empty_cards_is_rejected() {
    let dir = temp_dir("cards");
    let bg = background(&dir);
    let run = dir.join("run");
    let fake = Fake {
        reply: "ok".to_string(),
    };
    let places = places();
    let cards: Vec<Card> = Vec::new();
    let spec = Spec {
        af_world_path: &bg,
        run_dir: &run,
        seed: 7,
        llm: &fake,
        places: &places,
        cards: &cards,
        light_obs: None,
        cfg: snapshot(),
    };
    let err = World::new(&spec).expect_err("空角色卡表被拒");
    assert_matches!(err, Error::NoCards);
}

#[test]
fn more_cards_than_places_assembles() {
    // 2026-12-15 空间 v1 裁决：cards > places 不再拒装（索引轮转落位的残留约束
    // 已撤销；证据落位下多名角色同址是常态）。本测试锁定「多卡少地照常装配」。
    let dir = temp_dir("many");
    let bg = background(&dir);
    let run = dir.join("run");
    let fake = Fake {
        reply: "ok".to_string(),
    };
    let places = places();
    let cards = vec![card("阿澜"), card("小满"), card("老陈")];
    let spec = Spec {
        af_world_path: &bg,
        run_dir: &run,
        seed: 7,
        llm: &fake,
        places: &places,
        cards: &cards,
        light_obs: None,
        cfg: snapshot(),
    };
    World::new(&spec).expect("卡多于地点照常装配（约束已撤销）");
}

#[test]
fn placement_lands_in_state_store() {
    // 空间 v1：卡面 location（在 places 名单内）落进状态仓 `agent/<名>/location`。
    let dir = temp_dir("place-ok");
    let bg = background(&dir);
    let run = dir.join("run");
    let fake = Fake {
        reply: "ok".to_string(),
    };
    let places = places();
    let mut c = card("阿澜");
    c.location = Some("后院".to_string());
    let cards = vec![c];
    let spec = Spec {
        af_world_path: &bg,
        run_dir: &run,
        seed: 7,
        llm: &fake,
        places: &places,
        cards: &cards,
        light_obs: None,
        cfg: snapshot(),
    };
    World::new(&spec).expect("带落位装配成功");
    let raw = std::fs::read_to_string(run.join("state.json")).expect("state.json 存在");
    let state: serde_json::Value = serde_json::from_str(&raw).expect("state.json 是 JSON");
    let entries = state["entries"].as_object().expect("entries 是对象");
    let loc = entries
        .get("agent/阿澜/location")
        .expect("落位条目存在于状态仓");
    assert_eq!(loc["value"], serde_json::json!("后院"), "落位值正确");
}

#[test]
fn placement_outside_places_is_rejected() {
    // 落位必须在 places 名单内（输入契约）——不在即 fail-closed，不编造落位。
    let dir = temp_dir("place-bad");
    let bg = background(&dir);
    let run = dir.join("run");
    let fake = Fake {
        reply: "ok".to_string(),
    };
    let places = places();
    let mut c = card("阿澜");
    c.location = Some("不存在的地方".to_string());
    let cards = vec![c];
    let spec = Spec {
        af_world_path: &bg,
        run_dir: &run,
        seed: 7,
        llm: &fake,
        places: &places,
        cards: &cards,
        light_obs: None,
        cfg: snapshot(),
    };
    let err = World::new(&spec).expect_err("名单外落位被拒");
    assert_matches!(err, Error::Config);
}

#[test]
fn bad_light_row_is_rejected() {
    let dir = temp_dir("light");
    let bg = background(&dir);
    let run = dir.join("run");
    let fake = Fake {
        reply: "ok".to_string(),
    };
    let places = places();
    let cards = vec![card("阿澜")];
    // 坏行：词面不在闭集内，且字符位越界（两者任一即拒）。
    let rows = vec![Row {
        text: "下雨".to_string(),
        char_start: 9999,
    }];
    let spec = Spec {
        af_world_path: &bg,
        run_dir: &run,
        seed: 7,
        llm: &fake,
        places: &places,
        cards: &cards,
        light_obs: Some(&rows),
        cfg: snapshot(),
    };
    let err = World::new(&spec).expect_err("坏光线观察行被拒");
    assert_matches!(err, Error::BadLightRow);
}

#[test]
fn second_assembly_into_same_run_dir_is_rejected() {
    let dir = temp_dir("reentrant");
    let _world = assemble_ok(&dir);

    let bg = background(&dir);
    let run = dir.join("run");
    let fake = Fake {
        reply: "ok".to_string(),
    };
    let places = places();
    let cards = vec![card("阿澜")];
    let spec = Spec {
        af_world_path: &bg,
        run_dir: &run,
        seed: 7,
        llm: &fake,
        places: &places,
        cards: &cards,
        light_obs: None,
        cfg: snapshot(),
    };
    let err = World::new(&spec).expect_err("同一 run_dir 二次装配被拒");
    assert_matches!(err, Error::Reentrant);
}

// —— 建档落盘验收（装配件 → 世界状态的最后一段）——

/// 读运行目录的状态仓 JSON（`state.json` 的 `entries` 面）。
fn state_entries(run: &Path) -> serde_json::Value {
    let raw = fs::read_to_string(run.join("state.json")).expect("state.json 可读");
    serde_json::from_str::<serde_json::Value>(&raw).expect("state.json 是 JSON")["entries"].clone()
}

#[test]
fn agent_state_entries_are_written_at_assembly() {
    let dir = temp_dir("agent_state");
    let run = dir.join("run");
    let _world = assemble_ok(&dir);
    let entries = state_entries(&run);

    // 建档八写：alive / anxiety / aggression / needs 四键 / consistency_rules。
    assert_eq!(
        entries["agent/阿澜/alive"]["value"],
        serde_json::Value::Bool(true),
        "alive 落盘"
    );
    assert_eq!(
        entries["agent/阿澜/consistency_rules"]["value"],
        serde_json::json!(["rule"]),
        "画像的一致性规则落盘（fixture persona 的规则是 [\"rule\"]）"
    );
    for need in [
        "libido_supply",
        "narcissistic_supply",
        "safety",
        "superego_pressure",
    ] {
        assert!(
            entries[format!("agent/阿澜/{need}")]["value"].is_number(),
            "needs 键 {need} 落盘"
        );
    }
    // 画像在场标记 ⇒ 基线降档（min(0.5, 0.2) = 0.2）：fixture 画像三标记齐在场。
    assert_eq!(
        entries["agent/阿澜/libido_supply"]["value"],
        serde_json::json!(0.2),
        "个体标识在场 ⇒ libido_supply 低侧基线"
    );
}

#[test]
fn empty_persona_is_accounted_in_degrade_ledger() {
    let dir = temp_dir("agent_empty");
    let run = dir.join("run");
    let bg = background(&dir);
    let fake = Fake {
        reply: "ok".to_string(),
    };
    let places = places();
    // 全空画像：解构无证据时的真实交付形（种不到位的角色）。
    let empty = Card {
        name: "阿澜".to_string(),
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
    };
    let cards = vec![empty];
    let spec = Spec {
        af_world_path: &bg,
        run_dir: &run,
        seed: 7,
        llm: &fake,
        places: &places,
        cards: &cards,
        light_obs: None,
        cfg: snapshot(),
    };
    let _world = World::new(&spec).expect("空画像不拒收（占位路径）");

    // 降级账出声：audit/degrade.jsonl 里有画像占位一笔。
    let ledger =
        fs::read_to_string(run.join("audit").join("degrade.jsonl")).expect("degrade.jsonl 可读");
    assert!(
        ledger.contains("agents.persona_default"),
        "画像占位必须进降级账，得到：{ledger}"
    );

    // 占位规则落盘（可见的占位，不是静默缺失）。
    let entries = state_entries(&run);
    let rules = entries["agent/阿澜/consistency_rules"]["value"]
        .as_array()
        .expect("规则是数组");
    assert!(
        rules
            .iter()
            .any(|r| r.as_str().is_some_and(|t| t.contains("画像缺"))),
        "占位规则落盘出声，得到：{rules:?}"
    );
}
