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

/// 最小世界背景文件（`af_world`）：六键合形，`world_chain` 为字符串。
fn background(dir: &Path) -> PathBuf {
    let path = dir.join("af_world.json");
    fs::write(
        &path,
        "{\"version\":1,\"producer\":\"world_asm.test\",\"world_class\":{\"era\":\"架空\"},\
\"world_rules\":[],\"world_baseline\":{},\"world_chain\":\"\"}",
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
    fill_remaining_sections(&mut values, &mut numbers, &mut flags);
    Snapshot {
        values,
        numbers,
        flags,
    }
}

/// 补齐 `World::new` 现已强制重跑的 budget / judge / consistency / limits 四段。
fn fill_remaining_sections(
    values: &mut HashMap<String, Arc<str>>,
    numbers: &mut HashMap<String, f64>,
    flags: &mut HashMap<String, bool>,
) {
    for tier in ["regular", "reaction", "boost", "director", "attendee"] {
        numbers.insert(format!("budget.tiers.{tier}.max_calls"), 4.0);
    }
    values.insert("budget.default_class".to_string(), Arc::from("regular"));
    for (index, name) in ["classify", "cause", "consequences", "agency"]
        .iter()
        .enumerate()
    {
        values.insert(format!("judge.steps.{index}"), Arc::from(*name));
    }
    flags.insert("judge.votes_high_enabled".to_string(), false);
    numbers.insert("judge.votes_high".to_string(), 3.0);
    numbers.insert("judge.drive_delta_limit".to_string(), 20.0);
    for (key, value) in [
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
fn duplicate_card_names_are_rejected() {
    let dir = temp_dir("dup-names");
    let bg = background(&dir);
    let run = dir.join("run");
    let fake = Fake {
        reply: "ok".to_string(),
    };
    let places = places();
    let cards = vec![card("阿澜"), card("阿澜")];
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
    let err = World::new(&spec).expect_err("同名角色卡必须拒装");
    assert_matches!(err, Error::Config);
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

#[test]
fn worldview_shape_mismatch_fails_assemble() {
    let dir = temp_dir("worldview_reject");
    let bg = dir.join("af_world.json");
    fs::write(
        &bg,
        "{\"version\":1,\"producer\":\"world_asm.test\",\"world_class\":{},\"world_rules\":[],\"world_baseline\":{},\"world_chain\":{}}",
    )
    .expect("背景文件可写");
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
    let err = World::new(&spec).expect_err("world_chain 对象必须拒装");
    assert_matches!(err, Error::Worldview);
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

#[test]
fn new_world_starts_at_default_hour() {
    let dir = temp_dir("clock_start");
    let world = assemble_ok(&dir);
    assert_eq!(
        world.clock_snapshot().1,
        Some(kernel::engine::daylight::DEFAULT_HOUR),
        "新世界应落到合法起点小时"
    );
}

#[test]
fn unknown_light_does_not_count_colocated_as_lit() {
    let dir = temp_dir("unknown_light");
    let bg = background(&dir);
    let run = dir.join("run");
    let fake = Fake {
        reply: "ok".to_string(),
    };
    let places = vec!["门厅".to_string()];
    let mut a = card("阿澜");
    a.location = Some("门厅".to_string());
    let mut b = card("小满");
    b.location = Some("门厅".to_string());
    let cards = vec![a, b];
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
    let mut world = World::new(&spec).expect("装配成功");
    world.restore_clock(0, None, 0).expect("可将小时恢复为未知");
    world
        .inject_director_event("阿澜", "门厅里一声轻响", &[])
        .expect("导演事件可注入");
    let mem = world.recall_agent_memory("小满", 5);
    assert!(
        mem.iter().all(|line| !line.contains("门厅里一声轻响")),
        "未知天光不得把同格旁观者当成全亮目击，实得 {mem:?}"
    );
}

#[test]
fn sight_yaml_is_loaded_when_present() {
    let dir = temp_dir("sight_yaml");
    let bg = background(&dir);
    let run = dir.join("run");
    fs::create_dir_all(&run).expect("run 目录可创建");
    fs::write(
        run.join("sight.yaml"),
        "light_decay: 0.80\nlight_min: 0.05\nfog_k: 0.32\ndust_block: 225\n\
daylight_default: 0.55\ndark_light: 0.12\nsight_range: 7\nhear_radius: 12.0\n\
floor_weight: 3.0\nsight_dust_damp: 0.85\n",
    )
    .expect("sight.yaml 可写");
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
    World::new(&spec).expect("带 sight.yaml 装配成功");
}

#[test]
fn malformed_sight_yaml_fails_closed() {
    let dir = temp_dir("sight_bad");
    let bg = background(&dir);
    let run = dir.join("run");
    fs::create_dir_all(&run).expect("run 目录可创建");
    fs::write(
        run.join("sight.yaml"),
        "light_decay: 0.80\nsight_range: nope\n",
    )
    .expect("坏 sight.yaml 可写");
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
    let err = World::new(&spec).expect_err("形坏 sight.yaml 必须拒装");
    assert_matches!(err, Error::Config);
}

#[test]
fn incomplete_snapshot_is_rejected() {
    let dir = temp_dir("cfg-incomplete");
    let bg = background(&dir);
    let run = dir.join("run");
    let fake = Fake {
        reply: "ok".to_string(),
    };
    let places = places();
    let cards = vec![card("阿澜")];
    let mut cfg = snapshot();
    cfg.numbers.remove("limits.neighborhood_visits");
    let spec = Spec {
        af_world_path: &bg,
        run_dir: &run,
        seed: 7,
        llm: &fake,
        places: &places,
        cards: &cards,
        light_obs: None,
        cfg,
    };
    let err = World::new(&spec).expect_err("缺 limits 的手写快照必须拒装");
    assert_matches!(err, Error::Config);
}

#[test]
fn truncated_judge_steps_are_rejected() {
    let dir = temp_dir("cfg-steps");
    let bg = background(&dir);
    let run = dir.join("run");
    let fake = Fake {
        reply: "ok".to_string(),
    };
    let places = places();
    let cards = vec![card("阿澜")];
    let mut cfg = snapshot();
    cfg.values.remove("judge.steps.1");
    cfg.values.remove("judge.steps.2");
    cfg.values.remove("judge.steps.3");
    let spec = Spec {
        af_world_path: &bg,
        run_dir: &run,
        seed: 7,
        llm: &fake,
        places: &places,
        cards: &cards,
        light_obs: None,
        cfg,
    };
    let err = World::new(&spec).expect_err("截断 judge.steps 必须拒装");
    assert_matches!(err, Error::Config);
}

#[test]
fn opening_assets_are_credited_during_assemble() {
    let dir = temp_dir("opening-ok");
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
    let opening = vec![("阿澜".to_string(), 10, 5, 2)];
    World::new_with_opening_assets(&spec, &opening).expect("开局入账随装配成功");
    let entries = state_entries(&run);
    assert_eq!(
        entries["economy/阿澜/money"]["value"],
        serde_json::json!(10),
        "开局现金入账"
    );
    assert_eq!(
        entries["economy/阿澜/holding/粮食"]["value"],
        serde_json::json!(5),
        "开局粮食入账"
    );
}

#[test]
fn failed_opening_credit_clears_streams_for_retry() {
    let dir = temp_dir("opening-fail");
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
    // 同一角色同一回合二次 import 同一货品会撞幂等键，入账失败。
    let opening = vec![
        ("阿澜".to_string(), 10, 0, 0),
        ("阿澜".to_string(), 5, 0, 0),
    ];
    let err = World::new_with_opening_assets(&spec, &opening).expect_err("开局入账失败必须拒装");
    assert_matches!(err, Error::Config);
    for name in ["atoms.jsonl", "events.jsonl", "state.jsonl", "state.json"] {
        assert!(
            !run.join(name).exists(),
            "开局入账失败后不得留下半成品流件：{name}"
        );
    }
    World::new(&spec).expect("清掉流件后同一 run_dir 可重试装配");
}
