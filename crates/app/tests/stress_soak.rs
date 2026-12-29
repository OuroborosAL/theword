//! 50 回合全链路 Soak 压测验收 + `CassetteAsk` 录制/回放零误差复现 + 磁带互斥退出码 2 核验。
//!
//! 全程零网络、零拉起推理子进程、零超时限制；验证：
//! 1. `scaffold::init_project`（部分设定 YAML，3 地点 + 3 角色）→ `validate_project`；
//! 2. 连续 50 回合真实 `World` + `actor_brief` + `rank_planner_memories` + `propose_action_with_brief`
//!    + `BdiSnapshot` 跨回合持久化 + `move_agent` / 时钟回滚守卫 + `engine::run_round` + `apply_trade`
//!    + `take_turn_metrics` + `save_checkpoint` + `prune_checkpoints(5)` + `RunMetrics`；
//! 3. `world.check_conservation()` 零差额；
//! 4. `audit/run_report.json` 写出 `schema_version == 1`、`turns_completed == 50` 与有序延迟分布；
//! 5. `inspect_run_dir`（Text + Json）零损坏行、事件总数准确；
//! 6. `prune_checkpoints(5)` 确只保留 5 份检查点且可从最新检查点 `engine::resume` 恢复；
//! 7. `CassetteAsk` 完整 `Record → save_jsonl → load_jsonl → Replay` 零误差复现多回合请求（底层桩零调用）；
//! 8. `--cassette-record` 与 `--cassette-replay` 同时传入时进程退出码严格为 2。

#![expect(clippy::expect_used, reason = "测试")]

use std::fs;
use std::path::PathBuf;
use std::process::Command as Spawn;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use app::inspect::{InspectFilter, OutputFormat, format_report, inspect_run_dir};
use app::metrics::{
    LatencySummary, RUN_REPORT_REL_PATH, RUN_REPORT_SCHEMA_VERSION, RunMetrics, RunReport,
    TurnSample, parse_settle_emergence,
};
use app::planner::{ProposalSource, propose_action_with_brief, rank_planner_memories, to_plan};
use app::rewind::rewind_to_turn;
use app::scaffold::{init_project, validate_project};
use app::wiring::{Args, CassetteAsk, build_world, decon_ledger};
use kernel::schema::port::{Ask, Kind as SinkKind, Loud, Pending, Reply, Request};
use llm::cassette::{Cassette, CassetteMode};
use world::asm::engine::{resume, run_round};
use world::asm::world::snapshot_dir;

mod common;

const SOAK_TURNS: usize = 50;
const KEEP_CHECKPOINTS: usize = 5;
const MEM_LIMIT: usize = 5;

/// 确定性离线规划/判定桩：对 `PROMPT_VERSION` 规划请求返回合法动作 JSON，其余返回基础 JSON。
#[derive(Debug)]
struct SoakStubAsk {
    seq: AtomicUsize,
}

impl SoakStubAsk {
    fn new() -> Self {
        Self {
            seq: AtomicUsize::new(0),
        }
    }
}

impl app::wiring::CassetteWireSource for SoakStubAsk {}

impl Ask for SoakStubAsk {
    fn ask<'a>(&'a self, req: &'a Request) -> Pending<'a> {
        let idx = self.seq.fetch_add(1, Ordering::SeqCst);
        let is_planner = req.system.contains(app::planner::PROMPT_VERSION);
        let text = if is_planner {
            match idx % 5 {
                0 => r#"{"kind":"act","action":"前往码头查验货单","target_location":"码头"}"#
                    .to_string(),
                1 => r#"{"kind":"act","action":"与周衡核对银两","trade":{"mode":"transfer","dst":"周衡","good":"钱","qty":1}}"#
                    .to_string(),
                2 => r#"{"kind":"speech","action":"向林舟低声传话","others":["林舟"]}"#
                    .to_string(),
                3 => r#"{"kind":"act","action":"折返茶馆旁听消息","target_location":"茶馆"}"#
                    .to_string(),
                _ => r#"{"kind":"act","action":"检视随身账册"}"#.to_string(),
            }
        } else {
            r#"{"ok":true,"verdict":"ok","reason":"soak"}"#.to_string()
        };
        Box::pin(async move { Ok(Reply { text }) })
    }
}

/// 回放专用断言桩：一旦被调用立即返回错误，确保 `CassetteMode::Replay` 绝不触及底层端口。
#[derive(Debug)]
struct ForbidAsk;

impl Ask for ForbidAsk {
    fn ask<'a>(&'a self, req: &'a Request) -> Pending<'a> {
        let note = format!(
            "ForbidAsk must never be invoked during replay (kind={})",
            req.kind.as_str()
        );
        Box::pin(async move {
            Err(Loud {
                kind: SinkKind::JsonCallError,
                note,
            })
        })
    }
}

fn temp_dir(tag: &str) -> PathBuf {
    common::temp_dir(&format!("stress-soak-{tag}"))
}

fn assert_latency_ordered(label: &str, lat: &LatencySummary, expected_count: usize) {
    assert_eq!(lat.count, expected_count, "{label} sample count mismatch");
    assert!(lat.p50_ms <= lat.p95_ms, "{label} p50 > p95: {lat:?}");
    assert!(lat.p95_ms <= lat.p99_ms, "{label} p95 > p99: {lat:?}");
    assert!(lat.p99_ms <= lat.max_ms, "{label} p99 > max: {lat:?}");
    assert!(
        lat.mean_ms >= 0.0 && lat.mean_ms.is_finite(),
        "{label} mean invalid: {lat:?}"
    );
}

fn count_checkpoint_archives(snap_dir: &PathBuf) -> Vec<String> {
    let Ok(entries) = fs::read_dir(snap_dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|name| {
            name.starts_with("checkpoint-")
                && name.ends_with(".json")
                && !name.ends_with(".cut.json")
                && !name.ends_with(".state.json")
        })
        .collect();
    names.sort();
    names
}

#[tokio::test]
async fn fifty_turn_full_stack_soak_and_cassette_replay() {
    let base = temp_dir("50turns");
    let run_dir = base.join("run");
    let cfg_dir = base.join("configs");
    let tape_path = base.join("cassette.jsonl");
    let snap_dir = snapshot_dir(&run_dir);

    let partial_yaml = r#"
era: "民国晚钟"
world_rules:
  - "凭据缺失不可入库"
  - "夜禁期间不得私斗"
places:
  - "茶馆"
  - "码头"
  - "后巷"
cards:
  - name: 沈砚
    location: 茶馆
    assets:
      money: 200
      food: 20
      material: 10
    persona:
      freud.id: 谨慎求存
      freud.core_conflict: 信任与自保
      freud.defenses:
        - rationalization
      jung.archetype: 守望者
      jung.individuation_stage: 初期
      consistency_rules:
        - 说话克制
  - name: 周衡
    location: 码头
    assets:
      money: 200
      food: 20
      material: 10
    persona:
      freud.id: 探寻真相
      freud.core_conflict: 秩序与自由
      freud.defenses:
        - intellectualization
      jung.archetype: 探索者
      jung.individuation_stage: 初期
      consistency_rules:
        - 重视凭据
  - name: 林舟
    location: 后巷
    assets:
      money: 150
      food: 15
      material: 8
    persona:
      freud.id: 谋求立足
      freud.core_conflict: 归属与独立
      freud.defenses:
        - projection
      jung.archetype: 旅人
      jung.individuation_stage: 初期
      consistency_rules:
        - 留有余地
"#;

    let init_report =
        init_project(&run_dir, &cfg_dir, Some(partial_yaml), true).expect("init_project");
    assert!(init_report.files_written >= 10);

    let val_report = validate_project(&run_dir, &cfg_dir).expect("validate_project");
    assert_eq!(val_report.era, "民国晚钟");
    assert_eq!(val_report.places, 3);
    assert_eq!(val_report.actors, 3);

    let cfg = app::config::load(&cfg_dir).expect("load config");
    let stub = SoakStubAsk::new();
    let cassette = Cassette::new(CassetteMode::Record);
    let recorder = CassetteAsk::record(stub, cassette);

    let mut world = build_world(
        &Args {
            run_dir: run_dir.clone(),
            seed: 2026,
            config: cfg.worldsim.clone(),
        },
        &recorder,
    )
    .expect("build_world");

    let actors = ["沈砚".to_string(), "周衡".to_string(), "林舟".to_string()];
    let mut metrics = RunMetrics::new("chain", false);
    let mut ledger = decon_ledger();
    let mut last_turn_num = 0i64;
    let mut cassette_requests: Vec<(Request, String)> = Vec::new();

    for idx in 0..SOAK_TURNS {
        let turn_started = Instant::now();
        let actor = &actors[idx % actors.len()];
        let goals = vec!["查清货单来历".to_string()];
        let mut perception = world.perceive_snapshot(actor, MEM_LIMIT);
        let brief = world.actor_brief(actor);
        perception.memories = rank_planner_memories(&mut world, actor, &brief, &goals, MEM_LIMIT);

        let persisted_bdi = world.agent_bdi_json(actor);
        let mut bdi =
            app::pipeline::restore_agent_bdi(persisted_bdi.as_ref(), None, goals[0].as_str())
                .expect("soak BDI restore");

        let propose_started = Instant::now();
        let (proposal, source) =
            propose_action_with_brief(&perception, &brief, &goals, &recorder, "soak-model").await;
        let propose_ms = propose_started.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(source, ProposalSource::Llm, "turn {idx} must hit stub LLM");

        let saved_clock = world.clock_snapshot();
        let mut moved = false;
        let mut moved_from: Option<String> = None;
        if let Some(dest) = proposal.target_location.as_deref()
            && Some(dest) != perception.location.as_deref()
            && let Ok(steps) = world.move_agent(actor, dest)
            && steps > 0
        {
            moved = true;
            moved_from = perception.location.clone();
            let _ = world.advance(Some(0.25));
        }

        let plan = to_plan(actor, &proposal, None);
        let round_started = Instant::now();
        let summary = match run_round(&mut world, &plan, None, &recorder).await {
            Ok(s) => s,
            Err(err) => {
                if let Some(prev) = moved_from.as_deref() {
                    let _ = world.move_agent(actor, prev);
                }
                let _ = world.restore_clock(saved_clock.0, saved_clock.1, saved_clock.2);
                assert_eq!(err.to_string(), "", "soak round {idx} unexpectedly failed");
                unreachable!();
            }
        };
        let round_ms = round_started.elapsed().as_secs_f64() * 1000.0;
        last_turn_num = summary.turn;

        let mut traded = false;
        if let Some(trade) = proposal.trade.as_ref()
            && summary.judge_state == world::mech::judge::Voted::Ok
            && !world.last_turn_metrics().major_event
            && world
                .apply_trade(&trade.mode, actor, &trade.dst, &trade.good, trade.qty)
                .is_ok()
        {
            traded = true;
        }

        let tm = world.take_turn_metrics();
        let (progressed, blocked) = app::pipeline::bdi_round_outcome(
            summary.judge_state == world::mech::judge::Voted::Ok,
            tm.major_event,
        );
        let _ = (moved, traded);
        let _ = bdi.step(goals[0].as_str(), progressed, blocked);
        world
            .set_agent_bdi_json(actor, &bdi.to_json())
            .expect("persist bdi");

        let ckpt_started = Instant::now();
        world
            .save_checkpoint(summary.turn)
            .expect("save checkpoint");
        let _ = world
            .prune_checkpoints(KEEP_CHECKPOINTS)
            .expect("prune checkpoints");
        let checkpoint_ms = ckpt_started.elapsed().as_secs_f64() * 1000.0;

        let (note_rumors, note_deaths) = parse_settle_emergence(&summary.settle_notes);
        metrics.push_turn(TurnSample {
            turn: summary.turn,
            propose_ms,
            round_ms,
            checkpoint_ms,
            eval_ms: 0.0,
            total_ms: turn_started.elapsed().as_secs_f64() * 1000.0,
            llm_ok: true,
            events: u64::try_from(summary.turn_record.eids.len()).unwrap_or(u64::MAX),
            moved: moved || tm.moved,
            traded: traded || tm.traded,
            debts_added: u64::from(tm.debts_added),
            debts_overdue: u64::from(tm.debts_overdue),
            exposure_penalties: u64::from(tm.exposure_penalties),
            deaths: u64::from(tm.deaths).max(note_deaths),
            rumors: u64::from(tm.rumors_propagated).max(note_rumors),
            findings: u64::try_from(summary.findings.len()).unwrap_or(u64::MAX),
        });
    }

    // 额外通过同一个 recorder 记录 3 条显式请求以直接逐字节核对 Replay 零误差。
    for i in 0..3 {
        let req = Request {
            model: "soak-model".to_string(),
            kind: kernel::schema::consts::Model::JudgeAgency,
            system: app::planner::PROMPT_VERSION.to_string(),
            user: format!("{{\"probe\":{i}}}"),
            schema_json: None,
            temperature: 0.0,
            timeout: None,
        };
        let reply = recorder.ask(&req).await.expect("record explicit probe");
        cassette_requests.push((req, reply.text));
    }

    // 1. 守恒零差额断言。
    world
        .check_conservation()
        .expect("50-turn conservation check must be zero imbalance");

    // 2. 落盘并核验 `audit/run_report.json`。
    let report_path = run_dir.join(RUN_REPORT_REL_PATH);
    metrics
        .write_report_json(&report_path, &mut ledger)
        .expect("write run_report.json");
    let report_raw = fs::read_to_string(&report_path).expect("read run_report.json");
    let report: RunReport = serde_json::from_str(&report_raw).expect("parse RunReport");
    assert_eq!(report.schema_version, RUN_REPORT_SCHEMA_VERSION);
    assert_eq!(report.turns_completed, SOAK_TURNS);
    assert_eq!(report.planner_llm_ok, SOAK_TURNS as u64);
    assert_eq!(report.planner_fallback, 0);
    assert!(!report.conservation_error);
    assert_latency_ordered("propose", &report.propose_latency, SOAK_TURNS);
    assert_latency_ordered("round", &report.round_latency, SOAK_TURNS);
    assert_latency_ordered("checkpoint", &report.checkpoint_latency, SOAK_TURNS);
    assert_latency_ordered("total", &report.total_latency, SOAK_TURNS);
    assert!(report.emergence.events >= SOAK_TURNS as u64);

    // 3. 保存录制磁带。
    let recorded_len = recorder.cassette().len();
    assert!(recorded_len >= SOAK_TURNS + 3);
    recorder
        .save_jsonl(&tape_path)
        .expect("save cassette jsonl");
    assert!(tape_path.is_file());

    // 4. `inspect_run_dir`（Text + Json）零损坏、事件数准确。
    let inspect = inspect_run_dir(&run_dir, &InspectFilter::default()).expect("inspect_run_dir");
    assert_eq!(inspect.corrupt_event_rows, 0);
    assert!(inspect.total_events >= SOAK_TURNS);
    assert_eq!(inspect.actors.len(), 3);
    let text_out = format_report(&inspect, OutputFormat::Text).expect("format inspect text");
    let json_out = format_report(&inspect, OutputFormat::Json).expect("format inspect json");
    assert!(text_out.contains("民国晚钟"));
    assert!(json_out.contains("\"corrupt_event_rows\": 0"));

    // 5. `prune_checkpoints(5)` 保留 5 份检查点且最新可恢复。
    drop(world);
    let kept = count_checkpoint_archives(&snap_dir);
    assert_eq!(
        kept.len(),
        KEEP_CHECKPOINTS,
        "expected exactly {KEEP_CHECKPOINTS} checkpoints, found {kept:?}"
    );
    let replayed_for_resume =
        CassetteAsk::from_replay_file(ForbidAsk, &tape_path).expect("load replay for resume");
    let resumed = resume(&run_dir, &replayed_for_resume)
        .await
        .expect("resume latest");
    assert_eq!(resumed.clock_snapshot().2, last_turn_num);
    drop(resumed);

    // 验证 rewind_to_turn 保留备份目录并可安全回退到更早的保留检查点。
    let target_rewind = last_turn_num - 2;
    let rw = rewind_to_turn(&run_dir, target_rewind, true).expect("rewind retained checkpoint");
    assert!(rw.to_round <= target_rewind);
    assert!(rw.backup_dir.is_some());

    // 6. 验证 `CassetteAsk` 完整 `Record → save_jsonl → load_jsonl → Replay`（底层 `ForbidAsk` 零调用）。
    let loaded = Cassette::load_jsonl(&tape_path).expect("load cassette jsonl");
    assert_eq!(loaded.len(), recorded_len);
    let entries = loaded.entries();
    let tail_entries = &entries[entries.len() - cassette_requests.len()..];
    let tail_cassette = Cassette::new(CassetteMode::Record);
    for entry in tail_entries {
        if let Some(reply) = entry.reply.as_deref() {
            tail_cassette
                .record_reply(&entry.request_hash, reply)
                .expect("copy recorded entry");
        }
    }
    let tail_path = base.join("cassette_tail.jsonl");
    tail_cassette
        .save_jsonl(&tail_path)
        .expect("save tail jsonl");

    let replay = CassetteAsk::from_replay_file(ForbidAsk, &tail_path).expect("load tail replay");
    for (req, expected_text) in &cassette_requests {
        let got = replay
            .ask(req)
            .await
            .expect("replay must succeed without calling ForbidAsk");
        assert_eq!(&got.text, expected_text, "replayed response mismatch");
    }
    assert_eq!(replay.cassette().cursor(), replay.cassette().len());

    let _ = fs::remove_dir_all(&snap_dir);
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn cassette_mutual_exclusion_exits_with_two() {
    let base = temp_dir("cassette-mutex");
    let run_dir = base.join("run");
    let cfg_dir = base.join("configs");
    init_project(&run_dir, &cfg_dir, None, true).expect("init_project");

    let output = Spawn::new(env!("CARGO_BIN_EXE_app"))
        .current_dir(&base)
        .args([
            "chain",
            "--run-dir",
            "run",
            "--config-dir",
            "configs",
            "--cassette-record",
            "rec.jsonl",
            "--cassette-replay",
            "rep.jsonl",
        ])
        .env_remove("DEGRADE_STRICT")
        .env_remove("RUST_LOG")
        .output()
        .expect("spawn app binary");

    assert_eq!(
        output.status.code(),
        Some(2),
        "simultaneous --cassette-record and --cassette-replay must exit 2, stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("互斥"),
        "expected mutual exclusion message, got: {stderr}"
    );

    let _ = fs::remove_dir_all(snapshot_dir(&run_dir));
    let _ = fs::remove_dir_all(&base);
}
