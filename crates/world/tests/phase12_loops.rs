//! Phase 1+2 Batch 1 零 LLM 闭环回归测试：
//! - 经济断粮/欠费压力与逾期债务惩罚（`status=overdue` + 降声誉/信任 + 唤醒债权人 Reaction）
//! - 天气暴露剂量（`exposure_dose` 累积 + 超阈扣 `safety`）与强沙尘暴跨格视距折减
//! - `build_space_with_places` 注册 `place_cells`（激活 `consistency` 事实核查）
//! - `Reaction` 连发防饿死（`MAX_CONSECUTIVE_REACTIONS = 3` 让位给定时队列/主轮转）
//! - `ActorBrief` 全状态认知/身体/社交投影（且保持 `Perception` 原有字段兼容）
//! - `set_agent_persona` + `clock_snapshot`/`restore_clock` + `day()`
//! - `judge::Ctx::env`（`EnvCtx`）注入判定请求 `user` 文本

#![expect(clippy::unwrap_used, reason = "测试")]

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use kernel::engine::schedule::Config as ScheduleConfig;
use kernel::schema::consts::Model;
use kernel::schema::material_pack::Persona;
use kernel::schema::model::{Class, Digest, Why as ModelWhy};
use kernel::schema::port::{Ask, Cancel, Pending, Reply, Request};
use world::asm::engine::run_round;
use world::asm::turn::{Kind, Plan};
use world::asm::world::{Card, Spec, World};
use world::mech::config::Snapshot;
use world::mech::judge::{Ctx as JudgeCtx, EnvCtx, Judge, Plan as JudgePlan, State as VoteState};

struct CapturingAsk {
    users: Mutex<Vec<String>>,
}

impl CapturingAsk {
    fn new() -> Self {
        Self {
            users: Mutex::new(Vec::new()),
        }
    }

    fn captured(&self) -> Vec<String> {
        self.users.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }
}

impl Ask for CapturingAsk {
    fn ask<'a>(&'a self, req: &'a Request) -> Pending<'a> {
        self.users
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push(req.user.clone());
        let text = match req.kind {
            Model::JudgeClassify => {
                r#"{"result":"成","why":"顺","defense":"","drive_delta":{},"superego_violation":false,"confidence":0.8,"evidence":[]}"#
                    .to_string()
            }
            Model::JudgeCause => r#"{"cause":"因果"}"#.to_string(),
            Model::JudgeConsequences => r#"{"items":["一","二","三"]}"#.to_string(),
            Model::JudgeAgency => r#"{"answers":{}}"#.to_string(),
            _ => "{}".to_string(),
        };
        Box::pin(async move { Ok(Reply { text }) })
    }
}

static FAKE_ASK: CapturingAsk = CapturingAsk {
    users: Mutex::new(Vec::new()),
};

fn tmp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("world_p12_{tag}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn world_snapshot(consume: f64, upkeep: f64, forced_weather: Option<f64>) -> Snapshot {
    let mut values: HashMap<String, Arc<str>> = HashMap::new();
    values.insert("judge.steps.0".into(), Arc::from("classify"));
    values.insert("judge.steps.1".into(), Arc::from("cause"));
    values.insert("judge.steps.2".into(), Arc::from("consequences"));
    values.insert("judge.steps.3".into(), Arc::from("agency"));
    values.insert("schedule.next_acting.mode".into(), Arc::from("round_robin"));
    values.insert("budget.default_class".into(), Arc::from("regular"));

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
        ("weather.peak", 1.0),
        ("weather.indoor_factor", 0.2),
        ("weather.dose_rate", 0.5),
        ("weather.dose_decay", 0.1),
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
        ("economy.consume_per_agent", consume),
        ("economy.upkeep_fee", upkeep),
        ("economy.overdue_rep_penalty", 0.12),
        ("consistency.conf.时间线", 0.8),
        ("consistency.conf.事实", 0.8),
        ("consistency.conf.世界观", 0.8),
        ("consistency.conf.人物", 0.8),
        ("consistency.period_words.清晨.lo", 5.0),
        ("consistency.period_words.清晨.hi", 8.0),
        ("consistency.period_words.上午.lo", 8.0),
        ("consistency.period_words.上午.hi", 12.0),
        ("consistency.period_words.中午.lo", 12.0),
        ("consistency.period_words.中午.hi", 14.0),
        ("consistency.period_words.下午.lo", 14.0),
        ("consistency.period_words.下午.hi", 18.0),
        ("consistency.period_words.傍晚.lo", 18.0),
        ("consistency.period_words.傍晚.hi", 20.0),
        ("consistency.period_words.夜晚.lo", 20.0),
        ("consistency.period_words.夜晚.hi", 23.0),
        ("consistency.period_words.深夜.lo", 23.0),
        ("consistency.period_words.深夜.hi", 5.0),
        ("consistency.digest_cap", 200.0),
    ] {
        numbers.insert(k.into(), v);
    }
    if let Some(level) = forced_weather {
        numbers.insert("weather.forced_level".into(), level);
    }

    let mut flags: HashMap<String, bool> = HashMap::new();
    flags.insert("weather.enabled".into(), true);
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
        consistency_rules: vec!["绝不说谎".to_string()],
        freud_superego: None,
        jung_shadow: None,
    }
}

fn mk_world(run_dir: &Path, places: &[String], cards: &[Card], cfg: Snapshot) -> World {
    let af_world = run_dir.join("af_world.yaml");
    fs::write(&af_world, "version: 1\n").unwrap();
    let spec = Spec {
        af_world_path: &af_world,
        run_dir,
        seed: 7,
        llm: &FAKE_ASK,
        places,
        cards,
        light_obs: None,
        cfg,
    };
    World::new(&spec).unwrap()
}

fn rt() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap()
}

#[test]
fn deficit_pressure_and_overdue_debt_penalties_fire() {
    let dir = tmp_dir("deficit-overdue");
    let places = vec!["集市".to_string(), "酒馆".to_string()];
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
    let mut world = mk_world(&dir, &places, &cards, world_snapshot(2.0, 5.0, Some(0.0)));
    // 注入少量现金使甲进入 economy 结算名单，但不足以支付口粮(2)与维持费(5)。
    world.credit_opening_assets("甲", 1, 0, 0).unwrap();
    world.record_debt("甲", "乙", "钱", 10);
    let safety_before = *world.actor_brief("甲").needs.get("safety").unwrap();

    let runtime = rt();
    let mut trust_before_overdue = 0.0;
    for round in 0..7 {
        if round == 6 {
            trust_before_overdue = world.agent_trust("乙", "甲");
        }
        let p = Plan::new("甲", Kind::Act, "筹钱", Vec::new(), None);
        let _ = runtime
            .block_on(run_round(&mut world, &p, Some(Class::Regular), &FAKE_ASK))
            .unwrap();
    }

    let brief = world.actor_brief("甲");
    let safety_after = *brief.needs.get("safety").unwrap();
    assert!(
        safety_after < safety_before,
        "断粮应扣减 safety：{safety_before} -> {safety_after}"
    );
    assert!(
        brief.debts.iter().any(|d| {
            d.get("creditor").and_then(serde_json::Value::as_str) == Some("world")
                && d.get("due_turn")
                    .and_then(serde_json::Value::as_i64)
                    .is_some()
        }),
        "欠维持费应自动记带 due_turn 的债务：{:?}",
        brief.debts
    );
    assert!(
        brief.debts.iter().any(|d| {
            d.get("creditor").and_then(serde_json::Value::as_str) == Some("乙")
                && d.get("status").and_then(serde_json::Value::as_str) == Some("overdue")
        }),
        "超过 6 回合后对乙的债务应转为 overdue：{:?}",
        brief.debts
    );
    let trust_after_overdue = world.agent_trust("乙", "甲");
    assert!(
        trust_after_overdue < trust_before_overdue,
        "逾期应降低债权人乙对甲的信任度：{trust_before_overdue} -> {trust_after_overdue}"
    );

    let _ = fs::remove_dir_all(world::asm::world::snapshot_dir(&dir));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn weather_exposure_dose_and_storm_sight_reduction() {
    let dir = tmp_dir("weather-exposure");
    let places = (0..6).map(|i| format!("地点{i}")).collect::<Vec<_>>();
    let cards = vec![
        Card {
            name: "甲".to_string(),
            persona: persona("甲"),
            location: Some("地点0".to_string()),
        },
        Card {
            name: "乙".to_string(),
            persona: persona("乙"),
            location: Some("地点4".to_string()),
        },
    ];
    let mut world = mk_world(&dir, &places, &cards, world_snapshot(0.0, 0.0, Some(1.0)));
    let safety_before = *world.actor_brief("甲").needs.get("safety").unwrap();

    let runtime = rt();
    let p = Plan::new("甲", Kind::Act, "顶风前行", Vec::new(), None);
    let summary = runtime
        .block_on(run_round(&mut world, &p, Some(Class::Regular), &FAKE_ASK))
        .unwrap();

    let dose = world.agent_exposure_dose("甲");
    assert!(dose >= 1.0, "强风暴下室外暴露剂量应 >= 1.0，实得 {dose}");
    let safety_after = *world.actor_brief("甲").needs.get("safety").unwrap();
    assert!(
        safety_after < safety_before,
        "暴露剂量超阈应扣减 safety：{safety_before} -> {safety_after}"
    );
    assert!(
        !summary.settle_notes.contains("witnesses="),
        "强风暴下距离 4 格的乙不应目击甲，实得 {}",
        summary.settle_notes
    );
    assert!(world.last_turn_metrics().exposure_penalties > 0);

    let _ = fs::remove_dir_all(world::asm::world::snapshot_dir(&dir));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn reaction_anti_starvation_yields_to_queue_and_ring() {
    let dir = tmp_dir("reaction-fair");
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
    let mut world = mk_world(&dir, &places, &cards, world_snapshot(0.0, 0.0, Some(0.0)));
    world.advance_to(0.0).unwrap();
    world.schedule_event(0.0, 901).unwrap();
    for eid in 1..=5 {
        world.enqueue_reaction("甲", eid);
    }

    let c1 = world.next_scheduled_turn().unwrap();
    let c2 = world.next_scheduled_turn().unwrap();
    let c3 = world.next_scheduled_turn().unwrap();
    let c4 = world.next_scheduled_turn().unwrap();
    assert_eq!(c1.1, Class::Reaction);
    assert_eq!(c2.1, Class::Reaction);
    assert_eq!(c3.1, Class::Reaction);
    assert_eq!(
        c4.1,
        Class::Director,
        "连发 3 次 Reaction 后必须让位给定时事件"
    );
    assert_eq!(c4.2, Some(901));

    let _ = fs::remove_dir_all(world::asm::world::snapshot_dir(&dir));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn actor_brief_persona_clock_restore_and_place_cells_fact_check() {
    let dir = tmp_dir("brief-clock-fact");
    let places = vec!["集市".to_string(), "酒馆".to_string()];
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
        Card {
            name: "丙".to_string(),
            persona: persona("丙"),
            location: Some("酒馆".to_string()),
        },
    ];
    let mut world = mk_world(&dir, &places, &cards, world_snapshot(0.0, 0.0, Some(0.0)));
    world.credit_opening_assets("甲", 20, 4, 1).unwrap();
    world.set_agent_faction("甲", "商帮");
    world.record_debt("甲", "丙", "钱", 3);

    let brief = world.actor_brief("甲");
    assert_eq!(brief.faction.as_deref(), Some("商帮"));
    assert_eq!(brief.co_located_agents, vec!["乙".to_string()]);
    assert_eq!(brief.other_agents.len(), 2);
    assert_eq!(brief.balances.get("钱"), Some(&20));
    assert_eq!(brief.balances.get("粮食"), Some(&4));
    assert_eq!(brief.balances.get("物料"), Some(&1));
    assert_eq!(brief.debts.len(), 1);
    assert_eq!(brief.day, world.day());
    assert_eq!(brief.turn, world.turn());
    assert!(brief.trust_map.contains_key("乙"));

    // Persona 写读 + consistency_rules 同步
    let new_persona = serde_json::json!({
        "archetype": "智者",
        "consistency_rules": ["绝不偷盗"]
    });
    world.set_agent_persona("甲", &new_persona).unwrap();
    assert_eq!(world.agent_persona("甲"), Some(new_persona));

    // 时钟快照与原位恢复
    world.advance_to(8.0).unwrap();
    let snap = world.clock_snapshot();
    world.advance(Some(5.0)).unwrap();
    assert_ne!(world.clock_snapshot(), snap);
    world.restore_clock(snap.0, snap.1, snap.2).unwrap();
    assert_eq!(world.clock_snapshot(), snap);

    // `place_cells` 注册生效：甲实际在集市，声称“我在酒馆”应触发 `Fact` 一致性发现。
    let runtime = rt();
    let bad_fact_plan = Plan::new("甲", Kind::Speech, "我在酒馆喝酒", Vec::new(), None);
    let summary = runtime
        .block_on(run_round(
            &mut world,
            &bad_fact_plan,
            Some(Class::Regular),
            &FAKE_ASK,
        ))
        .unwrap();
    assert!(
        summary
            .findings
            .iter()
            .any(|f| f.category.as_str() == "事实"),
        "build_space_with_places 注册 place_cells 后应能抓出地点谎言，实得 {:?}",
        summary.findings
    );

    // take_turn_metrics 读取并清零
    let _ = world.move_agent("甲", "酒馆").unwrap();
    let m1 = world.take_turn_metrics();
    assert!(m1.moved);
    let m2 = world.take_turn_metrics();
    assert!(!m2.moved);

    let _ = fs::remove_dir_all(world::asm::world::snapshot_dir(&dir));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn judge_env_ctx_is_rendered_into_request_user() {
    let cfg = world_snapshot(0.0, 0.0, Some(0.8));
    let schedule = ScheduleConfig {
        component_order_default: Vec::new(),
        component_order_per_class: HashMap::new(),
        budget_tiers: HashMap::from([(Class::Regular, 4)]),
        na_mode: ModelWhy::NotApplicable,
    };
    let env = EnvCtx {
        location: Some("沙海驿站".to_string()),
        weather_text: Some("沙尘暴".to_string()),
        ambient_light: Some(0.08),
        rules: vec!["禁止深夜外出".to_string()],
        needs: BTreeMap::from([("safety".to_string(), 0.15)]),
        exposure_dose: Some(1.4),
        debts_count: 2,
    };
    let ctx = JudgeCtx {
        time: Some(22.0),
        reputation: 0.2,
        digest: Digest::of_text("d"),
        cfg: &cfg,
        schedule: &schedule,
        cancel: Cancel::new(),
        class: Class::Regular,
        env: Some(env),
    };
    let plan = JudgePlan {
        who: "甲".to_string(),
        kind: "act",
        action: "摸黑出门".to_string(),
        others: Vec::new(),
    };
    let ask = CapturingAsk::new();
    let ticket = rt().block_on(Judge.vote(&ctx, &plan, &ask, 0)).unwrap();
    assert_eq!(ticket.state, VoteState::Ok);
    let users = ask.captured();
    assert!(!users.is_empty());
    let u = &users[0];
    for needle in [
        "沙海驿站",
        "沙尘暴",
        "0.08",
        "禁止深夜外出",
        "1.40",
        "2 条",
        "safety=0.15",
    ] {
        assert!(u.contains(needle), "judge user 文本缺 `{needle}`：{u}");
    }
}

#[test]
fn cross_midnight_schedule_queue_persists_across_checkpoint() {
    let dir = tmp_dir("cross-midnight-q");
    let places = vec!["集市".to_string()];
    let cards = vec![Card {
        name: "甲".to_string(),
        persona: persona("甲"),
        location: Some("集市".to_string()),
    }];
    let mut world = mk_world(&dir, &places, &cards, world_snapshot(0.0, 0.0, Some(0.0)));
    world.advance_to(23.0).unwrap();
    assert_eq!(world.clock_snapshot(), (0, Some(23.0), 0));
    world.schedule_event_at(1, 2.0, 777).unwrap();
    let before = world.next_scheduled_turn().unwrap();
    assert_eq!(
        before.1,
        Class::Regular,
        "day=0 hour=23.0 时不得提前触发 day=1 hour=2.0 事件"
    );

    world.save_checkpoint(0).unwrap();
    drop(world);

    let mut resumed = rt()
        .block_on(world::asm::engine::resume(&dir, &FAKE_ASK))
        .unwrap();
    assert_eq!(resumed.clock_snapshot(), (0, Some(23.0), 0));
    assert_eq!(resumed.next_scheduled_turn().unwrap().1, Class::Regular);
    resumed.advance(Some(3.0)).unwrap();
    assert_eq!(resumed.clock_snapshot(), (1, Some(2.0), 0));
    let due = resumed.next_scheduled_turn().unwrap();
    assert_eq!(
        due.1,
        Class::Director,
        "跨午夜抵达 day=1 hour=2.0 应触发预约事件"
    );
    assert_eq!(due.2, Some(777));

    let _ = fs::remove_dir_all(world::asm::world::snapshot_dir(&dir));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn settle_state_batch_commit_persists_all_fields_and_prune_checkpoints() {
    let dir = tmp_dir("batch-prune");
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
    let mut world = mk_world(&dir, &places, &cards, world_snapshot(2.0, 5.0, Some(1.0)));
    world.credit_opening_assets("甲", 1, 0, 0).unwrap();
    world.advance_to(8.0).unwrap();
    let runtime = rt();
    let s1 = runtime
        .block_on(run_round(
            &mut world,
            &Plan::new("甲", Kind::Speech, "通知大家", Vec::new(), None),
            Some(Class::Regular),
            &FAKE_ASK,
        ))
        .unwrap();
    // 校验批次提交后 `state.json` 完整包含 settle 各子模块写入的键。
    let state_json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(dir.join("state.json")).unwrap()).unwrap();
    let entries = state_json["entries"].as_object().unwrap();
    for key in [
        "clock",
        "agent/甲/reputation",
        "rel/乙/甲/trust",
        "agent/甲/exposure_dose",
        "agent/甲/debts",
        "agent/乙/seen_eids",
    ] {
        assert!(
            entries.contains_key(key),
            "批提交后 state.json 缺键 `{key}`"
        );
    }

    world.save_checkpoint(s1.turn).unwrap();
    let s2 = runtime
        .block_on(run_round(
            &mut world,
            &Plan::new("甲", Kind::Act, "继续", Vec::new(), None),
            Some(Class::Regular),
            &FAKE_ASK,
        ))
        .unwrap();
    world.save_checkpoint(s2.turn).unwrap();
    let s3 = runtime
        .block_on(run_round(
            &mut world,
            &Plan::new("甲", Kind::Act, "收尾", Vec::new(), None),
            Some(Class::Regular),
            &FAKE_ASK,
        ))
        .unwrap();
    world.save_checkpoint(s3.turn).unwrap();
    let pruned = world.prune_checkpoints(1).unwrap();
    assert!(pruned >= 2, "应裁剪掉至少 2 份旧快照，实得 {pruned}");
    drop(world);
    let resumed = runtime
        .block_on(world::asm::engine::resume(&dir, &FAKE_ASK))
        .unwrap();
    assert_eq!(resumed.turn(), s3.turn);

    let _ = fs::remove_dir_all(world::asm::world::snapshot_dir(&dir));
    let _ = fs::remove_dir_all(&dir);
}
