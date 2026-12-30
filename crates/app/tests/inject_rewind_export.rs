//! CLI `inject` / `rewind` 成功后必须重导出 `material_pack.json`，观察者才能读到新事件与回退后的回合。

#![expect(clippy::expect_used, reason = "测试")]
#![expect(clippy::unwrap_used, reason = "测试")]

use std::fs;
use std::path::Path;
use std::process::Command as Spawn;

mod common;

fn binary() -> &'static str {
    env!("CARGO_BIN_EXE_app")
}

fn run_app(cwd: &Path, args: &[&str]) -> std::process::Output {
    Spawn::new(binary())
        .current_dir(cwd)
        .args(args)
        .output()
        .expect("spawn app")
}

fn pack_text(run_dir: &Path) -> String {
    fs::read_to_string(run_dir.join("material_pack.json")).expect("read material_pack.json")
}

fn pack_clock_turn(run_dir: &Path) -> i64 {
    let pack: serde_json::Value =
        serde_json::from_str(&pack_text(run_dir)).expect("parse material_pack.json");
    pack["clock"]["turn"].as_i64().expect("pack clock.turn")
}

#[test]
fn inject_and_rewind_refresh_material_pack() {
    let base = common::temp_dir("inject-rewind-export");
    let run_dir = base.join("run");
    let cfg_dir = base.join("configs");
    let run = run_dir.to_str().expect("run dir utf8");
    let cfg = cfg_dir.to_str().expect("config dir utf8");

    let init = run_app(
        &base,
        &[
            "init",
            "--run-dir",
            run,
            "--config-dir",
            cfg,
            "--force",
        ],
    );
    assert!(
        init.status.success(),
        "init failed: {}",
        String::from_utf8_lossy(&init.stderr)
    );

    let chain = run_app(
        &base,
        &[
            "chain",
            "--run-dir",
            run,
            "--config-dir",
            cfg,
            "--turns",
            "2",
            "--offline",
        ],
    );
    assert!(
        chain.status.success(),
        "chain failed: {}{}",
        String::from_utf8_lossy(&chain.stdout),
        String::from_utf8_lossy(&chain.stderr)
    );

    let director = "净水站的主泵突然停转，净水短暂停供，排队的人群开始骚动。";
    let inject = run_app(
        &base,
        &[
            "inject",
            "--run-dir",
            run,
            "--config-dir",
            cfg,
            "--text",
            director,
        ],
    );
    let inject_out = format!(
        "{}{}",
        String::from_utf8_lossy(&inject.stdout),
        String::from_utf8_lossy(&inject.stderr)
    );
    assert!(inject.status.success(), "inject failed: {inject_out}");
    assert!(
        inject_out.contains("inject ok"),
        "inject must print ok after pack refresh: {inject_out}"
    );
    let pack_after_inject = pack_text(&run_dir);
    assert!(
        pack_after_inject.contains(director),
        "inject must refresh material_pack.json with the director line"
    );
    assert!(
        run_dir.join("opening.json").is_file(),
        "inject export must write opening.json"
    );
    assert!(
        run_dir.join("view_pack.json").is_file(),
        "inject export must write view_pack.json"
    );

    let rewind = run_app(
        &base,
        &[
            "rewind",
            "--run-dir",
            run,
            "--config-dir",
            cfg,
            "--to-turn",
            "1",
            "--force",
        ],
    );
    let rewind_out = format!(
        "{}{}",
        String::from_utf8_lossy(&rewind.stdout),
        String::from_utf8_lossy(&rewind.stderr)
    );
    assert!(rewind.status.success(), "rewind failed: {rewind_out}");
    assert!(
        rewind_out.contains("rewind ok"),
        "rewind must print ok after pack refresh: {rewind_out}"
    );
    let pack_after_rewind = pack_text(&run_dir);
    assert!(
        !pack_after_rewind.contains(director),
        "rewind must refresh material_pack.json so the director line is gone"
    );
    assert_eq!(
        pack_clock_turn(&run_dir),
        1,
        "rewind export must stamp the restored clock"
    );

    let snap = world::asm::world::snapshot_dir(&run_dir);
    let _ = fs::remove_dir_all(&snap);
    let _ = fs::remove_dir_all(&base);
}
