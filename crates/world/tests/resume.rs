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
    write_checkpoint_hour(run_dir, version, turn, Some(hour));
}

/// 与 [`write_checkpoint`] 同形，但允许档内小时为未知（`null`）。
fn write_checkpoint_hour(run_dir: &Path, version: i64, turn: i64, hour: Option<f64>) {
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
        ("schedule.next_acting.llm_select_threshold", 0.5),
        ("budget.tiers.regular.max_calls", 4.0),
        ("budget.tiers.reaction.max_calls", 4.0),
        ("budget.tiers.boost.max_calls", 4.0),
        ("budget.tiers.director.max_calls", 4.0),
        ("budget.tiers.attendee.max_calls", 4.0),
        ("judge.votes_high", 1.0),
        ("judge.drive_delta_limit", 5.0),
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
        agents_numbers.insert(key.to_string(), serde_json::json!(value));
    }
    let mut cfg_values = serde_json::Map::new();
    for (index, name) in ["perceive", "judge", "act", "settle", "reflect"]
        .iter()
        .enumerate()
    {
        cfg_values.insert(
            format!("schedule.component_order.default.{index}"),
            serde_json::json!(name),
        );
    }
    cfg_values.insert(
        "schedule.next_acting.mode".to_string(),
        serde_json::json!("round_robin"),
    );
    cfg_values.insert(
        "budget.default_class".to_string(),
        serde_json::json!("regular"),
    );
    cfg_values.insert(
        "economy.ledger_sources.0".to_string(),
        serde_json::json!("cash"),
    );
    for (index, name) in ["classify", "cause", "consequences", "agency"]
        .iter()
        .enumerate()
    {
        cfg_values.insert(format!("judge.steps.{index}"), serde_json::json!(name));
    }
    let document = serde_json::json!({
        "created_wall": "2026-01-01T00:00:00Z",
        "generation": 1,
        "head_fingerprint": fp,
        "partitions": {
            "clock": { "hour": hour, "turn": turn },
            "cfg": {
                "values": cfg_values,
                "numbers": agents_numbers,
                "flags": {
                    "weather.enabled": false,
                    "judge.votes_high_enabled": false,
                    "economy.pitch_vote_enabled": false
                },
                "seed": 7
            },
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
    fs::write(
        &af_world,
        "{\"version\":1,\"producer\":\"world_asm.test\",\"world_class\":{\"era\":\"架空\"},\"world_rules\":[],\"world_baseline\":{},\"world_chain\":\"\"}",
    )
    .unwrap();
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

/// `meta.json` 指向旧档时，即使目录里还有更新的孤立档，恢复也必须跟链头走。
#[test]
fn resume_honors_meta_json_over_newer_archive() {
    let dir = temp_dir("resume_meta");
    let af_world = dir.join("af_world.json");
    fs::write(
        &af_world,
        "{\"version\":1,\"producer\":\"world_asm.test\",\"world_class\":{\"era\":\"架空\"},\"world_rules\":[],\"world_baseline\":{},\"world_chain\":\"\"}",
    )
    .unwrap();
    write_checkpoint(&dir, SCHEMA_VERSION, 3, 8.0);
    let snap = world::asm::world::snapshot_dir(&dir);
    let older = fs::read_to_string(snap.join("checkpoint-1-0.json")).unwrap();
    let mut newer_doc: serde_json::Value = serde_json::from_str(&older).unwrap();
    newer_doc["round_no"] = serde_json::json!(9);
    newer_doc["created_wall"] = serde_json::json!("2026-01-02T00:00:00Z");
    newer_doc["head_fingerprint"] = serde_json::json!(format!("sha256:{}", "1".repeat(64)));
    fs::write(
        snap.join("checkpoint-1-9.json"),
        serde_json::to_string(&newer_doc).unwrap(),
    )
    .unwrap();
    let older_doc: serde_json::Value = serde_json::from_str(&older).unwrap();
    let meta = serde_json::json!({
        "version": SCHEMA_VERSION.to_string(),
        "generation": older_doc["generation"],
        "created_wall": older_doc["created_wall"],
        "head_fingerprint": older_doc["head_fingerprint"],
        "prev_fingerprint": older_doc["prev_fingerprint"],
    });
    fs::write(
        snap.join("meta.json"),
        serde_json::to_string(&meta).unwrap(),
    )
    .unwrap();

    let world = runtime().block_on(resume(&dir, &FAKE)).unwrap();
    assert_eq!(world.turn(), 3);
    drop(world);
    let _ = fs::remove_dir_all(&snap);
    let _ = fs::remove_dir_all(&dir);
}

/// 恢复必须保留档内小时，不得改写成装配缺省起点。
#[test]
fn resume_keeps_checkpoint_hour() {
    let dir = temp_dir("resume_hour");
    let af_world = dir.join("af_world.json");
    fs::write(
        &af_world,
        "{\"version\":1,\"producer\":\"world_asm.test\",\"world_class\":{\"era\":\"架空\"},\"world_rules\":[],\"world_baseline\":{},\"world_chain\":\"\"}",
    )
    .unwrap();
    write_checkpoint(&dir, SCHEMA_VERSION, 3, 11.0);
    let world = runtime().block_on(resume(&dir, &FAKE)).unwrap();
    assert_eq!(world.clock_snapshot(), (0, Some(11.0), 3));
    drop(world);
    let _ = fs::remove_dir_all(world::asm::world::snapshot_dir(&dir));
    let _ = fs::remove_dir_all(&dir);
}

/// 档内小时为未知时，恢复后仍保持 `None`。
#[test]
fn resume_keeps_unknown_checkpoint_hour() {
    let dir = temp_dir("resume_hour_none");
    let af_world = dir.join("af_world.json");
    fs::write(
        &af_world,
        "{\"version\":1,\"producer\":\"world_asm.test\",\"world_class\":{\"era\":\"架空\"},\"world_rules\":[],\"world_baseline\":{},\"world_chain\":\"\"}",
    )
    .unwrap();
    write_checkpoint_hour(&dir, SCHEMA_VERSION, 3, None);
    let world = runtime().block_on(resume(&dir, &FAKE)).unwrap();
    assert_eq!(world.clock_snapshot().1, None);
    assert_eq!(world.turn(), 3);
    drop(world);
    let _ = fs::remove_dir_all(world::asm::world::snapshot_dir(&dir));
    let _ = fs::remove_dir_all(&dir);
}
