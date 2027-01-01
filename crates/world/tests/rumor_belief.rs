//! 谣言耳闻写入主观信念：发言者目击后转述，听众应获得低于目击置信度的非秘密信念。

#![expect(clippy::unwrap_used, reason = "测试")]

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use kernel::schema::material_pack::Persona;
use kernel::schema::port::{Ask, Pending, Reply, Request};
use world::asm::world::{Card, Spec, World};
use world::mech::config::Snapshot;

struct SilentAsk;

impl Ask for SilentAsk {
    fn ask<'a>(&'a self, _req: &'a Request) -> Pending<'a> {
        Box::pin(async move {
            Ok(Reply {
                text: "{}".to_string(),
            })
        })
    }
}

static SILENT_ASK: SilentAsk = SilentAsk;

fn tmp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("world_rumor_belief_{tag}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn world_snapshot() -> Snapshot {
    let mut values: HashMap<String, Arc<str>> = HashMap::new();
    values.insert("judge.steps.0".into(), Arc::from("classify"));
    values.insert("judge.steps.1".into(), Arc::from("cause"));
    values.insert("judge.steps.2".into(), Arc::from("consequences"));
    values.insert("judge.steps.3".into(), Arc::from("agency"));
    values.insert("schedule.next_acting.mode".into(), Arc::from("round_robin"));
    values.insert("budget.default_class".into(), Arc::from("regular"));
    values.insert("economy.ledger_sources.0".into(), Arc::from("cash"));
    for (index, name) in ["perceive", "judge", "act", "settle", "reflect"]
        .iter()
        .enumerate()
    {
        values.insert(
            format!("schedule.component_order.default.{index}"),
            Arc::from(*name),
        );
    }

    let mut numbers: HashMap<String, f64> = HashMap::new();
    for need in [
        "libido_supply",
        "narcissistic_supply",
        "safety",
        "superego_pressure",
    ] {
        numbers.insert(format!("agents.needs_baseline.{need}"), 0.8);
        numbers.insert(format!("agents.decay_per_hour.{need}"), 0.0);
        numbers.insert(format!("agents.threshold.{need}"), 0.2);
    }
    for (k, v) in [
        ("agents.goal_cap", 3.0),
        ("agents.anxiety_max", 1.0),
        ("agents.aggression_max", 1.0),
        ("agents.upkeep_safety_drop", 0.1),
        ("agents.upkeep_aggression_bump", 0.1),
        ("weather.period", 24.0),
        ("weather.speed", 1.0),
        ("weather.peak", 0.0),
        ("weather.indoor_factor", 0.2),
        ("weather.dose_rate", 0.0),
        ("weather.dose_decay", 0.0),
        ("weather.band_w", 4.0),
        ("weather.tier_bounds.0", 0.1),
        ("weather.tier_bounds.1", 0.3),
        ("weather.tier_bounds.2", 0.6),
        ("weather.tier_bounds.3", 0.9),
        ("weather.canvas_cap", 100.0),
        ("judge.votes_high", 1.0),
        ("judge.drive_delta_limit", 5.0),
        ("schedule.next_acting.llm_select_threshold", 0.5),
        ("budget.tiers.regular.max_calls", 4.0),
        ("budget.tiers.reaction.max_calls", 4.0),
        ("budget.tiers.boost.max_calls", 4.0),
        ("budget.tiers.director.max_calls", 4.0),
        ("budget.tiers.attendee.max_calls", 4.0),
        ("economy.evidence_threshold", 2.0),
        ("economy.attention_cost", 3.0),
        ("economy.boost_per_round", 1.0),
        ("economy.boost_max_stock", 5.0),
        ("economy.deposit_rate", 0.0),
        ("economy.loan_rate", 0.0),
        ("economy.reputation_decay", 0.0),
        ("economy.reputation_min", -1.0),
        ("economy.reputation_max", 1.0),
        ("economy.pitch_reward", 0.0),
        ("economy.pitch_period_rounds", 0.0),
        ("economy.steal_hostility_threshold", 0.5),
        ("economy.consume_per_agent", 0.0),
        ("economy.upkeep_fee", 0.0),
        ("economy.overdue_rep_penalty", 0.1),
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
        numbers.insert(k.into(), v);
    }

    let mut flags: HashMap<String, bool> = HashMap::new();
    flags.insert("weather.enabled".into(), false);
    flags.insert("judge.votes_high_enabled".into(), false);
    flags.insert("economy.pitch_vote_enabled".into(), false);

    Snapshot {
        values,
        numbers,
        flags,
    }
}

fn persona(name: &str) -> Persona {
    Persona {
        freud_id: name.to_string(),
        freud_core_conflict: "冲突".to_string(),
        freud_defenses: vec!["否认".to_string()],
        jung_archetype: "旅人".to_string(),
        jung_individuation_stage: "启程".to_string(),
        consistency_rules: vec!["守约".to_string()],
        freud_superego: None,
        jung_shadow: None,
    }
}

fn mk_world(run_dir: &Path, places: &[String], cards: &[Card]) -> World {
    let af_world = run_dir.join("af_world.yaml");
    fs::write(
        &af_world,
        "{\"version\":1,\"producer\":\"world_asm.test\",\"world_class\":{\"era\":\"架空\"},\"world_rules\":[],\"world_baseline\":{},\"world_chain\":\"\"}",
    )
    .unwrap();
    let spec = Spec {
        af_world_path: &af_world,
        run_dir,
        seed: 11,
        llm: &SILENT_ASK,
        places,
        cards,
        light_obs: None,
        cfg: world_snapshot(),
    };
    World::new(&spec).unwrap()
}

fn cleanup(dir: &Path) {
    let _ = fs::remove_dir_all(world::asm::world::snapshot_dir(dir));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn listener_gains_heard_belief_below_eyewitness_confidence() {
    let dir = tmp_dir("heard-belief");
    let places = vec!["集市".to_string()];
    let cards = vec![
        Card {
            name: "甲".to_string(),
            persona: persona("甲"),
            location: Some("集市".to_string()),
        },
        Card {
            name: "乙".to_string(),
            persona: persona("乙"),
            location: None,
        },
    ];
    let mut world = mk_world(&dir, &places, &cards);
    let event_text = "集市发现新井";
    world.inject_director_event("甲", event_text, &[]).unwrap();

    let speaker_beliefs = world.beliefs_of("甲");
    assert!(
        speaker_beliefs.iter().any(|b| {
            b.get("claim").and_then(serde_json::Value::as_str) == Some(event_text)
                && b.get("source").and_then(serde_json::Value::as_str) == Some("见证")
                && b.get("confidence")
                    .and_then(serde_json::Value::as_f64)
                    .is_some_and(|c| (c - 0.9).abs() < 1e-6)
        }),
        "发言者应先目击并写入 0.9 见证信念：{speaker_beliefs:?}"
    );
    let beliefs_before = world.beliefs_of("乙");
    assert!(
        beliefs_before.is_empty(),
        "未在场听众目击前不应已有该事件信念：{beliefs_before:?}"
    );

    let n = world.propagate_rumor("甲", &["乙".to_string()], 5);
    assert_eq!(n, 1, "发言者应把目击事件转述给听众");

    let listener_beliefs = world.beliefs_of("乙");
    assert!(
        listener_beliefs.iter().any(|b| {
            b.get("claim").and_then(serde_json::Value::as_str) == Some(event_text)
                && b.get("secret").and_then(serde_json::Value::as_bool) == Some(false)
                && b.get("source").and_then(serde_json::Value::as_str) == Some("耳闻")
                && b.get("confidence")
                    .and_then(serde_json::Value::as_f64)
                    .is_some_and(|c| c < 0.9)
        }),
        "听众耳闻后应写入与事件文本匹配、置信度低于目击 0.9 的非秘密信念：{listener_beliefs:?}"
    );

    cleanup(&dir);
}
