//! ActorBrief / 目击信念 / 派系立场接线回归：
//! - `actor_brief` 带上已创建物品与已记录信念
//! - 非零 `faction_stance` 进入社交信任更新
//! - `record_witnesses`（经导演事件）为同场目击者写入信念

#![expect(clippy::unwrap_used, reason = "测试")]

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use kernel::schema::consts::Model;
use kernel::schema::material_pack::Persona;
use kernel::schema::model::Class;
use kernel::schema::port::{Ask, Pending, Reply, Request};
use world::asm::engine::run_round;
use world::asm::turn::{Kind, Plan};
use world::asm::world::{Card, Spec, World};
use world::mech::config::Snapshot;

struct WinAsk;

impl Ask for WinAsk {
    fn ask<'a>(&'a self, req: &'a Request) -> Pending<'a> {
        let text = match req.kind {
            Model::JudgeClassify => {
                r#"{"result":"成","why":"顺","defense":"","drive_delta":{},"superego_violation":false,"confidence":0.8,"evidence":[]}"#
                    .to_string()
            }
            Model::JudgeCause => r#"{"cause":"顺"}"#.to_string(),
            Model::JudgeConsequences => r#"{"items":["一","二","三"]}"#.to_string(),
            Model::JudgeAgency => r#"{"answers":{"乙":"Yes"}}"#.to_string(),
            _ => "{}".to_string(),
        };
        Box::pin(async move { Ok(Reply { text }) })
    }
}

static WIN_ASK: WinAsk = WinAsk;

fn tmp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("world_brief_wire_{tag}_{}", std::process::id()));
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
        llm: &WIN_ASK,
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
fn actor_brief_includes_created_item_and_recorded_belief() {
    let dir = tmp_dir("brief-item-belief");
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
            location: Some("集市".to_string()),
        },
    ];
    let mut world = mk_world(&dir, &places, &cards);
    world
        .create_item(
            "seal_01",
            "青铜印章",
            Some("甲"),
            Some("集市"),
            false,
            &["信物".to_string()],
        )
        .unwrap();
    world
        .record_belief("甲", "集市", "井水可饮", 0.8, "自知", false)
        .unwrap();
    world.set_agent_faction("甲", "商帮");
    world.set_agent_faction("乙", "暗盟");
    world.set_faction_stance("商帮", "暗盟", 0.5).unwrap();

    let brief = world.actor_brief("甲");
    assert!(
        brief
            .items
            .iter()
            .any(|item| { item.get("id").and_then(serde_json::Value::as_str) == Some("seal_01") }),
        "actor_brief 应包含已创建物品：{:?}",
        brief.items
    );
    assert!(
        brief.beliefs.iter().any(|b| {
            b.get("claim").and_then(serde_json::Value::as_str) == Some("井水可饮")
        }),
        "actor_brief 应包含已记录信念：{:?}",
        brief.beliefs
    );
    assert_eq!(brief.faction_stances.get("暗盟").copied(), Some(0.5));
    assert!(world.actor_brief("乙").items.is_empty());

    cleanup(&dir);
}

#[test]
fn social_trust_uses_nonzero_faction_stance() {
    let dir = tmp_dir("stance-trust");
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
            location: Some("集市".to_string()),
        },
    ];
    let mut world = mk_world(&dir, &places, &cards);
    world.set_agent_faction("甲", "商帮");
    world.set_agent_faction("乙", "暗盟");
    world.set_faction_stance("商帮", "暗盟", 1.0).unwrap();

    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let _ = runtime
        .block_on(run_round(
            &mut world,
            &Plan::new("甲", Kind::Act, "协助乙", vec!["乙".to_string()], None),
            Some(Class::Regular),
            &WIN_ASK,
        ))
        .unwrap();

    // 胜判 +0.05，立场 +1.0 ⇒ 加成 +0.03，合计 +0.08。
    // 旧口径只看阵营是否相同：异阵营 -0.02，合计 +0.03。
    let trust = world.agent_trust("乙", "甲");
    assert!(
        (trust - 0.08).abs() < 1e-6,
        "非零派系立场应按 stance*0.03 修正信任，实得 {trust}"
    );

    cleanup(&dir);
}

#[test]
fn record_witnesses_writes_belief_for_colocated_witness() {
    let dir = tmp_dir("witness-belief");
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
            location: Some("集市".to_string()),
        },
    ];
    let mut world = mk_world(&dir, &places, &cards);
    world
        .inject_director_event("甲", "告示贴上城门", &[])
        .unwrap();

    let beliefs_b = world.beliefs_of("乙");
    assert!(
        beliefs_b.iter().any(|b| {
            b.get("claim").and_then(serde_json::Value::as_str) == Some("告示贴上城门")
                && b.get("source").and_then(serde_json::Value::as_str) == Some("见证")
                && b.get("secret").and_then(serde_json::Value::as_bool) == Some(false)
        }),
        "同场目击者应写入见证信念：{beliefs_b:?}"
    );
    let brief_b = world.actor_brief("乙");
    assert!(
        brief_b.beliefs.iter().any(|b| {
            b.get("claim").and_then(serde_json::Value::as_str) == Some("告示贴上城门")
        }),
        "目击者 brief 应带上见证信念：{:?}",
        brief_b.beliefs
    );

    cleanup(&dir);
}
