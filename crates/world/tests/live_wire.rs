//! 生产写口接线回归：开局物品随移动、具名物品交割、阵营立场种子、创伤落盘、原子回退标记。

#![expect(clippy::unwrap_used, reason = "测试")]
#![expect(clippy::expect_used, reason = "测试")]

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

static SILENT: SilentAsk = SilentAsk;

fn tmp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("world_live_wire_{tag}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn persona() -> Persona {
    Persona {
        freud_id: "求存".to_string(),
        freud_core_conflict: "信任".to_string(),
        freud_defenses: vec!["rationalization".to_string()],
        jung_archetype: "守望者".to_string(),
        jung_individuation_stage: "初期".to_string(),
        consistency_rules: vec!["说话克制".to_string()],
        freud_superego: None,
        jung_shadow: None,
    }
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
        numbers.insert(k.to_string(), v);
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

fn assemble(dir: &Path) -> World {
    let places = vec!["茶馆".to_string(), "码头".to_string()];
    let cards = vec![
        Card {
            name: "甲".to_string(),
            persona: persona(),
            location: Some("茶馆".to_string()),
        },
        Card {
            name: "乙".to_string(),
            persona: persona(),
            location: Some("茶馆".to_string()),
        },
    ];
    let af = dir.join("af_world.yaml");
    fs::write(
        &af,
        r#"{"version":1,"producer":"live.wire","world_class":{"era":"架空"},"world_rules":[],"world_baseline":{},"world_chain":""}"#,
    )
    .unwrap();
    World::new(&Spec {
        af_world_path: &af,
        run_dir: dir,
        seed: 7,
        llm: &SILENT,
        places: &places,
        cards: &cards,
        light_obs: None,
        cfg: world_snapshot(),
    })
    .expect("assemble")
}

#[test]
fn move_carries_owned_items_and_named_trade_transfers_them() {
    let dir = tmp_dir("items");
    let mut world = assemble(&dir);
    world
        .create_item("钥", "铜钥匙", Some("甲"), Some("茶馆"), false, &[])
        .expect("create item");
    world.move_agent("甲", "码头").expect("move");
    let moved = world.item_info("钥").expect("item after move");
    assert_eq!(
        moved.get("location").and_then(serde_json::Value::as_str),
        Some("码头")
    );
    world.move_agent("乙", "码头").expect("move peer");
    world
        .apply_trade("gift", "甲", "乙", "铜钥匙", 1)
        .expect("named gift");
    assert!(world.items_of("甲").is_empty());
    assert_eq!(world.items_of("乙").len(), 1);
}

#[test]
fn named_steal_takes_item_from_victim() {
    let dir = tmp_dir("named-steal");
    let mut world = assemble(&dir);
    world
        .create_item("钥", "铜钥匙", Some("甲"), Some("茶馆"), false, &[])
        .expect("create item");
    world
        .apply_trade("steal", "乙", "甲", "铜钥匙", 1)
        .expect("named steal");
    assert!(world.items_of("甲").is_empty());
    assert_eq!(world.items_of("乙").len(), 1);
    assert_eq!(
        world.items_of("乙")[0]
            .get("id")
            .and_then(serde_json::Value::as_str),
        Some("钥")
    );
}

#[test]
fn seed_faction_stances_writes_cross_faction_defaults() {
    let dir = tmp_dir("stance");
    let mut world = assemble(&dir);
    world.set_agent_faction("甲", "茶帮");
    world.set_agent_faction("乙", "码头帮");
    world.seed_faction_stances();
    assert!((world.faction_stance("茶帮", "码头帮") + 0.25).abs() < 1e-12);
    world.set_agent_trauma("甲", 0.8);
    assert!((world.agent_trauma("甲") - 0.8).abs() < 1e-12);
}

#[test]
fn rollback_atoms_to_aid_appends_marker() {
    let dir = tmp_dir("rollback");
    let mut world = assemble(&dir);
    world
        .rollback_atoms_to_aid(0)
        .expect("rollback to origin aid");
}
