//! 断点恢复：空目录 ⇒ `MissingCheckpoint`；版本不符 ⇒ `VersionMismatch { found, want }`；
//! 正常档 ⇒ 恢复出 `World` 且 `Clock.turn` 与档内 turn 一致，`resume` 后的 `run_round`
//! 可继续写流件。
//!
//! 测试用 Fake（`impl kernel::schema::port::Ask`）：返预置 `Reply`，**永不联网**。
//!
//! **共用支撑的落法**：crate 内的 `tests/common/mod.rs`（`Fake` 与临时 `run_dir` 辅助）由
//! 回合面那一片落；本文件自带一份自足的 Fake 与临时目录辅助，避免跨片支撑面未定时的
//! 编译耦合；两者都只返预置文本，不触网。

#![expect(clippy::unwrap_used, reason = "测试")]
#![expect(clippy::panic, reason = "测试")]

use std::fs;
use std::path::{Path, PathBuf};

use kernel::schema::consts::{Model, SCHEMA_VERSION};
use kernel::schema::model::Class;
use kernel::schema::port::{Ask, Pending, Reply, Request};
use support::assert_matches;
use world::asm::engine::{Rewind, resume, run_round};
use world::asm::turn::{Kind, Plan};

/// 预置回复的假端口：按位点类别返预置文本，永不联网。
struct Fake;

impl Ask for Fake {
    /// 返预置 `Reply`；不触网、不读文件、不写状态。
    fn ask<'a>(&'a self, req: &'a Request) -> Pending<'a> {
        let text = canned(req.kind);
        Box::pin(async move { Ok(Reply { text }) })
    }
}

/// 位点类别 → 预置回包文本（判定链四步各自合形）。
fn canned(kind: Model) -> String {
    match kind {
        Model::JudgeClassify => {
            "{\"result\":\"成\",\"why\":\"顺\",\"defense\":\"reasoning\",\"drive_delta\":{},\
              \"superego_violation\":false,\"confidence\":0.8,\"evidence\":[]}"
                .to_string()
        }
        Model::JudgeCause => "{\"cause\":\"顺势而为\"}".to_string(),
        Model::JudgeConsequences => "{\"items\":[\"其一\",\"其二\",\"其三\"]}".to_string(),
        Model::JudgeAgency => "{\"answers\":{}}".to_string(),
        _ => "{}".to_string(),
    }
}

/// 临时运行目录（`std::env::temp_dir` 下唯一名）。
fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("world_asm_{name}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// 全局假端口（`Spec.llm` 需要一个 `&'static dyn Ask`）。
static FAKE: Fake = Fake;

/// 写一份断点档（写侧口径：`kernel::store::checkpoint` 落 `checkpoint-<generation>-<round_no>.json`
/// 到快照器目录 `<run_dir 名>_snapshot`）。
fn write_checkpoint(run_dir: &Path, version: i64, turn: i64, hour: f64) {
    // 用 serde_json 构造（不手写 JSON 串：转义花括号易错，且档键面要与 kernel_store 的档形一致）。
    let fp = format!("sha256:{}", "0".repeat(64));
    // agents 段键面（恢复面重解析：`apply_checkpoint_cfg` 缺段即 fail-closed）：
    // 四驱力的基线/衰减/阈值 + 五个标量，与生产配置同值。
    let mut agents_numbers = serde_json::Map::new();
    for need in [
        "libido_supply",
        "narcissistic_supply",
        "safety",
        "superego_pressure",
    ] {
        agents_numbers.insert(
            format!("agents.needs_baseline.{need}"),
            serde_json::json!(0.5),
        );
        agents_numbers.insert(
            format!("agents.decay_per_hour.{need}"),
            serde_json::json!(0.01),
        );
        agents_numbers.insert(format!("agents.threshold.{need}"), serde_json::json!(0.2));
    }
    for (key, value) in [
        ("agents.goal_cap", 3.0),
        ("agents.anxiety_max", 1.0),
        ("agents.aggression_max", 1.0),
        ("agents.upkeep_safety_drop", 0.1),
        ("agents.upkeep_aggression_bump", 0.1),
    ] {
        agents_numbers.insert(key.to_string(), serde_json::json!(value));
    }
    // weather 段键面（2026-12-15 恢复面随档重建天气，缺段即 fail-closed）：
    // 关停态最小合法件——四界严格递增，其余零值。
    for (key, value) in [
        ("weather.period", 24.0),
        ("weather.speed", 0.0),
        ("weather.peak", 0.0),
        ("weather.indoor_factor", 0.0),
        ("weather.dose_rate", 0.0),
        ("weather.dose_decay", 0.0),
        ("weather.band_w", 1.0),
        ("weather.tier_bounds.0", 0.1),
        ("weather.tier_bounds.1", 0.3),
        ("weather.tier_bounds.2", 0.6),
        ("weather.tier_bounds.3", 0.9),
        ("weather.canvas_cap", 0.0),
    ] {
        agents_numbers.insert(key.to_string(), serde_json::json!(value));
    }
    let document = serde_json::json!({
        "created_wall": "2026-01-01T00:00:00Z",
        "generation": 1,
        "head_fingerprint": fp,
        "partitions": {
            "clock": { "hour": hour, "turn": turn },
            "cfg": { "values": {}, "numbers": agents_numbers, "flags": { "weather.enabled": false }, "seed": 7 },
        },
        "prev_fingerprint": fp,
        "producer": "kernel_store.checkpoint",
        "round_no": turn,
        "version": version,
    });
    // 写侧口径：快照器目录 + `checkpoint-<gen>-<round>.json` 档名
    // （`Checkpointer::new` 的目录即 `<run_dir 名>_snapshot`；读写两侧必须同口径）。
    // 注意：写侧目录是**相对当前工作目录**的相对名（L1 路径闸 `safe_dir` 的要求），
    // 故此处也用相对名——不是 run_dir 的绝对兄弟目录。
    let dir = world::asm::world::snapshot_dir(run_dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("checkpoint-1-0.json"),
        serde_json::to_string(&document).unwrap(),
    )
    .unwrap();
}

/// 造一个回合计划。
fn plan(who: &str) -> Plan {
    Plan::new(who, Kind::Act, "推门进屋", Vec::new(), None)
}

/// 单线程 reactor：`resume` / `run_round` 是 `async fn`，
/// 集成测试里由测试自己建 runtime 驱动（库 crate 不建 runtime，`02-crate与目标文件.md:22`）。
fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap()
}

/// 空目录 ⇒ `MissingCheckpoint`。
#[test]
fn empty_run_dir_has_no_checkpoint() {
    let dir = temp_dir("resume_empty");
    let err = runtime().block_on(resume(&dir, &FAKE)).unwrap_err();
    assert_matches!(err, Rewind::MissingCheckpoint);
    let _ = fs::remove_dir_all(&dir);
}

/// 档版本不符 ⇒ `VersionMismatch { found, want }`（两字段逐项相等）。
#[test]
fn version_mismatch_is_reported_fieldwise() {
    let dir = temp_dir("resume_version");
    write_checkpoint(&dir, 999, 3, 8.0);
    let err = runtime().block_on(resume(&dir, &FAKE)).unwrap_err();
    match err {
        Rewind::VersionMismatch { found, want } => {
            assert_eq!(found, 999);
            assert_eq!(want, u32::try_from(SCHEMA_VERSION).unwrap());
        }
        other => panic!("版本不符必须是 VersionMismatch，实得 {other:?}"),
    }
    let _ = fs::remove_dir_all(&dir);
}

/// 正常档 ⇒ 恢复出 `World`，且恢复后的 `run_round` 能继续写流件。
#[test]
fn normal_checkpoint_resumes_and_keeps_writing() {
    let dir = temp_dir("resume_ok");
    let af_world = dir.join("af_world.json");
    fs::write(&af_world, "{}").unwrap();
    write_checkpoint(&dir, SCHEMA_VERSION, 3, 8.0);

    let rt = runtime();
    let mut world = rt.block_on(resume(&dir, &FAKE)).unwrap();
    let summary = rt.block_on(run_round(
        &mut world,
        &plan("甲"),
        Some(Class::Regular),
        &FAKE,
    ));
    match summary {
        Ok(summary) => {
            // 档内 turn = 3 ⇒ 恢复后的这一回合号是 4（回合号由 `turn_record` 承接）。
            assert_eq!(summary.turn, 4);
            let events = fs::read_to_string(dir.join("events.jsonl")).unwrap_or_default();
            assert!(!events.trim().is_empty());
            // 二次保存断点并恢复：验证 `clock_partition` 真实持久化 turn（不再归零）。
            world.save_checkpoint(summary.turn).unwrap();
            drop(world);
            let resumed = rt.block_on(resume(&dir, &FAKE)).unwrap();
            assert_eq!(resumed.turn(), 4);
            drop(resumed);
        }
        Err(err) => panic!("恢复后的回合必须跑得通，实得 {err:?}"),
    }
    let _ = fs::remove_dir_all(world::asm::world::snapshot_dir(&dir));
    let _ = fs::remove_dir_all(&dir);
}
