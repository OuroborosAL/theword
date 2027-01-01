//! Phase 3 故障注入与恢复验收矩阵。
//!
//! 覆盖 4 大场景：
//! 1. `events.jsonl` 尾部截断/垃圾字节容错（`inspect_run_dir` + `scan_run_dir` + `check-run-dir` CLI）；
//! 2. `judge_cache.jsonl` 损坏尾行容错 + 超限轮转 `.bak`；
//! 3. 真实 3 回合检查点 `rewind_to_turn` 回滚到第 1 回合（`--force` 闸、备份目录、`meta.json`、`audit/rollback.jsonl`、回滚后 `resume` 续跑）；
//! 4. 并发 `acquire_round_lock` 抢锁互斥 + 过期锁 `.takeover` 接管唯一赢家断言。

#![expect(clippy::expect_used, reason = "测试")]

use std::fs;
use std::path::Path;
use std::process::Command as Spawn;
use std::sync::{Arc, Barrier};

use app::inspect::{InspectFilter, inspect_run_dir};
use app::rewind::rewind_to_turn;
use app::roundlock::{DEFAULT_TTL_MS, Error as LockError, Lease, Owner, acquire_round_lock};
use app::scaffold::init_project;
use app::wiring::{Args, build_world, llm_ask_port, rotate_judge_cache_if_oversized};
use kernel::schema::port::{Ask, Pending, Reply, Request};
use world::asm::engine::{resume, run_round};
use world::asm::turn::{Kind, Plan};

mod common;

struct StubAsk;

impl Ask for StubAsk {
    fn ask<'a>(&'a self, _req: &'a Request) -> Pending<'a> {
        Box::pin(async move {
            Ok(Reply {
                text: "ok".to_string(),
            })
        })
    }
}

/// `World::new` 对在档但缺 10 键的 `sight.yaml` fail-closed；测试在 `run_dir` 放完整档，
/// 避免脚手架残件挡住装配。
fn write_complete_sight_yaml(run_dir: &Path) {
    fs::write(
        run_dir.join("sight.yaml"),
        "light_decay: 0.80\nlight_min: 0.05\nfog_k: 0.32\ndust_block: 225\ndaylight_default: 0.55\ndark_light: 0.12\nsight_range: 60\nhear_radius: 12.0\nfloor_weight: 3.0\nsight_dust_damp: 0.85\n",
    )
    .expect("write complete sight.yaml");
}

fn strata_cfg() -> llm::client::Config {
    serde_json::from_str(
        r#"{
            "scheme": "http",
            "host": "127.0.0.1",
            "port": 1,
            "timeout_s": 5,
            "allow_hosts": ["127.0.0.0/8"]
        }"#,
    )
    .expect("valid strata config")
}

/// 场景 1：`events.jsonl` 尾部截断与垃圾字节后，`inspect` 与 `check-run-dir` 容错不 panic 并准确报出 `corrupt` 计数。
#[test]
fn scenario1_truncated_events_tail_is_reported_cleanly() {
    let dir = common::temp_dir("fi-events-tail");
    let mut log = kernel::store::eventlog::Log::open(&dir).expect("open event log");
    log.append(&kernel::schema::model::Event {
        eid: 0,
        kind: kernel::schema::consts::Axis::Act.as_str().to_string(),
        who: vec!["甲".to_string()],
        when: kernel::schema::model::When {
            turn: 1,
            hour: Some(8.0),
            tick: 0,
            day: Some(0),
        },
        r#where: "茶馆".to_string(),
        text: "喝茶".to_string(),
        cause_eid: None,
        successors: Vec::new(),
        dependencies: Vec::new(),
        is_major: Some(false),
        death: Some(false),
    })
    .expect("append valid event");
    drop(log);

    let events_path = dir.join("events.jsonl");
    let mut payload = fs::read_to_string(&events_path).expect("read valid events");
    payload.push_str("{\"eid\":2,\"kind\":\"act\",\"trun\nNOT_JSON_GARBAGE\n");
    fs::write(&events_path, payload).expect("append corrupt tail");

    let inspected = inspect_run_dir(&dir, &InspectFilter::default()).expect("inspect succeeds");
    assert_eq!(inspected.total_events, 1);
    assert_eq!(inspected.corrupt_event_rows, 2);

    let reports = kernel::store::diagnostics::scan_run_dir(&dir).expect("scan_run_dir succeeds");
    let ev = reports
        .iter()
        .find(|(name, _)| name.contains("events"))
        .map(|(_, r)| r)
        .expect("events report present");
    assert_eq!(ev.corrupt, 2);
    assert!(ev.first_bad_byte_offset.is_some());

    let output = Spawn::new(env!("CARGO_BIN_EXE_app"))
        .args(["check-run-dir", "--run-dir"])
        .arg(&dir)
        .output()
        .expect("run check-run-dir binary");
    assert_eq!(output.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("corrupt=2"), "stdout: {stdout}");

    let _ = fs::remove_dir_all(&dir);
}

/// `check-run-dir` 对缺失的 `run_dir` 必须 fail-closed，不得把缺目录装成空扫描成功。
#[test]
fn check_run_dir_missing_path_fails_closed() {
    let base = common::temp_dir("fi-missing-run-dir");
    let missing = base.join("no-such-run");
    assert!(!missing.exists());

    assert!(
        kernel::store::diagnostics::scan_run_dir(&missing).is_err(),
        "missing run_dir must not scan as empty success"
    );

    let output = Spawn::new(env!("CARGO_BIN_EXE_app"))
        .args(["check-run-dir", "--run-dir"])
        .arg(&missing)
        .output()
        .expect("run check-run-dir binary");
    assert_ne!(
        output.status.code(),
        Some(0),
        "missing run_dir must exit non-zero; stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );

    let _ = fs::remove_dir_all(&base);
}

/// 场景 2：`judge_cache.jsonl` 损坏尾行容错跳过；超限缓存文件轮转为 `.bak`。
#[test]
fn scenario2_judge_cache_corrupt_tail_and_rotation() {
    let dir = common::temp_dir("fi-judge-cache");
    let cache_path = dir.join("judge_cache.jsonl");

    // 先由真实 Cache 创建合规头行，再追加损坏尾行。
    let initial = llm_ask_port(&strata_cfg())
        .expect("build asker")
        .with_model("test".to_string())
        .with_judge_cache(&cache_path)
        .expect("create cache header");
    drop(initial);

    let mut content = fs::read_to_string(&cache_path).expect("read header");
    content.push_str("{truncated json row\nGARBAGE\n");
    fs::write(&cache_path, content).expect("append corrupt tail");

    let reopened = llm_ask_port(&strata_cfg())
        .expect("build asker 2")
        .with_model("test".to_string())
        .with_judge_cache(&cache_path)
        .expect("reopen cache skipping corrupt tail");
    drop(reopened);

    // 写入 > 1 MiB 文件并验证 rotate_judge_cache_if_oversized(path, 1) 轮转为 `.bak`。
    let oversized = "x".repeat(1024 * 1024 + 64);
    fs::write(&cache_path, oversized).expect("write oversized cache");
    assert!(
        rotate_judge_cache_if_oversized(&cache_path, 1).expect("rotate"),
        "oversized cache must rotate"
    );
    assert!(!cache_path.exists());
    assert!(dir.join("judge_cache.jsonl.bak").is_file());
    assert!(
        !rotate_judge_cache_if_oversized(&cache_path, 1).expect("rotate absent"),
        "absent cache must not rotate"
    );

    let _ = fs::remove_dir_all(&dir);
}

/// 场景 3：真实 3 回合检查点 `rewind_to_turn` 回滚到第 1 回合、校验 `meta.json`/备份目录/`audit/rollback.jsonl`，并验证之后可继续 `resume` 推进。
#[tokio::test]
async fn scenario3_rewind_three_round_checkpoints_and_resume() {
    let base = common::temp_dir("fi-rewind");
    let run_dir = base.join("run");
    let cfg_dir = base.join("configs");
    init_project(&run_dir, &cfg_dir, None, true).expect("init scaffold");
    write_complete_sight_yaml(&run_dir);
    let cfg = app::config::load(&cfg_dir).expect("load config");

    let stub = StubAsk;
    let mut world = build_world(
        &Args {
            run_dir: run_dir.clone(),
            seed: 123,
            config: cfg.worldsim,
        },
        &stub,
    )
    .expect("build world");

    let mut turns = Vec::new();
    for (actor, act) in [
        ("沈砚", "查看账本"),
        ("周衡", "走过街口"),
        ("沈砚", "整理线索"),
    ] {
        let plan = Plan::new(actor, Kind::Act, act, Vec::new(), None);
        let summary = run_round(&mut world, &plan, None, &stub)
            .await
            .expect("run round");
        world
            .save_checkpoint(summary.turn)
            .expect("save checkpoint");
        turns.push(summary.turn);
    }
    assert_eq!(turns, vec![1, 2, 3]);
    drop(world);

    let snap_dir = world::asm::world::snapshot_dir(&run_dir);
    assert!(snap_dir.join("checkpoint-1-1.json").is_file());
    assert!(snap_dir.join("checkpoint-1-2.json").is_file());
    assert!(snap_dir.join("checkpoint-1-3.json").is_file());

    // 未传 force 且存在后续检查点时拒绝，且文件未被移动。
    assert!(rewind_to_turn(&run_dir, 1, false).is_err());
    assert!(snap_dir.join("checkpoint-1-2.json").is_file());
    assert!(snap_dir.join("checkpoint-1-3.json").is_file());

    // 传入 force 后安全移动后续检查点到可恢复备份目录并更新 meta.json + audit/rollback.jsonl。
    let rep = rewind_to_turn(&run_dir, 1, true).expect("rewind to turn 1");
    assert_eq!(rep.from_round, 3);
    assert_eq!(rep.to_round, 1);
    assert_eq!(rep.checkpoint_file, "checkpoint-1-1.json");
    assert_eq!(rep.backed_up_count, 2);

    let backup_dir = rep.backup_dir.expect("backup_dir must be populated");
    assert!(backup_dir.join("meta.json").is_file());
    assert!(backup_dir.join("checkpoint-1-2.json").is_file());
    assert!(backup_dir.join("checkpoint-1-3.json").is_file());
    assert!(snap_dir.join("checkpoint-1-1.json").is_file());
    assert!(!snap_dir.join("checkpoint-1-2.json").exists());
    assert!(!snap_dir.join("checkpoint-1-3.json").exists());

    // meta.json 指纹必须与目标检查点一致。
    let meta: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(snap_dir.join("meta.json")).expect("read meta"))
            .expect("parse meta");
    let cp1: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(snap_dir.join("checkpoint-1-1.json")).expect("read cp1"),
    )
    .expect("parse cp1");
    assert_eq!(meta.get("head_fingerprint"), cp1.get("head_fingerprint"));
    assert_eq!(meta.get("created_wall"), cp1.get("created_wall"));

    // audit/rollback.jsonl 必须含 ckpt_restore 与起止回合信息，且 check_rollback 能对上该行。
    let rollback_text =
        fs::read_to_string(run_dir.join("audit").join("rollback.jsonl")).expect("read rollback");
    assert!(rollback_text.contains("\"ckpt_restore\""));
    assert!(rollback_text.contains("from_round=3"));
    assert!(rollback_text.contains("to_round=1"));
    assert!(rollback_text.contains("checkpoint-1-1.json"));
    world::mech::audit::Audit::new(&run_dir)
        .check_rollback(
            1,
            &[world::mech::audit::Action {
                kind: "ckpt_restore".to_string(),
                target: "checkpoint-1-1.json".to_string(),
            }],
        )
        .expect("check_rollback must pass after successful rewind");

    let events_after = fs::read_to_string(run_dir.join("events.jsonl")).unwrap_or_default();
    let event_turns: Vec<i64> = events_after
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .filter_map(|row| row.get("when")?.get("turn")?.as_i64())
        .collect();
    assert!(
        event_turns.iter().all(|turn| *turn <= 1),
        "rewind must truncate events after turn 1, got {event_turns:?}"
    );
    assert!(
        snap_dir.join("checkpoint-1-1.json.cut.json").is_file(),
        "target checkpoint must keep its cut sidecar"
    );

    // 回滚后可正常 resume 到 round 1 并继续推进 round 2。
    let mut resumed = resume(&run_dir, &stub).await.expect("resume after rewind");
    assert_eq!(resumed.turn(), 1);
    let cont_plan = Plan::new("周衡", Kind::Act, "重新调查", Vec::new(), None);
    let cont_summary = run_round(&mut resumed, &cont_plan, None, &stub)
        .await
        .expect("continue after rewind");
    assert_eq!(cont_summary.turn, 2);
    resumed
        .save_checkpoint(cont_summary.turn)
        .expect("save continued checkpoint");
    drop(resumed);

    let _ = fs::remove_dir_all(&snap_dir);
    let _ = fs::remove_dir_all(&base);
}

/// 回滚后即使把更新的检查点档拷回目录，`resume` 仍须按 `meta.json` 选目标档。
#[tokio::test]
async fn rewind_resume_honors_meta_over_copied_newer_archive() {
    let base = common::temp_dir("fi-rewind-meta");
    let run_dir = base.join("run");
    let cfg_dir = base.join("configs");
    init_project(&run_dir, &cfg_dir, None, true).expect("init scaffold");
    write_complete_sight_yaml(&run_dir);
    let cfg = app::config::load(&cfg_dir).expect("load config");

    let stub = StubAsk;
    let mut world = build_world(
        &Args {
            run_dir: run_dir.clone(),
            seed: 123,
            config: cfg.worldsim,
        },
        &stub,
    )
    .expect("build world");

    for (actor, act) in [("沈砚", "查看账本"), ("周衡", "走过街口")] {
        let plan = Plan::new(actor, Kind::Act, act, Vec::new(), None);
        let summary = run_round(&mut world, &plan, None, &stub)
            .await
            .expect("run round");
        world
            .save_checkpoint(summary.turn)
            .expect("save checkpoint");
    }
    drop(world);

    let snap_dir = world::asm::world::snapshot_dir(&run_dir);
    let newer = fs::read(snap_dir.join("checkpoint-1-2.json")).expect("read newer archive");
    rewind_to_turn(&run_dir, 1, true).expect("rewind to turn 1");
    fs::write(snap_dir.join("checkpoint-1-2.json"), newer).expect("copy newer archive back");

    let resumed = resume(&run_dir, &stub).await.expect("resume honors meta");
    assert_eq!(resumed.turn(), 1);
    drop(resumed);

    let _ = fs::remove_dir_all(&snap_dir);
    let _ = fs::remove_dir_all(&base);
}

/// 场景 4：并发 `acquire_round_lock` 抢锁互斥 + 过期锁 `.takeover` 接管唯一赢家断言。
#[test]
fn scenario4_concurrent_round_lock_and_stale_takeover() {
    let dir = common::temp_dir("fi-roundlock-race");
    let lock_path = Arc::new(dir.join(".world-lease"));
    let threads = 8usize;

    // 4a. 竞争新建锁：严格只有 1 个赢家，其余全部 Err(Held)。
    let barrier = Arc::new(Barrier::new(threads));
    let mut handles = Vec::with_capacity(threads);
    for _ in 0..threads {
        let path = Arc::clone(&lock_path);
        let gate = Arc::clone(&barrier);
        handles.push(std::thread::spawn(move || {
            gate.wait();
            match acquire_round_lock(&path) {
                Ok(lock) => Ok(lock),
                Err(LockError::Held { .. }) => Err("held"),
                Err(_) => Err("other"),
            }
        }));
    }
    let mut winners = Vec::new();
    let mut held_count = 0usize;
    for h in handles {
        match h.join().expect("thread join") {
            Ok(lock) => winners.push(lock),
            Err("held") => held_count += 1,
            Err(other) => {
                // 在极短创建窗口下允许读到半写入的 Unreadable，但不应出现多赢家。
                let _ = other;
            }
        }
    }
    assert_eq!(winners.len(), 1, "must have exactly one lock winner");
    assert!(held_count >= 1 || threads == 1);
    drop(winners);

    // 4b. 写入过期锁，并发触发 `.takeover` 接管：严格只有 1 个赢家。
    let stale = Lease {
        owner: Owner {
            pid: 999_999,
            token: "expired-token".to_string(),
        },
        expires_at_ms: 1,
        ttl_ms: DEFAULT_TTL_MS,
    };
    fs::write(
        lock_path.as_ref(),
        serde_json::to_string(&stale).expect("serialize stale"),
    )
    .expect("write stale lock");

    let barrier2 = Arc::new(Barrier::new(threads));
    let mut handles2 = Vec::with_capacity(threads);
    for _ in 0..threads {
        let path = Arc::clone(&lock_path);
        let gate = Arc::clone(&barrier2);
        handles2.push(std::thread::spawn(move || {
            gate.wait();
            acquire_round_lock(&path)
        }));
    }
    let mut takeover_winners = Vec::new();
    for h in handles2 {
        if let Ok(lock) = h.join().expect("join takeover thread") {
            takeover_winners.push(lock);
        }
    }
    assert_eq!(
        takeover_winners.len(),
        1,
        "stale takeover must elect exactly one winner"
    );
    assert_ne!(takeover_winners[0].lease.owner.token, "expired-token");
    drop(takeover_winners);

    let _ = fs::remove_dir_all(&dir);
}

/// RC17 leftover：`--verify-only` 必须在钟/事件跨度不一致时失败，成功时报告 turn/day。
#[tokio::test]
async fn export_verify_only_fails_on_clock_event_span_mismatch() {
    let base = common::temp_dir("fi-export-verify-clock");
    let run_dir = base.join("run");
    let cfg_dir = base.join("configs");
    init_project(&run_dir, &cfg_dir, None, true).expect("init scaffold");
    write_complete_sight_yaml(&run_dir);
    let cfg = app::config::load(&cfg_dir).expect("load config");

    let stub = StubAsk;
    let mut world = build_world(
        &Args {
            run_dir: run_dir.clone(),
            seed: 17,
            config: cfg.worldsim,
        },
        &stub,
    )
    .expect("build world");
    let plan = Plan::new("沈砚", Kind::Act, "查看账本", Vec::new(), None);
    run_round(&mut world, &plan, None, &stub)
        .await
        .expect("run round");
    let live_turn = world.turn();
    let live_day = world.day();
    drop(world);

    let mut ledger = app::wiring::decon_ledger();
    let pack_path = app::wiring::export_material_pack(&run_dir, &mut ledger)
        .expect("export pack")
        .expect("pack path");

    let ok = Spawn::new(env!("CARGO_BIN_EXE_app"))
        .args(["export", "--run-dir"])
        .arg(&run_dir)
        .arg("--verify-only")
        .output()
        .expect("run verify-only");
    let stdout = String::from_utf8_lossy(&ok.stdout);
    assert_eq!(
        ok.status.code(),
        Some(0),
        "consistent pack must verify; stderr={} stdout={stdout}",
        String::from_utf8_lossy(&ok.stderr)
    );
    assert!(
        stdout.contains(&format!("turn={live_turn}")),
        "verify-only must report clock turn, got: {stdout}"
    );
    assert!(
        stdout.contains(&format!("day={live_day}")),
        "verify-only must report clock day, got: {stdout}"
    );

    let mut pack: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&pack_path).expect("read pack"))
            .expect("pack json");
    pack["clock"]["turn"] = serde_json::json!(0);
    pack["world_state"]["turn"] = serde_json::json!(0);
    if let Some(clock) = pack.pointer_mut("/world_state/entries/clock/value") {
        clock["turn"] = serde_json::json!(0);
    }
    fs::write(
        &pack_path,
        serde_json::to_string(&pack).expect("serialize mismatched pack"),
    )
    .expect("write mismatched pack");

    let bad = Spawn::new(env!("CARGO_BIN_EXE_app"))
        .args(["export", "--run-dir"])
        .arg(&run_dir)
        .arg("--verify-only")
        .output()
        .expect("run verify-only mismatch");
    assert_ne!(
        bad.status.code(),
        Some(0),
        "clock/event span mismatch must fail verify-only; stdout={} stderr={}",
        String::from_utf8_lossy(&bad.stdout),
        String::from_utf8_lossy(&bad.stderr)
    );

    let snap_dir = world::asm::world::snapshot_dir(&run_dir);
    let _ = fs::remove_dir_all(&snap_dir);
    let _ = fs::remove_dir_all(&base);
}

/// 带检查点的 inject 也必须装载 worldsim；缺件不得跳过配置闸。
#[tokio::test]
async fn inject_with_checkpoint_requires_worldsim_load() {
    let base = common::temp_dir("fi-inject-worldsim");
    let run_dir = base.join("run");
    let cfg_dir = base.join("configs");
    init_project(&run_dir, &cfg_dir, None, true).expect("init scaffold");
    write_complete_sight_yaml(&run_dir);
    let cfg = app::config::load(&cfg_dir).expect("load config");

    let stub = StubAsk;
    let mut world = build_world(
        &Args {
            run_dir: run_dir.clone(),
            seed: 3,
            config: cfg.worldsim,
        },
        &stub,
    )
    .expect("build world");
    world.save_checkpoint(0).expect("save checkpoint");
    drop(world);

    fs::remove_file(cfg_dir.join("worldsim").join("worldsim.yaml")).expect("remove worldsim");
    let output = Spawn::new(env!("CARGO_BIN_EXE_app"))
        .args(["inject", "--run-dir"])
        .arg(&run_dir)
        .args(["--config-dir"])
        .arg(&cfg_dir)
        .args(["--actor", "沈砚", "--text", "城门戒严"])
        .output()
        .expect("run inject");
    assert_ne!(
        output.status.code(),
        Some(0),
        "inject with checkpoint must fail when worldsim is missing; stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );

    let snap_dir = world::asm::world::snapshot_dir(&run_dir);
    let _ = fs::remove_dir_all(&snap_dir);
    let _ = fs::remove_dir_all(&base);
}

/// 截断的 `judge.steps` 必须让 `snapshot()` / 配置装载失败，resume 不得带着残链继续。
#[test]
fn truncated_judge_steps_fail_config_load() {
    let base = common::temp_dir("fi-judge-steps");
    let run_dir = base.join("run");
    let cfg_dir = base.join("configs");
    init_project(&run_dir, &cfg_dir, None, true).expect("init scaffold");
    let worldsim = cfg_dir.join("worldsim").join("worldsim.yaml");
    let text = fs::read_to_string(&worldsim).expect("read worldsim");
    let truncated = text.replace(
        "    - classify\n    - cause\n    - consequences\n    - agency\n",
        "    - classify\n",
    );
    assert_ne!(truncated, text, "scaffold judge.steps must be rewritten");
    fs::write(&worldsim, truncated).expect("write truncated steps");
    assert!(
        app::config::load(&cfg_dir).is_err(),
        "truncated judge.steps must fail config load"
    );
    let _ = fs::remove_dir_all(&base);
}

/// RC09：不可读锁与残留 `.takeover` 必须能恢复，不得永久 Unreadable。
#[test]
fn rc09_unreadable_lock_and_leftover_takeover_recover() {
    let dir = common::temp_dir("fi-rc09-lock-recover");
    let lock_path = dir.join(".world-lease");
    fs::write(&lock_path, "not-a-lease").expect("write unreadable lock");
    let recovered = acquire_round_lock(&lock_path).expect("unreadable lock must be recoverable");
    drop(recovered);

    let stale = Lease {
        owner: Owner {
            pid: 999_999,
            token: "expired-token".to_string(),
        },
        expires_at_ms: 1,
        ttl_ms: DEFAULT_TTL_MS,
    };
    fs::write(
        &lock_path,
        serde_json::to_string(&stale).expect("serialize stale"),
    )
    .expect("write stale lock");
    let takeover = dir.join(".world-lease.takeover");
    fs::write(&takeover, "leftover").expect("write leftover takeover");

    let taken = acquire_round_lock(&lock_path).expect("leftover takeover must not block recovery");
    assert_ne!(taken.lease.owner.token, "expired-token");
    drop(taken);
    let _ = fs::remove_dir_all(&dir);
}

/// RC09：rewind / export / init 在他人持有租约时必须失败。
#[test]
fn rc09_mutating_offline_commands_require_lease() {
    let base = common::temp_dir("fi-rc09-offline-lease");
    let run_dir = base.join("run");
    let cfg_dir = base.join("configs");
    init_project(&run_dir, &cfg_dir, None, true).expect("init scaffold");
    let held = acquire_round_lock(&run_dir.join(".world-lease")).expect("hold lease");

    let rewind = Spawn::new(env!("CARGO_BIN_EXE_app"))
        .args(["rewind", "--run-dir"])
        .arg(&run_dir)
        .args(["--to-turn", "0", "--force"])
        .output()
        .expect("run rewind");
    assert_ne!(
        rewind.status.code(),
        Some(0),
        "rewind must fail while lease is held; stderr={}",
        String::from_utf8_lossy(&rewind.stderr)
    );

    let export = Spawn::new(env!("CARGO_BIN_EXE_app"))
        .args(["export", "--run-dir"])
        .arg(&run_dir)
        .output()
        .expect("run export");
    assert_ne!(
        export.status.code(),
        Some(0),
        "export must fail while lease is held; stderr={}",
        String::from_utf8_lossy(&export.stderr)
    );

    let init = Spawn::new(env!("CARGO_BIN_EXE_app"))
        .args(["init", "--run-dir"])
        .arg(&run_dir)
        .args(["--config-dir"])
        .arg(&cfg_dir)
        .arg("--force")
        .output()
        .expect("run init");
    assert_ne!(
        init.status.code(),
        Some(0),
        "init must fail while lease is held; stderr={}",
        String::from_utf8_lossy(&init.stderr)
    );

    drop(held);
    let _ = fs::remove_dir_all(&base);
}

/// RC09：strata 端口与 inference `--port` 不一致时，chain 必须在拉起推理前失败。
#[test]
fn rc09_chain_rejects_strata_inference_port_mismatch() {
    let base = common::temp_dir("fi-rc09-endpoint");
    let run_dir = base.join("run");
    let cfg_dir = base.join("configs");
    init_project(&run_dir, &cfg_dir, None, true).expect("init scaffold");
    fs::write(
        cfg_dir.join("inference.toml"),
        "[inference]\nprogram = \"flint-server\"\nargs = [\"--model\", \"qwen3-4b\", \"--port\", \"8081\"]\n",
    )
    .expect("rewrite inference port");

    let output = Spawn::new(env!("CARGO_BIN_EXE_app"))
        .args(["chain", "--run-dir"])
        .arg(&run_dir)
        .args(["--config-dir"])
        .arg(&cfg_dir)
        .args(["--turns", "1"])
        .output()
        .expect("run chain");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        output.status.code(),
        Some(2),
        "endpoint mismatch must exit config; stderr={stderr}"
    );
    assert!(
        stderr.contains("端点不一致") || stderr.contains("8081"),
        "mismatch diagnostic must mention the endpoint; stderr={stderr}"
    );
    let _ = fs::remove_dir_all(&base);
}
