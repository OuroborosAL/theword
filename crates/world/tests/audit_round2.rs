//! Round 2 审计回归测试：覆盖账本回放符号/幂等键、溢出预检、turn=0 守恒、
//! `location`+`cell` 双写、旁观者信任方向、记忆亲历优先、定时队列断点往返、
//! 续跑成本基线恢复与判定边界校验。

#![expect(clippy::unwrap_used, reason = "测试")]

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use kernel::engine::schedule::Config as ScheduleConfig;
use kernel::schema::consts::{Axis, Model};
use kernel::schema::material_pack::Persona;
use kernel::schema::model::{Class, Digest, Event, When, Why as ModelWhy};
use kernel::schema::port::{Ask, Cancel, Pending, Reply, Request};
use kernel::store::eventlog::Log;
use world::asm::engine::{resume, run_round};
use world::asm::turn::{Kind, Plan};
use world::asm::world::{Card, Spec, World};
use world::mech::audit::Audit;
use world::mech::config::{self, Snapshot};
use world::mech::economy::{Deps, Economy};
use world::mech::judge::{Ctx as JudgeCtx, Judge, Plan as JudgePlan, State as VoteState};
use world::mech::{Error as MechError, Reconcile, Trade};

#[path = "mech_common/mod.rs"]
mod common;

struct Fake;

impl Ask for Fake {
    fn ask<'a>(&'a self, req: &'a Request) -> Pending<'a> {
        let text = match req.kind {
            Model::JudgeClassify => {
                r#"{"result":"成","why":"顺","defense":"","drive_delta":{},"superego_violation":true,"confidence":0.8,"evidence":[]}"#
                    .to_string()
            }
            Model::JudgeCause => r#"{"cause":"因果"}"#.to_string(),
            Model::JudgeConsequences => r#"{"items":["一","二","三"]}"#.to_string(),
            Model::JudgeAgency => r#"{"answers":{"乙":"Yes"}}"#.to_string(),
            _ => "{}".to_string(),
        };
        Box::pin(async move { Ok(Reply { text }) })
    }
}

static FAKE: Fake = Fake;

fn tmp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("world_r2_{tag}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn eco_cfg() -> config::Economy {
    config::Economy {
        evidence_threshold: 2.0,
        attention_cost: 3.0,
        boost_per_round: 1.0,
        boost_max_stock: 5.0,
        deposit_rate: 0.0,
        loan_rate: 0.0,
        ledger_sources: Vec::new(),
        reputation_decay: 0.0,
        reputation_min: -1.0,
        reputation_max: 1.0,
        pitch_reward: 0.0,
        pitch_period_rounds: 0.0,
        pitch_vote_enabled: false,
        steal_hostility_threshold: 0.5,
        consume_per_agent: 0.0,
        upkeep_fee: 0.0,
        overdue_rep_penalty: 0.0,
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

    let mut numbers: HashMap<String, f64> = HashMap::new();
    for need in [
        "libido_supply",
        "narcissistic_supply",
        "safety",
        "superego_pressure",
    ] {
        numbers.insert(format!("agents.needs_baseline.{need}"), 0.8);
        numbers.insert(format!("agents.decay_per_hour.{need}"), 0.01);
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
        ("weather.peak", 0.5),
        ("weather.indoor_factor", 0.2),
        ("weather.dose_rate", 0.05),
        ("weather.dose_decay", 0.01),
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
        ("economy.overdue_rep_penalty", 0.0),
    ] {
        numbers.insert(k.into(), v);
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
        consistency_rules: vec!["守约".to_string()],
        freud_superego: None,
        jung_shadow: None,
    }
}

fn mk_world(run_dir: &Path, places: &[String], cards: &[Card]) -> World {
    let af_world = run_dir.join("af_world.yaml");
    fs::write(&af_world, "version: 1\n").unwrap();
    let spec = Spec {
        af_world_path: &af_world,
        run_dir,
        seed: 42,
        llm: &FAKE,
        places,
        cards,
        light_obs: None,
        cfg: world_snapshot(),
    };
    World::new(&spec).unwrap()
}

fn rt() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap()
}

/// W-01 + W-02：`Borrow` 与 `RepayLoan` 回放符号一致，且幂等键 `keys` 同步重建。
#[test]
fn borrow_and_repay_loan_replay_preserves_signs_and_keys() {
    let mut fx = common::Fixture::open("r2-borrow-replay").unwrap();
    let mut sink = kernel::schema::port::Ledger::new();
    let mut econ = Economy::new(eco_cfg());
    let when1 = When {
        turn: 1,
        hour: Some(8.0),
        tick: 0,
        day: Some(0),
    };
    {
        let mut deps = Deps {
            sink: &mut sink,
            store: &mut fx.store,
            economy: &mut econ,
            space: None,
            worldview: None,
        };
        deps.transact("borrow", "bank:甲", "甲", "钱", 100, &when1)
            .unwrap();
        deps.transact("repay_loan", "甲", "bank:甲", "钱", 40, &when1)
            .unwrap();
    }
    let (events, _) = fx.store.events_mut().scan_lenient();
    let ledger_events: Vec<Event> = events
        .into_iter()
        .filter(|e| e.kind == Axis::Ledger.as_str())
        .collect();
    assert_eq!(ledger_events.len(), 2);

    let mut replayed = Economy::new(eco_cfg());
    let (applied, skipped) = replayed.replay_from_ledger_events(&ledger_events);
    assert_eq!((applied, skipped), (2, 0));

    // 回放后余额应为：现金 60，贷款 60（再借 0 不做；还 61 应因现金不足失败，还 60 应成功）。
    let when2 = When {
        turn: 2,
        hour: Some(11.0),
        tick: 0,
        day: Some(0),
    };
    {
        let mut deps = Deps {
            sink: &mut sink,
            store: &mut fx.store,
            economy: &mut replayed,
            space: None,
            worldview: None,
        };
        // 同回合幂等键重放必须被拒（说明 keys 已重建）。
        let dup = deps.transact("borrow", "bank:甲", "甲", "钱", 100, &when1);
        assert!(matches!(
            dup,
            Err(MechError::Economy {
                why: Trade::BadDeal
            })
        ));
        // 新回合还 60（精确匹配贷款剩余 60 与现金 60）必须成功。
        deps.transact("repay_loan", "甲", "bank:甲", "钱", 60, &when2)
            .unwrap();
        // 再还 1 必须因余额/贷款均归零而被拒。
        let over = deps.transact(
            "repay_loan",
            "甲",
            "bank:甲",
            "钱",
            1,
            &When { turn: 3, ..when2 },
        );
        assert!(matches!(
            over,
            Err(MechError::Economy {
                why: Trade::NegativeBalance { .. }
            })
        ));
    }
}

/// W-04：目的端溢出预检在 `write_ledger` 之前拦下，不落半笔账行。
#[test]
fn transact_overflow_precheck_prevents_partial_commit() {
    let mut fx = common::Fixture::open("r2-overflow").unwrap();
    let mut sink = kernel::schema::port::Ledger::new();
    let mut econ = Economy::new(eco_cfg());
    let when = When {
        turn: 1,
        hour: Some(8.0),
        tick: 0,
        day: Some(0),
    };
    {
        let mut deps = Deps {
            sink: &mut sink,
            store: &mut fx.store,
            economy: &mut econ,
            space: None,
            worldview: None,
        };
        deps.transact("import", "", "a", "钱", i64::MAX, &when)
            .unwrap();
        deps.transact("import", "", "b", "钱", 10, &when).unwrap();
        let err = deps.transact("transfer", "b", "a", "钱", 5, &when);
        assert!(matches!(
            err,
            Err(MechError::Economy {
                why: Trade::NegativeBalance { .. }
            })
        ));
    }
    let (events, _) = fx.store.events_mut().scan_lenient();
    let ledger_count = events
        .iter()
        .filter(|e| e.kind == Axis::Ledger.as_str())
        .count();
    assert_eq!(ledger_count, 2, "溢出交易不得写入 events.jsonl");
}

/// W-03：`check_conservation_inclusive` 涵盖 `turn == 0` 的账行；`World::check_conservation` 对缺失流件返回 `Ok(())`。
#[test]
fn conservation_inclusive_checks_turn_zero_and_missing_file() {
    let dir = tmp_dir("conserv-zero");
    {
        let mut log = Log::open(&dir).unwrap();
        let broken_turn0 = Event {
            eid: 0,
            kind: Axis::Ledger.as_str().to_string(),
            who: vec!["甲".to_string()],
            when: When {
                turn: 0,
                hour: Some(8.0),
                tick: 0,
                day: Some(0),
            },
            r#where: String::new(),
            text: serde_json::json!({
                "cat": "transfer",
                "mode": "gift",
                "src": "甲",
                "dst": "乙",
                "good": "钱",
                "qty": 5,
                "src_acct": "",
                "dst_acct": "money:乙",
                "evidence_aid": null,
                "why": ""
            })
            .to_string(),
            cause_eid: None,
            successors: Vec::new(),
            dependencies: Vec::new(),
            is_major: Some(false),
            death: Some(false),
        };
        log.append(&broken_turn0).unwrap();
    }
    let audit = Audit::new(&dir);
    assert!(audit.check_conservation(0, 1).is_ok(), "半开窗跳过 turn=0");
    assert!(
        matches!(
            audit.check_conservation_inclusive(0, 1),
            Err(MechError::Audit {
                why: Reconcile::NotConserved
            })
        ),
        "闭区间必须抓出 turn=0 的不守恒账行"
    );
    let _ = fs::remove_dir_all(&dir);

    let dir2 = tmp_dir("conserv-empty");
    let places = vec!["集市".to_string()];
    let cards = vec![Card {
        name: "甲".to_string(),
        persona: persona("甲"),
        location: Some("集市".to_string()),
    }];
    let world = mk_world(&dir2, &places, &cards);
    assert!(world.check_conservation().is_ok());
    let _ = fs::remove_dir_all(world::asm::world::snapshot_dir(&dir2));
    let _ = fs::remove_dir_all(&dir2);
}

/// W-05 + W-06 + W-08 + W-10 + W-13 + W-25 集成验证。
#[test]
fn world_cell_trust_memory_queue_and_cost_baseline() {
    let dir = tmp_dir("world-full");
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
    let mut world = mk_world(&dir, &places, &cards);
    world.credit_opening_assets("甲", 10, 5, 0).unwrap();
    assert!(world.check_conservation().is_ok());

    // W-05: 移动同步更新 location 与 cell。
    assert_eq!(world.move_agent("甲", "酒馆").unwrap(), 1);
    assert_eq!(world.move_agent("甲", "集市").unwrap(), 1);

    // W-06: 甲执行超我违规行动，在场目击者乙对甲的信任度应下降（而非甲对乙）。
    let runtime = rt();
    let plan = Plan::new(
        "甲",
        Kind::Act,
        "偷走摊主钱袋",
        vec!["乙".to_string()],
        None,
    );
    let summary = runtime
        .block_on(run_round(&mut world, &plan, Some(Class::Regular), &FAKE))
        .unwrap();
    assert_eq!(summary.turn, 1);
    let observer_trust_in_actor = world.agent_trust("乙", "甲");
    let actor_trust_in_observer = world.agent_trust("甲", "乙");
    assert!(
        observer_trust_in_actor < 0.0,
        "目击者乙对违规者甲的信任应下降，实得 {observer_trust_in_actor}"
    );
    assert_eq!(
        actor_trust_in_observer, 0.0,
        "甲对乙的信任不应因甲自己违规而被扣减，实得 {actor_trust_in_observer}"
    );

    // W-13: 写入一条更新的耳闻事件，验证 limit=1 时仍优先保留较旧的亲历记忆。
    let newer_heard_eid = {
        let mut log = Log::open(&dir).unwrap();
        let ev = Event {
            eid: 0,
            kind: Axis::Speech.as_str().to_string(),
            who: vec!["甲".to_string()],
            when: When {
                turn: 1,
                hour: Some(8.0),
                tick: 0,
                day: Some(0),
            },
            r#where: "集市".to_string(),
            text: "更新的谣言消息".to_string(),
            cause_eid: None,
            successors: Vec::new(),
            dependencies: Vec::new(),
            is_major: Some(false),
            death: Some(false),
        };
        log.append(&ev).unwrap()
    };
    let _ = newer_heard_eid;
    let p_mem = world.recall_agent_memory("乙", 1);
    assert_eq!(p_mem.len(), 1);
    assert!(
        !p_mem[0].starts_with("[耳闻]"),
        "仅限 1 条时应优先保留亲历记忆，实得 {:?}",
        p_mem
    );

    // W-21: record_degrade 不再误标为 Model::JudgeAgency，与 agents/economy 对齐使用 worldlayers.patch。
    world.record_degrade(
        kernel::schema::port::Kind::StoreCorruptRow,
        "round3-label-check",
    );
    let degrade_log = fs::read_to_string(dir.join("audit").join("degrade.jsonl")).unwrap();
    let label_line = degrade_log
        .lines()
        .find(|line| line.contains("round3-label-check"))
        .unwrap();
    assert!(
        label_line.contains("worldlayers.patch"),
        "record_degrade 应使用 worldlayers.patch 占位，实得 {label_line}"
    );
    assert!(
        !label_line.contains("judge.agency"),
        "record_degrade 不得误标为 judge.agency，实得 {label_line}"
    );

    // W-10 + W-08: 定时队列持久化 & 续跑成本基线不归零。
    world.schedule_event(8.0, 101).unwrap();
    world.schedule_event(8.0, 102).unwrap();
    world.save_checkpoint(summary.turn).unwrap();
    drop(world);

    let mut resumed = runtime.block_on(resume(&dir, &FAKE)).unwrap();
    resumed.advance_to(9.0).unwrap();
    // 反应队列（目击者乙）优先级高于定时队列，先出 Reaction 再出两条 Director 定时事件。
    let reaction_turn = resumed.next_scheduled_turn();
    assert_eq!(reaction_turn.as_ref().map(|t| t.1), Some(Class::Reaction));
    let first_due = resumed.next_scheduled_turn();
    let second_due = resumed.next_scheduled_turn();
    assert_eq!(first_due.as_ref().map(|t| t.1), Some(Class::Director));
    assert_eq!(first_due.as_ref().and_then(|t| t.2), Some(101));
    assert_eq!(second_due.as_ref().map(|t| t.1), Some(Class::Director));
    assert_eq!(
        second_due.as_ref().and_then(|t| t.2),
        Some(102),
        "同拍第二条到期事件不得被丢弃"
    );

    let plan2 = Plan::new("甲", Kind::Act, "再次行动", vec!["乙".to_string()], None);
    let _s2 = runtime
        .block_on(run_round(&mut resumed, &plan2, Some(Class::Regular), &FAKE))
        .unwrap();
    let cost_text = fs::read_to_string(dir.join("audit").join("cost.jsonl")).unwrap();
    let rows: Vec<serde_json::Value> = cost_text
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(rows.len(), 2);
    assert_eq!(
        rows[1]["judge_ok"].as_u64(),
        Some(1),
        "续跑后第二回合 judge_ok 增量应为 1，而非被饱和减清零"
    );
    assert!(
        rows[1]["chars_by_task"]["judge"].as_u64().unwrap_or(0) > 0,
        "chars_by_task.judge 应记录非零字符数"
    );

    let _ = fs::remove_dir_all(world::asm::world::snapshot_dir(&dir));
    let _ = fs::remove_dir_all(&dir);
}

/// W-23：判定 `classify` 拒收越界 `confidence` 或超限 `drive_delta`；`agency` 去重 `plan.others`。
#[test]
fn judge_rejects_bad_confidence_and_overlimit_drive_delta() {
    let cfg = world_snapshot();
    let schedule = ScheduleConfig {
        component_order_default: Vec::new(),
        component_order_per_class: HashMap::new(),
        budget_tiers: HashMap::from([(Class::Regular, 4)]),
        na_mode: ModelWhy::NotApplicable,
    };
    let ctx = JudgeCtx {
        time: Some(8.0),
        reputation: 0.0,
        digest: Digest::of_text("d"),
        cfg: &cfg,
        schedule: &schedule,
        cancel: Cancel::new(),
        class: Class::Regular,
        env: None,
    };
    let plan = JudgePlan {
        who: "甲".into(),
        kind: "act",
        action: "试探".into(),
        others: vec!["乙".into(), "乙".into()],
    };

    let bad_conf = common::Fake::new(vec![Ok(common::reply(
        r#"{"result":"成","why":"顺","defense":"","drive_delta":{},"superego_violation":false,"confidence":1.5,"evidence":[]}"#,
    ))]);
    let t1 = rt()
        .block_on(Judge.vote(&ctx, &plan, &bad_conf, 0))
        .unwrap();
    assert_eq!(t1.state, VoteState::Failed);

    let bad_delta = common::Fake::new(vec![Ok(common::reply(
        r#"{"result":"成","why":"顺","defense":"","drive_delta":{"safety":-99.0},"superego_violation":false,"confidence":0.5,"evidence":[]}"#,
    ))]);
    let t2 = rt()
        .block_on(Judge.vote(&ctx, &plan, &bad_delta, 0))
        .unwrap();
    assert_eq!(t2.state, VoteState::Failed);

    let dup_others_ok = common::Fake::new(vec![
        Ok(common::reply(
            r#"{"result":"成","why":"顺","defense":"","drive_delta":{"safety":-1.0},"superego_violation":false,"confidence":0.5,"evidence":[]}"#,
        )),
        Ok(common::reply(r#"{"cause":"顺"}"#)),
        Ok(common::reply(r#"{"items":["a","b","c"]}"#)),
        Ok(common::reply(r#"{"answers":{"乙":"Yes"}}"#)),
    ]);
    let t3 = rt()
        .block_on(Judge.vote(&ctx, &plan, &dup_others_ok, 0))
        .unwrap();
    assert_eq!(t3.state, VoteState::Ok);
}
