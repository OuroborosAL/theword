//! 重入守卫：同一 `run_dir` 二次装配被拒，且失败不落任何文件
//! 。
//!
//! 守卫的键是 `run_dir`：装配期检查目标目录内是否已有本世界写出的流件
//! （`atoms.jsonl` / `events.jsonl` / `state.jsonl`），命中即 `Err(Error::Reentrant)`；
//! 守卫不引入任何模块级 `static`。

#![expect(clippy::expect_used, reason = "测试断言用的期望")]

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use kernel::schema::material_pack::Persona;
use kernel::schema::model::Class;
use kernel::schema::port::{Ask, Pending, Reply, Request};
use support::assert_matches;
use world::asm::engine::run_round;
use world::asm::turn::{Kind, Plan};
use world::asm::world::{Card, Error, Spec, World};
use world::mech::config::Snapshot;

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
    let dir =
        std::env::temp_dir().join(format!("world_asm_re_{tag}_{}_{nanos}", std::process::id()));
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
    numbers.insert("judge.votes_high".to_string(), 1.0);
    numbers.insert("judge.drive_delta_limit".to_string(), 1.0);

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

/// 目录下的条目名（排序后）。
fn entries(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .expect("目录可读")
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn second_assembly_into_same_run_dir_is_reentrant() {
    let dir = temp_dir("reentrant");
    let bg = background(&dir);
    let run = dir.join("run");
    let fake = Fake {
        reply: "ok".to_string(),
    };
    let places = places();
    let cards = vec![card("阿澜")];

    let first = Spec {
        af_world_path: &bg,
        run_dir: &run,
        seed: 7,
        llm: &fake,
        places: &places,
        cards: &cards,
        light_obs: None,
        cfg: snapshot(),
    };
    let world = World::new(&first).expect("首次装配成功");
    // 世界已被构造出来（守卫只拦二次装配，不拦首次装配）。
    assert_eq!(world.assembly_log().len(), 8);

    let parent_before = entries(&dir);
    let run_before = entries(&run);

    let second = Spec {
        af_world_path: &bg,
        run_dir: &run,
        seed: 7,
        llm: &fake,
        places: &places,
        cards: &cards,
        light_obs: None,
        cfg: snapshot(),
    };
    let err = World::new(&second).expect_err("同一 run_dir 二次装配被拒");
    assert_matches!(err, Error::Reentrant);

    // 失败后 run_dir 外不产生文件（父目录条目不变），run_dir 内也不新增产物。
    assert_eq!(entries(&dir), parent_before);
    assert_eq!(entries(&run), run_before);
}

#[test]
fn two_worlds_in_distinct_run_dirs_are_both_built() {
    let dir = temp_dir("multi");
    let bg = background(&dir);
    let fake = Fake {
        reply: "ok".to_string(),
    };
    let places = places();
    let cards = vec![card("阿澜")];

    let run_a = dir.join("run_a");
    let run_b = dir.join("run_b");
    let spec_a = Spec {
        af_world_path: &bg,
        run_dir: &run_a,
        seed: 7,
        llm: &fake,
        places: &places,
        cards: &cards,
        light_obs: None,
        cfg: snapshot(),
    };
    let spec_b = Spec {
        af_world_path: &bg,
        run_dir: &run_b,
        seed: 9,
        llm: &fake,
        places: &places,
        cards: &cards,
        light_obs: None,
        cfg: snapshot(),
    };
    let world_a = World::new(&spec_a).expect("第一个世界装配成功");
    let world_b = World::new(&spec_b).expect("第二个世界装配成功");
    assert_eq!(world_a.assembly_log().len(), 8);
    assert_eq!(world_b.assembly_log().len(), 8);
    assert!(run_a.join("atoms.jsonl").exists());
    assert!(run_b.join("atoms.jsonl").exists());
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime")
}

fn assemble_world(dir: &Path, run: &Path, fake: &Fake) -> World {
    let bg = background(dir);
    let places = places();
    let cards = vec![card("阿澜")];
    World::new(&Spec {
        af_world_path: &bg,
        run_dir: run,
        seed: 7,
        llm: fake,
        places: &places,
        cards: &cards,
        light_obs: None,
        cfg: snapshot(),
    })
    .expect("装配成功")
}

/// 提交后事件行回合号必须等于 `summary.turn`（提交后的回合号）。
#[test]
fn committed_event_turn_matches_summary_turn() {
    let dir = temp_dir("event-turn");
    let run = dir.join("run");
    let fake = Fake {
        reply: "ok".to_string(),
    };
    let mut world = assemble_world(&dir, &run, &fake);
    let plan = Plan::new("阿澜", Kind::Act, "推门", Vec::new(), None);
    let summary = runtime()
        .block_on(run_round(&mut world, &plan, Some(Class::Regular), &fake))
        .expect("回合成功");
    let events = fs::read_to_string(run.join("events.jsonl")).expect("events");
    let turns: Vec<i64> = events
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .filter_map(|row| row.get("when")?.get("turn")?.as_i64())
        .collect();
    assert!(
        turns.iter().any(|turn| *turn == summary.turn),
        "event turn must match committed turn {}, got {turns:?}",
        summary.turn
    );
    drop(world);
    let _ = fs::remove_dir_all(world::asm::world::snapshot_dir(&run));
    let _ = fs::remove_dir_all(&dir);
}

/// 取消导致的中止必须恢复钟面、截断本回合事件，并把已出队的反应还回队列。
#[test]
fn abort_restores_clock_events_and_reaction_queue() {
    let dir = temp_dir("abort-restore");
    let run = dir.join("run");
    let fake = Fake {
        reply: "ok".to_string(),
    };
    let mut world = assemble_world(&dir, &run, &fake);
    let before = world.clock_snapshot();
    world.enqueue_reaction("阿澜", 7);
    let picked = world.next_scheduled_turn().expect("reaction queued");
    assert_eq!(picked.1, Class::Reaction);

    world.cancel_handle().cancel();
    let plan = Plan::new("阿澜", Kind::Act, "应被中止", Vec::new(), Some(7));
    let err = runtime().block_on(run_round(&mut world, &plan, Some(Class::Reaction), &fake));
    assert!(err.is_err(), "cancelled turn must abort");
    assert_eq!(world.clock_snapshot(), before);

    let events = fs::read_to_string(run.join("events.jsonl")).unwrap_or_default();
    assert!(
        !events.contains("应被中止"),
        "aborted turn events must be truncated"
    );

    let again = world.next_scheduled_turn().expect("reaction restored");
    assert_eq!(again.0, "阿澜");
    assert_eq!(again.1, Class::Reaction);
    assert_eq!(again.2, Some(7));

    drop(world);
    let _ = fs::remove_dir_all(world::asm::world::snapshot_dir(&run));
    let _ = fs::remove_dir_all(&dir);
}

/// 开局入账失败必须清掉本次流件，重试不得命中重入守卫。
#[test]
fn failed_opening_credit_does_not_leave_reentrant_run_dir() {
    let dir = temp_dir("opening-reentrant");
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
    let opening = vec![
        ("阿澜".to_string(), 10, 0, 0),
        ("阿澜".to_string(), 5, 0, 0),
    ];
    let err = World::new_with_opening_assets(&spec, &opening).expect_err("重复开局入账必须失败");
    assert_matches!(err, Error::Config);
    assert!(
        !run.join("atoms.jsonl").exists()
            && !run.join("events.jsonl").exists()
            && !run.join("state.jsonl").exists(),
        "失败后不得留下会触发重入守卫的流件"
    );
    World::new(&spec).expect("入账失败后的重试装配必须成功");
}
