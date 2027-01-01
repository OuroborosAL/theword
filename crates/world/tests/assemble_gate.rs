//! 装配入口的六条 fail-closed 分支与「不落半个世界」闸
//! 。
//!
//! 全部用例零网络：判定端口用假实现，世界背景是测试自造的最小文件，配置快照是测试
//! 自造的最小构造。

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

/// 三流件名（失败后目录内不得残留这些半截产物）。
const STREAM_FILES: [&str; 3] = ["atoms.jsonl", "events.jsonl", "state.jsonl"];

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

/// 临时目录（唯一名）。
fn temp_dir(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!(
        "world_asm_gate_{tag}_{}_{nanos}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).expect("临时目录可创建");
    dir
}

/// 最小世界背景文件（`af_world`）。
fn background(dir: &Path) -> PathBuf {
    let path = dir.join("af_world.json");
    fs::write(
        &path,
        "{\"version\":1,\"producer\":\"world_asm.test\",\"world_class\":{\"era\":\"架空\"},\"world_rules\":[],\"world_baseline\":{},\"world_chain\":\"\"}",
    )
    .expect("背景文件可写");
    path
}

/// 最小八段配置快照（组件序 / 天气段 / 经济段）。
///
/// `bad_weather_bounds` 为真时天气四界非严格递增 ⇒ 第 ⑤ 步（几何与天气）失败。
fn snapshot(bad_weather_bounds: bool) -> Snapshot {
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
    let bounds = if bad_weather_bounds {
        [0.9, 0.3, 0.6, 0.9]
    } else {
        [0.1, 0.3, 0.6, 0.9]
    };
    for (i, bound) in bounds.iter().enumerate() {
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

#[test]
fn empty_places_gate() {
    let dir = temp_dir("places");
    let bg = background(&dir);
    let fake = Fake {
        reply: "ok".to_string(),
    };
    let places: Vec<String> = Vec::new();
    let cards = vec![card("阿澜")];
    let spec = Spec {
        af_world_path: &bg,
        run_dir: &dir.join("run"),
        seed: 7,
        llm: &fake,
        places: &places,
        cards: &cards,
        light_obs: None,
        cfg: snapshot(false),
    };
    let err = World::new(&spec).expect_err("空地点表被拒");
    assert_matches!(err, Error::EmptyPlaces);
}

#[test]
fn empty_cards_gate() {
    let dir = temp_dir("cards");
    let bg = background(&dir);
    let fake = Fake {
        reply: "ok".to_string(),
    };
    let places = places();
    let cards: Vec<Card> = Vec::new();
    let spec = Spec {
        af_world_path: &bg,
        run_dir: &dir.join("run"),
        seed: 7,
        llm: &fake,
        places: &places,
        cards: &cards,
        light_obs: None,
        cfg: snapshot(false),
    };
    let err = World::new(&spec).expect_err("空角色卡表被拒");
    assert_matches!(err, Error::NoCards);
}

#[test]
fn too_many_cards_gate() {
    // 2026-12-15 空间 v1 裁决：cards > places 不再拒装——约束是索引轮转落位的
    // 残留；证据落位下多名角色同址是常态。本测试锁定「多卡少地照常装配」。
    let dir = temp_dir("many");
    let bg = background(&dir);
    let fake = Fake {
        reply: "ok".to_string(),
    };
    let places = places();
    let cards = vec![card("阿澜"), card("小满"), card("老陈")];
    let spec = Spec {
        af_world_path: &bg,
        run_dir: &dir.join("run"),
        seed: 7,
        llm: &fake,
        places: &places,
        cards: &cards,
        light_obs: None,
        cfg: snapshot(false),
    };
    World::new(&spec).expect("卡多于地点照常装配（约束已撤销）");
}

#[test]
fn bad_light_row_gate() {
    let dir = temp_dir("light");
    let bg = background(&dir);
    let fake = Fake {
        reply: "ok".to_string(),
    };
    let places = places();
    let cards = vec![card("阿澜")];
    let rows = vec![Row {
        text: "下雨".to_string(),
        char_start: 9999,
    }];
    let spec = Spec {
        af_world_path: &bg,
        run_dir: &dir.join("run"),
        seed: 7,
        llm: &fake,
        places: &places,
        cards: &cards,
        light_obs: Some(&rows),
        cfg: snapshot(false),
    };
    let err = World::new(&spec).expect_err("坏光线观察行被拒");
    assert_matches!(err, Error::BadLightRow);
}

#[test]
fn missing_background_gate() {
    let dir = temp_dir("bg");
    let fake = Fake {
        reply: "ok".to_string(),
    };
    let places = places();
    let cards = vec![card("阿澜")];
    let spec = Spec {
        af_world_path: &dir.join("absent_af_world.json"),
        run_dir: &dir.join("run"),
        seed: 7,
        llm: &fake,
        places: &places,
        cards: &cards,
        light_obs: None,
        cfg: snapshot(false),
    };
    let err = World::new(&spec).expect_err("背景缺失被拒");
    assert_matches!(err, Error::Worldview);
}

#[test]
fn unusable_run_dir_gate() {
    let dir = temp_dir("io");
    let bg = background(&dir);
    let fake = Fake {
        reply: "ok".to_string(),
    };
    let places = places();
    let cards = vec![card("阿澜")];
    // 运行目录被一个同名文件占住 ⇒ 目录不可创建。
    let run = dir.join("run");
    fs::write(&run, "not a directory").expect("占位文件可写");
    let spec = Spec {
        af_world_path: &bg,
        run_dir: &run,
        seed: 7,
        llm: &fake,
        places: &places,
        cards: &cards,
        light_obs: None,
        cfg: snapshot(false),
    };
    let err = World::new(&spec).expect_err("运行目录不可创建被拒");
    assert_matches!(err, Error::Io);
}

#[test]
fn failed_step_leaves_no_half_built_world() {
    let dir = temp_dir("half");
    let bg = background(&dir);
    let fake = Fake {
        reply: "ok".to_string(),
    };
    let places = places();
    let cards = vec![card("阿澜")];
    let run = dir.join("run");
    let spec = Spec {
        af_world_path: &bg,
        run_dir: &run,
        seed: 7,
        llm: &fake,
        places: &places,
        cards: &cards,
        light_obs: None,
        // 天气四界非严格递增 ⇒ 第 ⑤ 步失败。
        cfg: snapshot(true),
    };
    let err = World::new(&spec).expect_err("第 ⑤ 步失败即整体失败");
    assert_matches!(err, Error::Config);
    for name in STREAM_FILES {
        assert!(
            !run.join(name).exists(),
            "失败后运行目录里不得留半截产物：{name}"
        );
    }
}

#[test]
fn missing_consistency_section_fails_closed() {
    let dir = temp_dir("consistency");
    let bg = background(&dir);
    let fake = Fake {
        reply: "ok".to_string(),
    };
    let places = places();
    let cards = vec![card("阿澜")];
    let run = dir.join("run");
    let mut cfg = snapshot(false);
    cfg.numbers.remove("consistency.digest_cap");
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
    let err = World::new(&spec).expect_err("缺 consistency 段必须拒装");
    assert_matches!(err, Error::Config);
    for name in STREAM_FILES {
        assert!(
            !run.join(name).exists(),
            "失败后运行目录里不得留半截产物：{name}"
        );
    }
}
