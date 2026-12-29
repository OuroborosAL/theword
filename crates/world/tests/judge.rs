//! 判定面用例：失败票不当票 / 全败不冒充 / `is_major` 派生 / 预算闸 / 取消句柄。

#![expect(clippy::unwrap_used, reason = "测试")]
#![expect(clippy::expect_used, reason = "测试")]

#[path = "mech_common/mod.rs"]
mod common;

use std::collections::HashMap;
use std::future::Future;
use std::sync::Arc;
use std::task::{Context, Poll, Waker};

use kernel::engine::schedule::Config as ScheduleConfig;
use kernel::schema::model::{Class, Digest, Why as ModelWhy};
use kernel::schema::port::{Ask, Cancel, Pending, Reply, Request};
use support::assert_matches;
use world::mech::config::Snapshot;
use world::mech::judge::{Ctx, Judge, Kind, Plan, State, Voted, Why, tally};
use world::mech::{Config, Error};

/// `classify` 步的合规回包（判「败」+ 超我违规 ⇒ 重大事件）。
const CLASSIFY_OK: &str = concat!(
    r#"{"result":"败","why":"对方早已设伏","defense":"借地形周旋","#,
    r#""drive_delta":{"safety":-1.5},"superego_violation":true,"confidence":0.8,"#,
    r#""evidence":["棍痕"]}"#,
);
/// `cause` 步的合规回包。
const CAUSE_OK: &str = r#"{"cause":"对方先手埋伏"}"#;
/// `consequences` 步的合规回包（至少三条）。
const CONSEQUENCES_OK: &str = r#"{"items":["甲受伤","乙受罚","丙获利"]}"#;
/// `agency` 步的合规回包（逐人闭集：问询对象只一人）。
const AGENCY_OK: &str = r#"{"answers":{"乙":"Yes"}}"#;

/// 最小执行器：把判定链的 future 跑到就绪（不引第三方运行时；工作区依赖纪律）。
fn block_on<F: Future>(future: F) -> F::Output {
    // 空唤醒器：判定链的 future 不依赖唤醒（端口立刻就绪）；用标准库的现成空唤醒器。
    let mut cx = Context::from_waker(Waker::noop());
    let mut future = std::pin::pin!(future);
    loop {
        match future.as_mut().poll(&mut cx) {
            Poll::Ready(value) => return value,
            Poll::Pending => std::thread::yield_now(),
        }
    }
}

/// 判定段的配置快照（键面照 `configs/worldsim/worldsim.yaml` 的 `[judge]` 节）。
fn snapshot() -> Snapshot {
    let mut values: HashMap<String, Arc<str>> = HashMap::new();
    values.insert(String::from("judge.steps.0"), Arc::from("classify"));
    values.insert(String::from("judge.steps.1"), Arc::from("cause"));
    values.insert(String::from("judge.steps.2"), Arc::from("consequences"));
    values.insert(String::from("judge.steps.3"), Arc::from("agency"));
    let mut numbers: HashMap<String, f64> = HashMap::new();
    numbers.insert(String::from("judge.votes_high"), 3.0);
    numbers.insert(String::from("judge.drive_delta_limit"), 20.0);
    let mut flags: HashMap<String, bool> = HashMap::new();
    flags.insert(String::from("judge.votes_high_enabled"), false);
    Snapshot {
        values,
        numbers,
        flags,
    }
}

/// 同上，但打开高关注票制（`k = votes_high`）。
///
/// 槽数按 `k × JUDGE_STEPS` 给足，否则第 2 票起必被预算闸拒收。
fn snapshot_votes_high(votes_high: f64, slots: u32) -> (Snapshot, ScheduleConfig) {
    let mut snap = snapshot();
    snap.flags
        .insert(String::from("judge.votes_high_enabled"), true);
    snap.numbers
        .insert(String::from("judge.votes_high"), votes_high);
    (snap, schedule_config(slots))
}

/// 调度侧配置：只填预算档（其余字段与判定面无关）。
fn schedule_config(slots: u32) -> ScheduleConfig {
    ScheduleConfig {
        component_order_default: Vec::new(),
        component_order_per_class: HashMap::new(),
        budget_tiers: HashMap::from([(Class::Regular, slots)]),
        na_mode: ModelWhy::NotApplicable,
    }
}

/// 回合上下文（只读面）。
fn turn_ctx<'a>(cfg: &'a Snapshot, schedule: &'a ScheduleConfig) -> Ctx<'a> {
    Ctx {
        time: Some(12.0),
        reputation: 50.0,
        digest: Digest::of_text("状态摘要"),
        cfg,
        schedule,
        cancel: Cancel::new(),
        class: Class::Regular,
        env: None,
    }
}

/// 回合计划面（只读视图）。
fn plan() -> Plan {
    Plan {
        who: String::from("甲"),
        kind: "attack",
        action: String::from("持棍突进"),
        others: vec![String::from("乙")],
    }
}

/// 四步链跑通：判「败」且超我违规 ⇒ `is_major == true`。
#[test]
fn 四步链跑通并派生重大() {
    let cfg = snapshot();
    let schedule = schedule_config(4);
    let ctx = turn_ctx(&cfg, &schedule);
    let plan = plan();
    let fake = common::Fake::new(vec![
        Ok(common::reply(CLASSIFY_OK)),
        Ok(common::reply(CAUSE_OK)),
        Ok(common::reply(CONSEQUENCES_OK)),
        Ok(common::reply(AGENCY_OK)),
    ]);
    let judge = Judge;

    let ticket = block_on(judge.vote(&ctx, &plan, &fake, 0)).expect("好回包应出常态票");
    assert_matches!(ticket.state, State::Ok);
    assert_matches!(ticket.r#type, Some(Kind::Defeat));
    let verdict = ticket.verdict.expect("常态票带判定结果");
    assert!(verdict.is_major);
    // 每回合出站 0–JUDGE_STEPS 次（四步各一次）。
    assert_eq!(fake.outbound(), 4);
}

/// K 票：`votes_high_enabled: true, votes_high: 3` ⇒ `resolve` 跑 3 票、出站 12 次
/// （3 × 四步），多数决取多数（`worldsim/judge.py:287-294`）。
#[test]
fn k_votes_run_and_tally_by_majority() {
    let (cfg, schedule) = snapshot_votes_high(3.0, 12);
    let ctx = turn_ctx(&cfg, &schedule);
    let plan = plan();
    // 三票依次：第一票判败、第二三票判成（回包逐票消费）。
    let fake = common::Fake::new(vec![
        // 票 1：classify 判「败」后 cause 步回包坏 ⇒ 失败票（不参与多数决）。
        Ok(common::reply(CLASSIFY_OK)),
        Ok(common::reply("坏回包")),
        // 票 2：完整四步，判「败」。
        Ok(common::reply(CLASSIFY_OK)),
        Ok(common::reply(CAUSE_OK)),
        Ok(common::reply(CONSEQUENCES_OK)),
        Ok(common::reply(AGENCY_OK)),
        // 票 3：完整四步，判「败」。
        Ok(common::reply(CLASSIFY_OK)),
        Ok(common::reply(CAUSE_OK)),
        Ok(common::reply(CONSEQUENCES_OK)),
        Ok(common::reply(AGENCY_OK)),
    ]);
    let judge = Judge;

    let verdict = block_on(judge.resolve(&ctx, &plan, &fake)).expect("两票常态 ⇒ 有判定");

    assert_eq!(verdict.r#type, Kind::Defeat);
    // 票 1 两跳 + 票 2 四跳 + 票 3 四跳 = 10 次出站（失败票在该步即收口）。
    assert_eq!(fake.outbound(), 10, "逐票出站，失败票在该步收口");
}

/// `votes_high_enabled: false` ⇒ `k = 1`：`resolve` 只出一票、出站 4 次
/// （冻结节 `worldsim/configs/worldsim.yaml:46` 即此值）。
#[test]
fn disabled_votes_high_runs_single_vote() {
    let cfg = snapshot();
    let schedule = schedule_config(4);
    let ctx = turn_ctx(&cfg, &schedule);
    let plan = plan();
    let fake = common::Fake::new(vec![
        Ok(common::reply(CLASSIFY_OK)),
        Ok(common::reply(CAUSE_OK)),
        Ok(common::reply(CONSEQUENCES_OK)),
        Ok(common::reply(AGENCY_OK)),
    ]);
    let judge = Judge;

    let verdict = block_on(judge.resolve(&ctx, &plan, &fake)).expect("单票常态");

    assert_eq!(verdict.r#type, Kind::Defeat);
    assert_eq!(fake.outbound(), 4, "k = 1 ⇒ 每回合出站 0–JUDGE_STEPS 次");
}

/// `votes_high` 非整值 ⇒ `resolve` 上抛配置错，不取兜底票数。
#[test]
fn fractional_votes_high_is_config_error() {
    let (cfg, schedule) = snapshot_votes_high(2.5, 12);
    let ctx = turn_ctx(&cfg, &schedule);
    let plan = plan();
    let fake = common::Fake::new(vec![Ok(common::reply(CLASSIFY_OK))]);
    let judge = Judge;

    let err = block_on(judge.resolve(&ctx, &plan, &fake)).expect_err("非整值票数不可恢复");

    assert_matches!(
        err,
        Error::Config {
            why: Config::OutOfRange {
                key: "judge.votes_high"
            },
            ..
        }
    );
    assert_eq!(fake.outbound(), 0, "配置错在出站之前即拦下");
}

/// 配置面不可用（判定段缺 `judge.votes_high_enabled` 等键）⇒ `vote` 上抛
/// `Error::Config`，**不**折成 `Why::Parse`（E34）。
#[test]
fn broken_judge_config_is_err_not_failed_ticket() {
    let mut cfg = snapshot();
    cfg.values.clear();
    cfg.flags.clear();
    cfg.numbers.clear();
    let schedule = schedule_config(4);
    let ctx = turn_ctx(&cfg, &schedule);
    let plan = plan();
    let fake = common::Fake::new(vec![Ok(common::reply(CLASSIFY_OK))]);
    let judge = Judge;

    let err = block_on(judge.vote(&ctx, &plan, &fake, 0)).expect_err("配置错必上抛");

    assert_matches!(err, Error::Config { .. });
    assert_eq!(fake.outbound(), 0);
}

/// 失败票不当票：注入解析失败回复后，归约结果不变。
#[test]
fn 失败票不折常态票() {
    let cfg = snapshot();
    let schedule = schedule_config(4);
    let ctx = turn_ctx(&cfg, &schedule);
    let plan = plan();
    let judge = Judge;

    let good_fake = common::Fake::new(vec![
        Ok(common::reply(CLASSIFY_OK)),
        Ok(common::reply(CAUSE_OK)),
        Ok(common::reply(CONSEQUENCES_OK)),
        Ok(common::reply(AGENCY_OK)),
    ]);
    let good = block_on(judge.vote(&ctx, &plan, &good_fake, 0)).expect("好回包应出常态票");

    // 解析失败的回包 ⇒ 失败票（不是 Err）。
    let broken_fake = common::Fake::new(vec![Ok(common::reply("这不是 JSON"))]);
    let broken =
        block_on(judge.vote(&ctx, &plan, &broken_fake, 1)).expect("解析失败不是 Err，是失败票");
    assert_matches!(broken.state, State::Failed);
    assert_matches!(broken.reason, Why::Parse("classify"));
    assert!(broken.verdict.is_none());
    assert!(broken.r#type.is_none());

    let only_good = tally(std::slice::from_ref(&good));
    let with_failed = tally(&[good, broken]);
    assert_matches!(with_failed.state, Voted::Ok);
    assert_eq!(only_good.state, with_failed.state);
    assert_eq!(only_good.verdict, with_failed.verdict);
}

/// 全败 ⇒ `Voted::NoJudgement` 且 `verdict == None`（不冒充默认判定）。
#[test]
fn 全败不冒充默认判定() {
    let cfg = snapshot();
    let schedule = schedule_config(4);
    let ctx = turn_ctx(&cfg, &schedule);
    let plan = plan();
    let judge = Judge;

    let first_fake = common::Fake::new(vec![Ok(common::reply("这不是 JSON"))]);
    let second_fake = common::Fake::new(vec![Ok(common::reply("这也不是 JSON"))]);
    let first = block_on(judge.vote(&ctx, &plan, &first_fake, 0)).expect("失败票不是 Err");
    let second = block_on(judge.vote(&ctx, &plan, &second_fake, 1)).expect("失败票不是 Err");

    let result = tally(&[first, second]);
    assert_matches!(result.state, Voted::NoJudgement);
    assert!(result.verdict.is_none());
}

/// 预算耗尽 ⇒ 票态 `Failed` 且 `reason == Why::Budget`（`resolve` 面是 `Err`）。
#[test]
fn 预算耗尽即失败票() {
    let cfg = snapshot();
    let schedule = schedule_config(0);
    let ctx = turn_ctx(&cfg, &schedule);
    let plan = plan();
    let fake = common::Fake::new(vec![Ok(common::reply(CLASSIFY_OK))]);
    let judge = Judge;

    let ticket = block_on(judge.vote(&ctx, &plan, &fake, 0)).expect("预算拒收是失败票，不是 Err");
    assert_matches!(ticket.state, State::Failed);
    assert_matches!(ticket.reason, Why::Budget);
    // 预算闸在前：一次出站都没有发生。
    assert_eq!(fake.outbound(), 0);

    let err = block_on(judge.resolve(&ctx, &plan, &fake)).unwrap_err();
    assert_matches!(
        err,
        Error::BudgetExhausted {
            turn_class: Class::Regular
        }
    );
}

/// 判定 schema 不得宽于解析面：额外键必须让本票失败。
#[test]
fn extra_keys_fail_closed_and_schema_is_closed() {
    struct CaptureAsk {
        schemas: std::sync::Mutex<Vec<String>>,
        replies: std::sync::Mutex<Vec<String>>,
    }
    impl Ask for CaptureAsk {
        fn ask<'a>(&'a self, req: &'a Request) -> Pending<'a> {
            if let Some(schema) = req.schema_json.clone() {
                self.schemas
                    .lock()
                    .unwrap_or_else(|err| err.into_inner())
                    .push(schema);
            }
            let text = self
                .replies
                .lock()
                .unwrap_or_else(|err| err.into_inner())
                .remove(0);
            Box::pin(async move { Ok(Reply { text }) })
        }
    }

    let cfg = snapshot();
    let schedule = schedule_config(4);
    let ctx = turn_ctx(&cfg, &schedule);
    let plan = plan();
    let extra = concat!(
        r#"{"result":"成","why":"顺","defense":"","drive_delta":{},"#,
        r#""superego_violation":false,"confidence":0.8,"evidence":[],"extra":1}"#,
    );
    let fake = CaptureAsk {
        schemas: std::sync::Mutex::new(Vec::new()),
        replies: std::sync::Mutex::new(vec![extra.to_string()]),
    };
    let ticket = block_on(Judge.vote(&ctx, &plan, &fake, 0)).expect("extra key is a failed ticket");
    assert_matches!(ticket.state, State::Failed);

    let schema_fake = CaptureAsk {
        schemas: std::sync::Mutex::new(Vec::new()),
        replies: std::sync::Mutex::new(vec![
            CLASSIFY_OK.to_string(),
            CAUSE_OK.to_string(),
            CONSEQUENCES_OK.to_string(),
            AGENCY_OK.to_string(),
        ]),
    };
    let ok = block_on(Judge.vote(&ctx, &plan, &schema_fake, 1)).expect("closed replies");
    assert_matches!(ok.state, State::Ok);
    let schemas = schema_fake
        .schemas
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .clone();
    assert_eq!(schemas.len(), 4);
    for schema in &schemas {
        assert!(
            schema.contains("\"additionalProperties\":false"),
            "judge schema must reject extra keys: {schema}"
        );
    }
}

/// 取消句柄：字段存在、可克隆、置位可观测（取消检查点在 `world_asm` 侧断言）。
#[test]
fn 取消句柄可克隆可置位() {
    let cfg = snapshot();
    let schedule = schedule_config(4);
    let ctx = turn_ctx(&cfg, &schedule);
    let handle = ctx.cancel.clone();
    assert!(!handle.is_cancelled());
    handle.cancel();
    assert!(handle.is_cancelled());
    assert!(ctx.cancel.is_cancelled());
}

/// RC10：判定链必须观察取消，且不得把取消折成失败票。
#[test]
fn cancelled_judge_aborts_before_outbound() {
    let cfg = snapshot();
    let schedule = schedule_config(4);
    let ctx = turn_ctx(&cfg, &schedule);
    ctx.cancel.cancel();
    let plan = plan();
    let fake = common::Fake::new(vec![Ok(common::reply(CLASSIFY_OK))]);
    let err = block_on(Judge.resolve(&ctx, &plan, &fake)).expect_err("cancelled judge must abort");
    assert_matches!(
        err,
        Error::Config {
            why: Config::MissingKey { key: "cancel" },
            ..
        }
    );
    assert_eq!(
        fake.outbound(),
        0,
        "cancel must stop judge before LLM outbound"
    );
}

/// RC03：配置错仍上抛 Config，不被取消口径吞掉。
#[test]
fn rc03_config_abort_still_precedes_votes() {
    let (cfg, schedule) = snapshot_votes_high(2.5, 12);
    let ctx = turn_ctx(&cfg, &schedule);
    let plan = plan();
    let fake = common::Fake::new(vec![Ok(common::reply(CLASSIFY_OK))]);
    let err = block_on(Judge.resolve(&ctx, &plan, &fake)).expect_err("config must abort");
    assert_matches!(
        err,
        Error::Config {
            why: Config::OutOfRange {
                key: "judge.votes_high"
            },
            ..
        }
    );
}
