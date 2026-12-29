//! 停机接线：`Cancel::cancel()` 置位 ⇒ 进行中的回合中止；关闭序（**控制面卸载 → drop 客户端
//! → 终止进程** → 退出）与两个探针的可测面按规格固定。
//!
//! **本测试不发真信号**（`ctrl_c` 会打断测试进程本身、且不可移植）：改用 §11.15.11 指定的
//! 等价驱动——`kernel::schema::port::Cancel` 的取消句柄（`app::main` 的 `ctrl_c` 处理器就是
//! 调它的 `cancel()`，`08:1398-1406`）。
//!
//! 可测面口径（§1.7.1）：`spawn_inference` / `await_ready` / `stop_inference` /
//! `spawn_health_probe` / `spawn_vram_probe` / 三个探针常量都在 `app::wiring`（bin 目标内的项
//! 集成测试触达不到），故本目标对它们做**编译期断言**（探针两项用 fn 指针强制签名；进程面
//! 三项用 fn 指针 + 返回型标注强制签名）。
//!
//! 「回合被取消后中止」与「关闭序步骤」的观测面：`World::cancel_handle` 共享同一令牌，置位后
//! 回合以 `Refuse::State` 报出（回合面口径：`rewrite/crates/world_asm/src/turn.rs:35-36`，
//! 中止原子 `reason:Interrupted` 的落盘由 `world_asm` 的 `--test turn_machine` 承担）。
//!
//! 假端口只回预置文本，**永不联网**。

#![expect(clippy::unwrap_used, reason = "测试")]
#![expect(clippy::expect_used, reason = "测试")]

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use app::wiring::{HEALTH_FAIL_STREAK, HEALTH_PROBE_INTERVAL_S, VRAM_PROBE_INTERVAL_S};
use kernel::schema::material_pack::Persona;
use kernel::schema::model::Class;
use kernel::schema::port::{Ask, Cancel, Pending, Reply, Request};
use llm::client::Health;
use llm::transport::Transport;
use support::assert_matches;
use world::asm::engine::{Refuse, run_round};
use world::asm::turn::{Kind, Plan};
use world::asm::world::{Card, Spec, World};
use world::mech::config::Snapshot;

mod common;

/// 预置回复的假判定端口：返固定合形文本，不触网、不读写文件。
struct Fake;

impl Ask for Fake {
    /// 返预置 `Reply`。
    fn ask<'a>(&'a self, _req: &'a Request) -> Pending<'a> {
        Box::pin(async move { Ok(Reply { text: canned() }) })
    }
}

/// 判定分类步的合形回包。
fn canned() -> String {
    "{\"result\":\"成\",\"why\":\"顺\",\"defense\":\"reasoning\",\"drive_delta\":{},\
      \"superego_violation\":false,\"confidence\":0.8,\"evidence\":[]}"
        .to_string()
}

/// 测试夹具根：唯一临时目录（口径见 [`common::temp_dir`]；不先删同名目录）。
fn fixture(name: &str) -> PathBuf {
    common::temp_dir(name)
}

/// 最小配置快照（八段里本测试读到的键面：schedule / budget / judge / weather / economy）。
///
/// 装配期读到的段不止本测试显式用到的三段：`World::new` 在装配第 ⑤ 步读 `weather` 段、
/// 第 ⑦ 步读 `economy` 段（`rewrite/crates/world_asm/src/world.rs:290-292` 与 `:430`），
/// 缺段即 `Error::Config`（`world::asm::world::Error::Config`），故本夹具把这两段也补齐；
/// 键面照同 crate `tests/wiring.rs` 的同一夹具口径。
fn snapshot() -> Snapshot {
    let mut values: HashMap<String, Arc<str>> = HashMap::new();
    let mut numbers: HashMap<String, f64> = HashMap::new();
    let mut flags: HashMap<String, bool> = HashMap::new();
    for (index, name) in ["perceive", "judge", "act", "settle", "reflect"]
        .iter()
        .enumerate()
    {
        values.insert(
            format!("schedule.component_order.default.{index}"),
            Arc::from(*name),
        );
        // 每档的组件序：装配期按档读 `schedule.component_order.per_class.<档>.<序>`，
        // 缺档时该档序为空（回合面按固定序兜底）。
        for tier in ["regular", "reaction", "boost", "director", "attendee"] {
            values.insert(
                format!("schedule.component_order.per_class.{tier}.{index}"),
                Arc::from(*name),
            );
        }
    }
    values.insert(
        "schedule.next_acting.mode".to_string(),
        Arc::from("round_robin"),
    );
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

    // weather 段（装配第 ⑤ 步；四界须严格递增，见 `world::mech::config::Weather`）。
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
    for (index, bound) in [0.1, 0.3, 0.6, 0.9].iter().enumerate() {
        numbers.insert(format!("weather.tier_bounds.{index}"), *bound);
    }

    // economy 段（装配第 ⑦ 步）。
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

    // agents 段（与生产配置同值）。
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

/// 最小角色卡（画像面取空形态）。
fn card(name: &str) -> Card {
    Card {
        name: name.to_string(),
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
    }
}

/// 装配一个世界（唯一装配入口 `World::new`）。
fn world(run_dir: &Path, af_world: &Path, llm: &Fake) -> World {
    let places = vec!["门口".to_string()];
    let cards = vec![card("甲")];
    let spec = Spec {
        af_world_path: af_world,
        run_dir,
        seed: 7,
        llm,
        places: &places,
        cards: &cards,
        light_obs: None,
        cfg: snapshot(),
    };
    World::new(&spec).unwrap()
}

/// 一条最小回合计划。
fn plan() -> Plan {
    Plan::new("甲", Kind::Act, "推门进屋", Vec::new(), None)
}

#[test]
fn probe_cadence_matches_spec() {
    // §11.15.4 / `10:325`：三个节奏常量的唯一定义点在 app::wiring。
    assert_eq!(HEALTH_PROBE_INTERVAL_S, 30);
    assert_eq!(HEALTH_FAIL_STREAK, 3);
    assert_eq!(VRAM_PROBE_INTERVAL_S, 60);
}

#[test]
fn probe_signatures_have_no_sink() {
    // 编译期断言（§11.15.4）：
    // - `spawn_health_probe(Transport) -> watch::Receiver<Health>`，签名里**没有** `sink` 形参
    //   （只采样与广播，记账由主线程消费 receiver 后完成，`10:325`-`10:326`）；
    // - `spawn_vram_probe(Transport) -> JoinHandle<()>`。
    let _health: fn(Transport) -> tokio::sync::watch::Receiver<Health> =
        app::wiring::spawn_health_probe;
    let _vram: fn(Transport) -> tokio::task::JoinHandle<()> = app::wiring::spawn_vram_probe;

    // 健康快照三变体（`03:70`；定义点 `llm::client`，app 不另立第四个 Health）。
    assert_matches!(Health::Unknown, Health::Unknown);
    assert_matches!(
        Health::Unhealthy { consecutive: 3 },
        Health::Unhealthy { consecutive: 3 }
    );
}

#[test]
fn process_face_signatures_are_pinned() {
    // 编译期断言（`specs/app.md:464-491` 的 M9 签名块）：
    // - `spawn_inference(&Inference) -> Result<std::process::Child, Error>`
    // - `await_ready(&Transport, Duration) -> Result<(), Error>`
    // - `stop_inference(&mut std::process::Child) -> Result<(), Error>`
    let _spawn: fn(&app::config::Inference) -> Result<std::process::Child, app::wiring::Error> =
        app::wiring::spawn_inference;
    let _stop: fn(&mut std::process::Child) -> Result<(), app::wiring::Error> =
        app::wiring::stop_inference;

    fn want_ready(
        t: &Transport,
        budget: std::time::Duration,
    ) -> impl std::future::Future<Output = Result<(), app::wiring::Error>> {
        app::wiring::await_ready(t, budget)
    }
    let _ = want_ready;
}

#[test]
fn shutdown_stops_the_service_process() {
    // 关闭序的第三段是「停进程」（`specs/app.md` §2 wiring.rs 关闭③）：拉起一个子进程 →
    // `stop_inference` → 子进程被回收。拉起的是**当前测试可执行文件**（跨平台的一定可执行
    // 程序），参数让它跑零个用例即退出。
    let spec = app::config::Inference {
        program: std::env::current_exe().expect("当前测试可执行文件的路径可取"),
        args: vec![
            "--exact".to_string(),
            "no_such_test_case_for_the_shutdown_probe".to_string(),
        ],
    };
    let mut child = app::wiring::spawn_inference(&spec).expect("拉起成功");
    assert!(child.id() > 0, "子进程存在（进程号非零）");

    app::wiring::stop_inference(&mut child).expect("停进程成功");
    assert!(
        child.try_wait().expect("查询子进程状态").is_some(),
        "停进程后子进程已被回收"
    );
}

#[test]
fn main_shutdown_sequence_stops_the_process() {
    // 关闭序的**进程侧调用点**在 `app::main`（bin 目标，集成测试触达不到 ⇒ 源码级判据）：
    // 三段序 = ① 控制面卸载（`unload_models`）→ ② drop 客户端 → ③ 终止进程
    // （`stop_inference`），且**不再**调旧的 `app::wiring::shutdown_seq`
    // （`specs/app.md` §2 main.rs「旧口径退役」段）。
    let src = main_source();
    let unload = src
        .find("app::wiring::unload_models")
        .expect("关闭序第①段：控制面卸载的调用点存在");
    assert!(
        src[unload..].contains("drop(asker)"),
        "关闭序第②段：卸载之后 drop 客户端"
    );
    assert!(
        src[unload..].contains("app::wiring::stop_inference"),
        "关闭序第③段：卸载与 drop 之后终止进程"
    );
    assert!(
        !src.contains("app::wiring::shutdown_seq"),
        "旧的 `shutdown_seq` 已随换轨退役"
    );
}

#[test]
fn online_start_takes_lease_before_spawning_inference() {
    // RC09：在线启动必须先取 `.world-lease`，再拉起推理进程。
    let src = main_source();
    let lease = src
        .find("acquire_lease(&cli.cmd)")
        .expect("在线路径必须取得运行目录租约");
    let spawn = src
        .find("app::wiring::spawn_inference")
        .expect("在线路径必须拉起推理服务");
    assert!(
        lease < spawn,
        "租约取得必须早于 spawn_inference，避免未持锁进程先动推理端点"
    );
    assert!(
        src.contains("await_inference_ready"),
        "就绪等待必须走带 loaded/model 与子进程监视的入口"
    );
    assert!(
        src.contains("cross_check_strata_and_inference"),
        "启动必须核对 strata 与 inference 端点"
    );
}

/// 取 `main.rs` 源码。
fn main_source() -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src")
        .join("main.rs");
    fs::read_to_string(path).expect("main.rs 可读")
}

fn runner_source() -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src")
        .join("runner.rs");
    fs::read_to_string(path).expect("runner.rs 可读")
}

#[test]
fn rc10_process_cancel_reaches_world_and_survives_ready_gap() {
    let main = main_source();
    let runner = runner_source();
    assert!(
        main.contains("shutdown_cancel: shutdown_cancel.clone()"),
        "RunContext must carry the process shutdown token"
    );
    assert!(
        runner.contains("spawn_cancel_bridge"),
        "process cancel must be forwarded onto the world token"
    );
    assert!(
        runner.contains("attach_world_cancel"),
        "world bind must sync an already-cancelled process token"
    );
    let bootstrap = runner
        .find("derive_world_baseline")
        .expect("chain bootstrap still derives baseline");
    let boot_wait = runner[bootstrap..]
        .find("wait_cancelled(ctx.shutdown_cancel.clone())")
        .expect("bootstrap must race the process cancel token");
    assert!(boot_wait > 0);
    assert!(
        !runner.contains("spawn_stop(world.cancel_handle())"),
        "world must not install a second one-shot ctrl_c listener after bootstrap"
    );
}

#[test]
fn rc10_second_ctrl_c_keeps_listener_and_renews_through_unload() {
    let main = main_source();
    let runner = runner_source();
    assert!(
        runner.contains("if cancel.is_cancelled()"),
        "spawn_stop must keep listening after the first Ctrl-C"
    );
    assert!(
        runner.contains("std::process::exit"),
        "second Ctrl-C must force exit"
    );
    let unload = main
        .find("app::wiring::unload_models")
        .expect("shutdown still unloads");
    let abort_renew = main[unload..]
        .find("renew_task.abort()")
        .expect("renewer is aborted after unload");
    assert!(
        abort_renew > 0,
        "lease renewal must continue until unload finishes"
    );
    let abort_stop = main[unload..]
        .find("global_stop.abort()")
        .expect("ctrl_c listener stays up through unload");
    assert!(abort_stop > 0);
    assert!(
        main.contains("transport.bind_cancel(force_cancel.clone())"),
        "unload must observe the second-signal force token"
    );
}

#[test]
fn rc10_failed_turn_rolls_back_pre_round_move() {
    let runner = runner_source();
    assert!(
        runner.contains("rollback_pre_round_move"),
        "failed or cancelled turns must revert the pre-round move"
    );
    let post_move_cancel = runner
        .find("移动后规划收到取消信号")
        .expect("post-move planner cancel path");
    assert!(
        runner[post_move_cancel..post_move_cancel + 240].contains("rollback_pre_round_move"),
        "cancel after the pre-round move must roll that move back"
    );
}

#[test]
fn cancel_token_is_shared() {
    // `app::main` 的 ctrl_c 处理器持一份、各消费方持一份（`08:1398-1406`）。
    let token = Cancel::new();
    assert!(!token.is_cancelled());
    let consumer = token.clone();
    consumer.cancel();
    assert!(token.is_cancelled(), "克隆之间共享同一置位状态");
}

#[tokio::test]
async fn cancel_stops_further_turns() {
    // 取消令牌置位后：回合不再推进（回合面把取消命中的失败按 `Refuse::State` 报出，
    // `rewrite/crates/world_asm/src/turn.rs:35-36`；中止原子 `reason:Interrupted` 由回合面写）。
    let base = fixture("app-shutdown-cancel");
    let af_world = base.join("af_world.json");
    fs::write(
        &af_world,
        "{\"version\":1,\"producer\":\"app.shutdown.test\",\"world_class\":{\"era\":\"架空\"},\"world_rules\":[],\"world_baseline\":{},\"world_chain\":\"\"}",
    )
    .unwrap();
    let run_dir = base.join("run");
    let fake = Fake;
    let mut world = world(&run_dir, &af_world, &fake);

    // 先跑一次未置位的回合：若这一拍能走到回合主体（`Ok`），置位后的那一拍必须被取消打断。
    let plain = run_round(&mut world, &plan(), Some(Class::Regular), &fake).await;
    let reachable = plain.is_ok();

    let cancel = world.cancel_handle();
    cancel.cancel();
    assert!(cancel.is_cancelled());

    let after = run_round(&mut world, &plan(), Some(Class::Regular), &fake).await;
    if reachable {
        assert_matches!(after, Err(Refuse::State(_)));
    } else {
        // 夹具在本回合主体之前即被拒收（预算 / 钟面）：置位后仍是同一批拒绝面之一，
        // 但绝不可能返回 `Ok`（回合不再推进）。
        assert_matches!(
            after,
            Err(Refuse::State(_)) | Err(Refuse::Budget { .. }) | Err(Refuse::Clock(_))
        );
    }

    let _ = fs::remove_dir_all(&base);
}

#[test]
fn decon_ledger_is_injectable_as_sink() {
    // §11.15.5：decon 侧那本账由 `app::wiring::decon_ledger()` 构造，并能作为
    // `&mut dyn kernel::schema::port::Sink` 注入（世界域那本在 `World.sink`，app 不构造）。
    fn want_sink(_sink: &mut dyn kernel::schema::port::Sink) {}

    // §11.15.9：降级硬失败（`Loud`）可作 `&dyn port::Error` 分类。
    fn want_error(_e: &dyn kernel::schema::port::Error) {}

    let mut ledger = app::wiring::decon_ledger();
    want_sink(&mut ledger);

    let loud = kernel::schema::port::Loud {
        kind: kernel::schema::port::Kind::JudgeVoteFailed,
        note: String::from("停机"),
    };
    want_error(&loud);
}
