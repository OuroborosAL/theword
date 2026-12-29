//! 回滚审计核对：`rewind_to_turn` 落 `ckpt_restore` 行后必须经 `Audit::check_rollback`
//! 对账；核对失败则 rewind fail-closed，且不得切换 `meta.json`。

#![expect(clippy::expect_used, reason = "测试")]

use std::fs;
use std::path::Path;

use app::rewind::rewind_to_turn;
use app::scaffold::init_project;
use app::wiring::{Args, build_world};
use kernel::schema::port::{Ask, Pending, Reply, Request};
use world::asm::engine::run_round;
use world::asm::turn::{Kind, Plan};
use world::mech::audit::{Action, Audit};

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

fn write_complete_sight_yaml(run_dir: &Path) {
    fs::write(
        run_dir.join("sight.yaml"),
        "light_decay: 0.80\nlight_min: 0.05\nfog_k: 0.32\ndust_block: 225\ndaylight_default: 0.55\ndark_light: 0.12\nsight_range: 60\nhear_radius: 12.0\nfloor_weight: 3.0\nsight_dust_damp: 0.85\n",
    )
    .expect("write complete sight.yaml");
}

async fn seed_three_round_run(tag: &str) -> (std::path::PathBuf, std::path::PathBuf) {
    let base = common::temp_dir(tag);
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
    }
    drop(world);
    (base, run_dir)
}

fn ckpt_restore_action(checkpoint_file: &str) -> Action {
    Action {
        kind: "ckpt_restore".to_string(),
        target: checkpoint_file.to_string(),
    }
}

/// 成功 rewind 仍写入 `audit/rollback.jsonl`，且 `check_rollback` 对得上该行。
#[tokio::test]
async fn successful_rewind_writes_rollback_and_check_rollback_passes() {
    let (base, run_dir) = seed_three_round_run("rewind-audit-ok").await;
    let snap_dir = world::asm::world::snapshot_dir(&run_dir);

    let report = rewind_to_turn(&run_dir, 1, true).expect("rewind to turn 1");
    assert_eq!(report.to_round, 1);
    assert_eq!(report.checkpoint_file, "checkpoint-1-1.json");

    let rollback_path = run_dir.join("audit").join("rollback.jsonl");
    let rollback_text = fs::read_to_string(&rollback_path).expect("read rollback.jsonl");
    assert!(
        rollback_text.contains("\"ckpt_restore\""),
        "rollback.jsonl must contain ckpt_restore: {rollback_text}"
    );
    assert!(
        rollback_text.contains("checkpoint-1-1.json"),
        "rollback.jsonl must name the restored checkpoint: {rollback_text}"
    );

    Audit::new(&run_dir)
        .check_rollback(1, &[ckpt_restore_action("checkpoint-1-1.json")])
        .expect("check_rollback must pass for the row rewind wrote");

    let _ = fs::remove_dir_all(&snap_dir);
    let _ = fs::remove_dir_all(&base);
}

/// 既有回滚账无法对账时，rewind 必须失败，且不得切换 `meta.json` 或移走后续检查点。
#[tokio::test]
async fn rewind_fails_closed_when_rollback_audit_cannot_be_checked() {
    let (base, run_dir) = seed_three_round_run("rewind-audit-fail").await;
    let snap_dir = world::asm::world::snapshot_dir(&run_dir);
    let meta_path = snap_dir.join("meta.json");
    let meta_before = fs::read_to_string(&meta_path).expect("read meta before rewind");

    let audit_dir = run_dir.join("audit");
    fs::create_dir_all(&audit_dir).expect("create audit dir");
    fs::write(audit_dir.join("rollback.jsonl"), "{not-a-rollback-row\n")
        .expect("seed unreadable rollback.jsonl");

    let err = rewind_to_turn(&run_dir, 1, true).expect_err("rewind must fail closed");
    assert!(
        err.contains("verify rollback audit entry"),
        "rewind must fail at check_rollback, got: {err}"
    );

    let meta_after = fs::read_to_string(&meta_path).expect("read meta after failed rewind");
    assert_eq!(
        meta_after, meta_before,
        "failed rewind must not switch meta.json"
    );
    assert!(
        snap_dir.join("checkpoint-1-2.json").is_file(),
        "failed rewind must leave later checkpoints in place"
    );
    assert!(
        snap_dir.join("checkpoint-1-3.json").is_file(),
        "failed rewind must leave later checkpoints in place"
    );

    let _ = fs::remove_dir_all(&snap_dir);
    let _ = fs::remove_dir_all(&base);
}
