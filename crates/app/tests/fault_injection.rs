//! Phase 3 故障注入与恢复验收矩阵。
//!
//! 覆盖 4 大场景：
//! 1. `events.jsonl` 尾部截断/垃圾字节容错（`inspect_run_dir` + `scan_run_dir` + `check-run-dir` CLI）；
//! 2. `judge_cache.jsonl` 损坏尾行容错 + 超限轮转 `.bak`；
//! 3. 真实 3 回合检查点 `rewind_to_turn` 回滚到第 1 回合（`--force` 闸、备份目录、`meta.json`、`audit/rollback.jsonl`、回滚后 `resume` 续跑）；
//! 4. 并发 `acquire_round_lock` 抢锁互斥 + 过期锁 `.takeover` 接管唯一赢家断言。

#![expect(clippy::expect_used, reason = "测试")]

use std::fs;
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

    // audit/rollback.jsonl 必须含 ckpt_restore 与起止回合信息。
    let rollback_text =
        fs::read_to_string(run_dir.join("audit").join("rollback.jsonl")).expect("read rollback");
    assert!(rollback_text.contains("\"ckpt_restore\""));
    assert!(rollback_text.contains("from_round=3"));
    assert!(rollback_text.contains("to_round=1"));
    assert!(rollback_text.contains("checkpoint-1-1.json"));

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
