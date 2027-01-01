//! 推演主循环与运行期编排（`chain` / `resume` / `step_turn` / 租约续期 / 健康与显存守卫 / 磁带录制与回放）。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use app::cli::{Command, Exit, exit_code};
use app::config::Config;
use app::metrics::{RUN_REPORT_REL_PATH, RunMetrics, TurnSample, parse_settle_emergence};
use app::wiring::{Asker, CassetteAsk};
use kernel::schema::consts::{Domain, Model};
use kernel::schema::port::{Ask, Cancel, Ctx, Kind as SinkKind, Ledger, Loud, Pending, Request};
use llm::cassette::{Cassette, CassetteMode};
use llm::client::Health;
use mind::sim::bdi::BdiTransition;
use world::asm::engine::Refuse;

use crate::commands::{LEASE_FILE, OfflineAsk, finish, report_ledger};

/// 持久化 LLM 判定缓存文件名（随 `run_dir` 走）。
const JUDGE_CACHE_FILE: &str = "judge_cache.jsonl";

/// 感知快照携带的私有记忆最大条数。
const PLANNER_MEM_LIMIT: usize = 5;

/// 跨格移动每步折算小时数。
const TRAVEL_HOURS_PER_STEP: f64 = 0.25;

/// 天气强度对移动耗时的放大系数（`1 + weather * 0.75`）。
const TRAVEL_WEATHER_WEIGHT: f64 = 0.75;

/// 单次跨格移动推进权威逻辑钟的上限（小时）。
const TRAVEL_MAX_HOURS: f64 = 6.0;

/// 租约续租周期下限（毫秒）。
const LEASE_RENEW_FLOOR_MS: u64 = 1_000;

/// VRAM 保留量低余量告警阈值（MiB）。
const VRAM_LOW_RESERVE_WARN_MIB: u64 = 512;

/// 同一角色两次荣格人格演化的最小冷却回合数。
const PERSONA_EVOLVE_COOLDOWN_TURNS: i64 = 10;

/// 长跑节奏旋钮、报告与磁带录制回放配置。
#[derive(Clone, Debug)]
pub(crate) struct RunOptions {
    pub(crate) turns: u32,
    pub(crate) checkpoint_every: u32,
    pub(crate) eval_every: u32,
    pub(crate) audit_every: u32,
    pub(crate) report_json: Option<PathBuf>,
    pub(crate) no_cache: bool,
    pub(crate) evolve_persona: bool,
    pub(crate) prune_checkpoints: usize,
    pub(crate) max_cache_mb: u64,
    pub(crate) bootstrap_baseline: bool,
    pub(crate) cassette_record: Option<PathBuf>,
    pub(crate) cassette_replay: Option<PathBuf>,
    pub(crate) offline: bool,
}

impl RunOptions {
    fn report_path(&self, run_dir: &Path) -> PathBuf {
        self.report_json
            .clone()
            .unwrap_or_else(|| run_dir.join(RUN_REPORT_REL_PATH))
    }

    pub(crate) fn from_command(cmd: &Command) -> Option<(PathBuf, Option<i64>, Self)> {
        match cmd {
            Command::Chain {
                run_dir,
                turns,
                seed,
                checkpoint_every,
                eval_every,
                audit_every,
                report_json,
                no_cache,
                evolve_persona,
                prune_checkpoints,
                max_cache_mb,
                bootstrap_baseline,
                cassette_record,
                cassette_replay,
                offline,
                ..
            } => Some((
                run_dir.clone(),
                Some(*seed),
                Self {
                    turns: *turns,
                    checkpoint_every: *checkpoint_every,
                    eval_every: *eval_every,
                    audit_every: *audit_every,
                    report_json: report_json.clone(),
                    no_cache: *no_cache,
                    evolve_persona: *evolve_persona,
                    prune_checkpoints: *prune_checkpoints,
                    max_cache_mb: *max_cache_mb,
                    bootstrap_baseline: *bootstrap_baseline,
                    cassette_record: cassette_record.clone(),
                    cassette_replay: cassette_replay.clone(),
                    offline: *offline,
                },
            )),
            Command::Resume {
                run_dir,
                turns,
                checkpoint_every,
                eval_every,
                audit_every,
                report_json,
                no_cache,
                evolve_persona,
                prune_checkpoints,
                max_cache_mb,
                cassette_record,
                cassette_replay,
                offline,
                ..
            } => Some((
                run_dir.clone(),
                None,
                Self {
                    turns: *turns,
                    checkpoint_every: *checkpoint_every,
                    eval_every: *eval_every,
                    audit_every: *audit_every,
                    report_json: report_json.clone(),
                    no_cache: *no_cache,
                    evolve_persona: *evolve_persona,
                    prune_checkpoints: *prune_checkpoints,
                    max_cache_mb: *max_cache_mb,
                    bootstrap_baseline: false,
                    cassette_record: cassette_record.clone(),
                    cassette_replay: cassette_replay.clone(),
                    offline: *offline,
                },
            )),
            Command::Init { .. }
            | Command::Validate { .. }
            | Command::Rewind { .. }
            | Command::Inject { .. }
            | Command::Inspect { .. }
            | Command::Export { .. }
            | Command::CheckRunDir { .. } => None,
        }
    }
}

/// 运行期共享上下文（健康探针 + 显存探针 + 租约失守标志 + 活跃取消句柄槽位 + 进程取消令牌）。
pub(crate) struct RunContext<'a> {
    pub(crate) health_rx: &'a tokio::sync::watch::Receiver<Health>,
    pub(crate) vram_rx: &'a tokio::sync::watch::Receiver<Option<u64>>,
    pub(crate) lease_lost: &'a AtomicBool,
    pub(crate) cancel_slot: &'a Mutex<Option<Cancel>>,
    pub(crate) shutdown_cancel: Cancel,
}

/// 把判定端口包成取消可观察：置位后不再出站，进行中的 Ask 与令牌竞速。
struct CancelAsk<'a> {
    inner: &'a dyn Ask,
    cancel: Cancel,
}

impl Ask for CancelAsk<'_> {
    fn ask<'a>(&'a self, req: &'a Request) -> Pending<'a> {
        let inner = self.inner;
        let cancel = self.cancel.clone();
        Box::pin(async move {
            if cancel.is_cancelled() {
                return Err(cancelled_loud());
            }
            tokio::select! {
                biased;
                () = wait_cancelled(cancel.clone()) => Err(cancelled_loud()),
                reply = inner.ask(req) => reply,
            }
        })
    }
}

fn cancelled_loud() -> Loud {
    Loud {
        kind: SinkKind::JsonCallError,
        note: "cancelled".to_string(),
    }
}

fn run_cancelled(ctx: &RunContext<'_>, world: &Cancel) -> bool {
    ctx.shutdown_cancel.is_cancelled() || world.is_cancelled()
}

fn sync_world_cancel(ctx: &RunContext<'_>, world: &Cancel) {
    if ctx.shutdown_cancel.is_cancelled() {
        world.cancel();
    }
}

/// 进程级租约续租句柄的 RAII 守卫：在作用域结束前清空活跃取消槽位。
struct CancelSlotGuard<'a>(&'a Mutex<Option<Cancel>>);

impl Drop for CancelSlotGuard<'_> {
    fn drop(&mut self) {
        let mut slot = match self.0.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        *slot = None;
    }
}

/// 优雅停机：第一次 Ctrl-C 置位 `cancel`；第二次置位 `force` 并强制退出。
pub(crate) fn spawn_stop(cancel: Cancel, force: Cancel) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        loop {
            if let Err(err) = tokio::signal::ctrl_c().await {
                eprintln!("app: wiring: ctrl_c 监听失败：{err}");
                return;
            }
            if cancel.is_cancelled() {
                eprintln!("app: wiring: 再次收到取消信号，强制退出");
                force.cancel();
                std::process::exit(i32::from(Exit::Failure.code()));
            }
            eprintln!("app: wiring: 收到取消信号，开始优雅停机");
            cancel.cancel();
        }
    })
}

/// 轮询等待 `Cancel` 置位（供 `tokio::select!` 包裹异步等待阶段）。
pub(crate) async fn wait_cancelled(cancel: Cancel) {
    if cancel.is_cancelled() {
        return;
    }
    let mut ticker = tokio::time::interval(Duration::from_millis(100));
    loop {
        ticker.tick().await;
        if cancel.is_cancelled() {
            return;
        }
    }
}

/// 进程令牌置位后同步到当前世界令牌，避免两套 Cancel 分裂。
fn spawn_cancel_bridge(process: Cancel, world: Cancel) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        wait_cancelled(process).await;
        world.cancel();
    })
}

/// 取 `run_dir` 级租约：`Chain` / `Resume` 取，其余只读/离线子命令不取。
pub(crate) fn acquire_lease(cmd: &Command) -> Result<app::roundlock::Lock, app::roundlock::Error> {
    let run_dir = match cmd {
        Command::Chain { run_dir, .. } | Command::Resume { run_dir, .. } => run_dir,
        Command::Init { .. }
        | Command::Validate { .. }
        | Command::Rewind { .. }
        | Command::Inject { .. }
        | Command::Inspect { .. }
        | Command::Export { .. }
        | Command::CheckRunDir { .. } => return Ok(unused_lease()),
    };
    if !run_dir.is_dir() {
        std::fs::create_dir_all(run_dir).map_err(|_err| app::roundlock::Error::Unreadable {
            path: run_dir.join(LEASE_FILE),
        })?;
    }
    app::roundlock::acquire_round_lock(&run_dir.join(LEASE_FILE))
}

/// 占位租约。
fn unused_lease() -> app::roundlock::Lock {
    app::roundlock::Lock {
        path: PathBuf::new(),
        lease: app::roundlock::Lease {
            owner: app::roundlock::Owner {
                pid: 0,
                token: String::new(),
            },
            expires_at_ms: 0,
            ttl_ms: 0,
        },
        released: true,
    }
}

/// 后台周期续租任务：每 `ttl_ms / 3` 续租一次；失守则置位 `lease_lost` 并取消活跃世界。
pub(crate) fn spawn_lease_renewer(
    lease: Arc<Mutex<app::roundlock::Lock>>,
    ttl_ms: u64,
    cancel_slot: Arc<Mutex<Option<Cancel>>>,
    lease_lost: Arc<AtomicBool>,
    process_cancel: Cancel,
) -> tokio::task::JoinHandle<()> {
    let period_ms = (ttl_ms / 3).max(LEASE_RENEW_FLOOR_MS);
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_millis(period_ms));
        ticker.tick().await;
        loop {
            ticker.tick().await;
            let result = {
                let mut guard = match lease.lock() {
                    Ok(guard) => guard,
                    Err(poisoned) => poisoned.into_inner(),
                };
                app::roundlock::renew_round_lock(&mut guard)
            };
            if let Err(err) = result {
                eprintln!("app: wiring: 运行目录租约续租失败（中止运行）：{err}");
                lease_lost.store(true, Ordering::SeqCst);
                process_cancel.cancel();
                let active = {
                    let slot = match cancel_slot.lock() {
                        Ok(guard) => guard,
                        Err(poisoned) => poisoned.into_inner(),
                    };
                    slot.clone()
                };
                if let Some(cancel) = active {
                    cancel.cancel();
                }
                break;
            }
        }
    })
}

/// 在线模式入口（支持可选 `--cassette-record` 录制到 JSONL）。
#[expect(
    clippy::too_many_arguments,
    reason = "薄壳主干将配置、端口、探针上下文与磁带开关统一传给执行器"
)]
pub(crate) async fn run_live_command(
    run_dir: &Path,
    seed: Option<i64>,
    opts: &RunOptions,
    cfg: &Config,
    asker: &mut Asker,
    gate: &app::wiring::Gate,
    ledger: &mut Ledger,
    ctx: &RunContext<'_>,
) -> ExitCode {
    let label = if seed.is_some() { "chain" } else { "resume" };
    let mut metrics = RunMetrics::new(label, gate.strict());
    attach_cache_with_policy(run_dir, opts, asker, ledger, &mut metrics);
    if let Some(record_path) = opts.cassette_record.as_deref() {
        let recorder = CassetteAsk::record(&*asker, Cassette::new(CassetteMode::Record));
        let outcome = dispatch_run(
            run_dir,
            seed,
            opts,
            cfg,
            &recorder,
            Some(asker),
            gate,
            ledger,
            &mut metrics,
            ctx,
        )
        .await;
        if let Err(err) = recorder.save_jsonl(record_path) {
            eprintln!(
                "app: cassette: 录制落盘失败（{}）：{err}",
                record_path.display()
            );
            return finish(Exit::Failure);
        }
        eprintln!(
            "app: cassette: 已录制 {} 条至 {}",
            recorder.cassette().len(),
            record_path.display()
        );
        outcome
    } else {
        dispatch_run(
            run_dir,
            seed,
            opts,
            cfg,
            asker,
            Some(asker),
            gate,
            ledger,
            &mut metrics,
            ctx,
        )
        .await
    }
}

/// 规则局：不拉起推理服务，规划走回退，裁决由 [`crate::commands::RuleAsk`] 给出。
pub(crate) async fn run_offline_command(
    cmd: &Command,
    run_dir: &Path,
    seed: Option<i64>,
    opts: &RunOptions,
    cfg: &Config,
) -> ExitCode {
    let lease = match acquire_lease(cmd) {
        Ok(lease) => lease,
        Err(err) => {
            eprintln!("app: wiring: 运行目录租约取得失败：{err}");
            return finish(Exit::Failure);
        }
    };
    let lease_ttl_ms = lease.lease.ttl_ms;
    let lease_arc = Arc::new(Mutex::new(lease));
    let lease_lost = Arc::new(AtomicBool::new(false));
    let cancel_slot: Arc<Mutex<Option<Cancel>>> = Arc::new(Mutex::new(None));
    let shutdown_cancel = Cancel::new();
    let force_cancel = Cancel::new();
    let stop = spawn_stop(shutdown_cancel.clone(), force_cancel);
    let renew_task = spawn_lease_renewer(
        Arc::clone(&lease_arc),
        lease_ttl_ms,
        Arc::clone(&cancel_slot),
        Arc::clone(&lease_lost),
        shutdown_cancel.clone(),
    );
    let (_health_tx, health_rx) = tokio::sync::watch::channel(Health::Ok);
    let (_vram_tx, vram_rx) = tokio::sync::watch::channel(None);
    let ctx = RunContext {
        health_rx: &health_rx,
        vram_rx: &vram_rx,
        lease_lost: &lease_lost,
        cancel_slot: &cancel_slot,
        shutdown_cancel,
    };
    let gate = app::wiring::Gate::new(app::config::degrade_strict());
    let mut ledger = app::wiring::decon_ledger();
    let label = if seed.is_some() { "chain" } else { "resume" };
    let mut metrics = RunMetrics::new(label, gate.strict());
    let port = crate::commands::RuleAsk;
    let outcome = dispatch_run(
        run_dir, seed, opts, cfg, &port, None, &gate, &mut ledger, &mut metrics, &ctx,
    )
    .await;
    stop.abort();
    renew_task.abort();
    let _ = renew_task.await;
    report_ledger(&ledger);
    if let Ok(mut guard) = lease_arc.lock()
        && let Err(err) = app::roundlock::release_round_lock(&mut guard)
    {
        eprintln!("app: wiring: 运行目录租约释放失败：{err}");
    }
    drop(lease_arc);
    outcome
}

/// 离线回放入口（零网络、零拉起推理服务，严格按 `--cassette-replay` 磁带复现）。
pub(crate) async fn run_replay_command(
    cmd: &Command,
    run_dir: &Path,
    seed: Option<i64>,
    opts: &RunOptions,
    cfg: &Config,
) -> ExitCode {
    let Some(replay_path) = opts.cassette_replay.as_deref() else {
        return finish(Exit::Config);
    };
    let replay_port = match CassetteAsk::from_replay_file(OfflineAsk, replay_path) {
        Ok(port) => port,
        Err(err) => {
            eprintln!(
                "app: cassette: 回放磁带加载失败（{}）：{err}",
                replay_path.display()
            );
            return finish(Exit::Config);
        }
    };
    let lease = match acquire_lease(cmd) {
        Ok(lease) => lease,
        Err(err) => {
            eprintln!("app: wiring: 运行目录租约取得失败：{err}");
            return finish(Exit::Failure);
        }
    };
    let lease_ttl_ms = lease.lease.ttl_ms;
    let lease_arc = Arc::new(Mutex::new(lease));
    let lease_lost = Arc::new(AtomicBool::new(false));
    let cancel_slot: Arc<Mutex<Option<Cancel>>> = Arc::new(Mutex::new(None));
    let shutdown_cancel = Cancel::new();
    let force_cancel = Cancel::new();
    let stop = spawn_stop(shutdown_cancel.clone(), force_cancel);
    let renew_task = spawn_lease_renewer(
        Arc::clone(&lease_arc),
        lease_ttl_ms,
        Arc::clone(&cancel_slot),
        Arc::clone(&lease_lost),
        shutdown_cancel.clone(),
    );
    let (_health_tx, health_rx) = tokio::sync::watch::channel(Health::Ok);
    let (_vram_tx, vram_rx) = tokio::sync::watch::channel(None);
    let ctx = RunContext {
        health_rx: &health_rx,
        vram_rx: &vram_rx,
        lease_lost: &lease_lost,
        cancel_slot: &cancel_slot,
        shutdown_cancel,
    };
    let gate = app::wiring::Gate::new(app::config::degrade_strict());
    let mut ledger = app::wiring::decon_ledger();
    let label = if seed.is_some() { "chain" } else { "resume" };
    let mut metrics = RunMetrics::new(label, gate.strict());

    let outcome = dispatch_run(
        run_dir,
        seed,
        opts,
        cfg,
        &replay_port,
        None,
        &gate,
        &mut ledger,
        &mut metrics,
        &ctx,
    )
    .await;

    stop.abort();
    renew_task.abort();
    let _ = renew_task.await;
    report_ledger(&ledger);
    if let Ok(mut guard) = lease_arc.lock()
        && let Err(err) = app::roundlock::release_round_lock(&mut guard)
    {
        eprintln!("app: wiring: 运行目录租约释放失败：{err}");
    }
    drop(lease_arc);
    outcome
}

/// 统一分发 `chain` 或 `resume`。
#[expect(
    clippy::too_many_arguments,
    reason = "统一承接在线与回放两条路径的运行上下文"
)]
async fn dispatch_run(
    run_dir: &Path,
    seed: Option<i64>,
    opts: &RunOptions,
    cfg: &Config,
    port: &dyn Ask,
    usage_asker: Option<&Asker>,
    gate: &app::wiring::Gate,
    ledger: &mut Ledger,
    metrics: &mut RunMetrics,
    ctx: &RunContext<'_>,
) -> ExitCode {
    if let Some(seed) = seed {
        run_chain(
            run_dir,
            seed,
            opts,
            cfg,
            port,
            usage_asker,
            gate,
            ledger,
            metrics,
            ctx,
        )
        .await
    } else {
        run_resume(
            run_dir,
            opts,
            cfg,
            port,
            usage_asker,
            gate,
            ledger,
            metrics,
            ctx,
        )
        .await
    }
}

/// 校验健康探针与租约状态；异常时打印诊断并中止当前运行。
fn ensure_runtime_healthy(ctx: &RunContext<'_>, cancel: &Cancel) -> Result<(), ExitCode> {
    if ctx.lease_lost.load(Ordering::SeqCst) {
        eprintln!("app: wiring: 运行目录租约已失守，中止后续回合");
        return Err(finish(Exit::Failure));
    }
    if cancel.is_cancelled() || ctx.shutdown_cancel.is_cancelled() {
        eprintln!("app: wiring: 收到取消信号，中止后续回合");
        return Err(finish(Exit::Failure));
    }
    if let Health::Unhealthy { consecutive } = *ctx.health_rx.borrow()
        && consecutive >= app::wiring::HEALTH_FAIL_STREAK
    {
        eprintln!("app: wiring: 推理服务连续健康探针失败 ({consecutive})，中止后续回合");
        return Err(finish(Exit::Failure));
    }
    Ok(())
}

/// 采样显存读数并记录峰值与低余量告警。
fn observe_vram(ctx: &RunContext<'_>, metrics: &mut RunMetrics) {
    let sample = *ctx.vram_rx.borrow();
    metrics.observe_vram_mib(sample);
    if let Some(mib) = sample
        && mib < VRAM_LOW_RESERVE_WARN_MIB
    {
        tracing::warn!(
            reserve_mib = mib,
            floor_mib = VRAM_LOW_RESERVE_WARN_MIB,
            "vram reserve below warning floor"
        );
    }
}

/// 直播 `chain` / `resume` 开跑前对每个角色做一次心理增信；回放路径不得调用。
async fn maybe_augment_personas_once(
    world: &mut world::World,
    run_dir: &Path,
    actor_names: &[String],
    port: &dyn Ask,
    ledger: &mut Ledger,
    ctx: &RunContext<'_>,
) -> Result<(), ExitCode> {
    let cancel = world.cancel_handle();
    sync_world_cancel(ctx, &cancel);
    if run_cancelled(ctx, &cancel) {
        eprintln!("app: wiring: 心理增信前收到取消信号，中止运行");
        return Err(finish(Exit::Failure));
    }
    for actor in actor_names {
        if run_cancelled(ctx, &cancel) {
            eprintln!("app: wiring: 心理增信期间收到取消信号，中止运行");
            return Err(finish(Exit::Failure));
        }
        app::pipeline::maybe_augment_persona_once(world, run_dir, actor, port, ledger, &cancel)
            .await;
    }
    if run_cancelled(ctx, &cancel) {
        eprintln!("app: wiring: 心理增信期间收到取消信号，中止运行");
        return Err(finish(Exit::Failure));
    }
    Ok(())
}

/// 可选触发角色荣格人格演化闭环（仅在角色仍存活、重大事件且冷却期满足时调用 LLM）。
#[expect(
    clippy::too_many_arguments,
    reason = "演化闭环统一接收世界、运行目录、冷却表、端口与账本"
)]
async fn maybe_evolve_persona(
    world: &mut world::World,
    run_dir: &Path,
    actor: &str,
    turn: i64,
    trigger: &str,
    port: &dyn Ask,
    ledger: &mut Ledger,
    last_evolved: &mut BTreeMap<String, i64>,
    cancel: &Cancel,
) {
    if cancel.is_cancelled() || !app::pipeline::agent_alive(run_dir, actor) {
        return;
    }
    if let Some(&prev_turn) = last_evolved.get(actor)
        && turn.saturating_sub(prev_turn) < PERSONA_EVOLVE_COOLDOWN_TURNS
    {
        return;
    }
    let Some(raw_persona) = world.agent_persona(actor) else {
        return;
    };
    let Ok(persona) = serde_json::from_value::<kernel::schema::material_pack::Persona>(raw_persona)
    else {
        tracing::warn!(
            actor,
            turn,
            "persona json failed to deserialize for evolution"
        );
        return;
    };
    struct DynAsk<'a>(&'a dyn Ask);
    impl Ask for DynAsk<'_> {
        fn ask<'a>(
            &'a self,
            req: &'a kernel::schema::port::Request,
        ) -> kernel::schema::port::Pending<'a> {
            self.0.ask(req)
        }
    }
    let Some(shift) = app::pipeline::evolve_persona_jung_if_alive_until(
        run_dir,
        actor,
        &DynAsk(port),
        ledger,
        &persona,
        trigger,
        cancel,
    )
    .await
    else {
        return;
    };
    last_evolved.insert(actor.to_string(), turn);
    if !shift.changed.is_empty()
        && let Ok(updated) = serde_json::to_value(&shift.persona)
        && world.set_agent_persona(actor, &updated).is_err()
    {
        tracing::warn!(actor, turn, "failed to persist evolved persona");
    }
}

/// 提取并记录本回合 LLM `UsageEvent` 观测样本至 `RunMetrics` 与 `audit/llm_metrics.jsonl`。
fn flush_llm_usage(
    run_dir: &Path,
    turn: i64,
    usage_asker: Option<&Asker>,
    metrics: &mut RunMetrics,
) {
    let Some(asker) = usage_asker else {
        return;
    };
    let obs = asker.take_usage_observations();
    if obs.is_empty() {
        return;
    }
    metrics.record_usage_events(&obs);
    if let Err(err) = RunMetrics::append_llm_metrics_jsonl(run_dir, turn, &obs) {
        tracing::warn!(turn, error = %err, "failed to append audit/llm_metrics.jsonl");
    }
}

/// `chain` 与 `resume` 共用的单回合闭环。
#[expect(
    clippy::too_many_arguments,
    reason = "单回合闭环统一接收名册、评估、指标、演化冷却、端口与取消上下文"
)]
async fn step_turn(
    world: &mut world::World,
    run_dir: &Path,
    actor_names: &[String],
    turn_idx: usize,
    prior_evals: &[app::pipeline::AgentEval],
    model_name: &str,
    port: &dyn Ask,
    usage_asker: Option<&Asker>,
    save_checkpoint_now: bool,
    prune_checkpoints: usize,
    evolve_persona: bool,
    last_evolved: &mut BTreeMap<String, i64>,
    ledger: &mut Ledger,
    metrics: &mut RunMetrics,
    ctx: &RunContext<'_>,
) -> Result<TurnSample, ExitCode> {
    let turn_started = Instant::now();
    let cancel = world.cancel_handle();
    sync_world_cancel(ctx, &cancel);
    ensure_runtime_healthy(ctx, &cancel)?;
    observe_vram(ctx, metrics);
    let port = CancelAsk {
        inner: port,
        cancel: cancel.clone(),
    };
    let port: &dyn Ask = &port;

    let scheduled = world.next_scheduled_turn();
    let (actor, turn_class, cause_eid) = match scheduled {
        Some((actor, class, cause_eid)) => (actor, Some(class), cause_eid),
        None => {
            let Some(fallback_plan) =
                app::pipeline::plan_for_turn_with_actors(actor_names, turn_idx, prior_evals)
            else {
                return Err(finish(Exit::Failure));
            };
            (fallback_plan.who().to_string(), None, None)
        }
    };
    let goals: Vec<String> = prior_evals
        .iter()
        .find(|e| e.agent == actor)
        .map(|e| e.spawned_goals.clone())
        .unwrap_or_default();
    let mut perception = world.perceive_snapshot(&actor, PLANNER_MEM_LIMIT);
    let mut brief = world.actor_brief(&actor);
    perception.memories =
        app::planner::rank_planner_memories(world, &actor, &brief, &goals, PLANNER_MEM_LIMIT);

    // 零 LLM 跨回合 BDI：损坏落盘走 restore，失败即停，不静默重置。
    let persisted_bdi = world.agent_bdi_json(&actor);
    let bootstrap_goal = goals.first().map_or("", String::as_str);
    let Some(mut bdi) =
        app::pipeline::restore_agent_bdi(persisted_bdi.as_ref(), None, bootstrap_goal)
    else {
        eprintln!("app: wiring: 角色 {actor} 的 BDI 落盘损坏，中止本回合");
        return Err(finish(Exit::Failure));
    };
    let active_goal = app::pipeline::active_bdi_goal(&bdi.plan.text, &goals, &bdi.plan.tried);
    let planner_goals = app::pipeline::planner_goals_for_bdi(&active_goal, &goals, bdi.plan.stall);
    app::pipeline::note_plan_stall_sources(&actor, &bdi.plan.to_plan(), false);
    let persona_templates = app::pipeline::planner_persona_templates(world, &actor);

    let propose_started = Instant::now();
    let (mut proposal, mut source) = tokio::select! {
        res = app::planner::propose_action_with_brief_templates(&perception, &brief, &planner_goals, &persona_templates, port, model_name) => res,
        _ = wait_cancelled(cancel.clone()) => {
            eprintln!("app: wiring: 规划阶段收到取消信号，中止本回合");
            return Err(finish(Exit::Failure));
        }
    };

    ensure_runtime_healthy(ctx, &cancel)?;

    let saved_clock = world.clock_snapshot();
    let mut moved = false;
    let mut moved_from: Option<String> = None;
    if let Some(dest) = proposal.target_location.as_deref()
        && Some(dest) != perception.location.as_deref()
    {
        match world.move_agent(&actor, dest) {
            Ok(steps) if steps > 0 => {
                moved = true;
                moved_from = perception.location.clone();
                let from = perception.location.clone().unwrap_or_default();
                if let Err(err) = app::wiring::append_view_move(
                    run_dir,
                    u32::try_from(world.clock_snapshot().2).unwrap_or(0),
                    &actor,
                    &from,
                    dest,
                ) {
                    tracing::warn!(actor, dest, error = %err, "view move log failed");
                }
                let weather_mult =
                    1.0 + world.weather_level().clamp(0.0, 1.0) * TRAVEL_WEATHER_WEIGHT;
                let travel_h = (f64::from(u32::try_from(steps).unwrap_or(u32::MAX))
                    * TRAVEL_HOURS_PER_STEP
                    * weather_mult)
                    .min(TRAVEL_MAX_HOURS);
                if world.advance(Some(travel_h)).is_err() {
                    tracing::warn!(actor, dest, travel_h, "planner: move clock advance failed");
                }
            }
            Ok(_) => {}
            Err(_) => {
                tracing::warn!(actor, dest, "planner: move rejected");
            }
        }
    }
    if moved {
        // 移动后重感知并重规划，使规划格与随后见证/事件格对齐。
        perception = world.perceive_snapshot(&actor, PLANNER_MEM_LIMIT);
        brief = world.actor_brief(&actor);
        perception.memories = app::planner::rank_planner_memories(
            world,
            &actor,
            &brief,
            &planner_goals,
            PLANNER_MEM_LIMIT,
        );
        let (dest_proposal, dest_source) = tokio::select! {
            res = app::planner::propose_action_with_brief_templates(&perception, &brief, &planner_goals, &persona_templates, port, model_name) => res,
            _ = wait_cancelled(cancel.clone()) => {
                eprintln!("app: wiring: 移动后规划收到取消信号，中止本回合");
                rollback_pre_round_move(world, &actor, moved_from.as_deref(), saved_clock);
                return Err(finish(Exit::Failure));
            }
        };
        proposal = dest_proposal;
        source = dest_source;
        proposal.target_location = None;
        if let Err(code) = ensure_runtime_healthy(ctx, &cancel) {
            rollback_pre_round_move(world, &actor, moved_from.as_deref(), saved_clock);
            return Err(code);
        }
    }
    app::pipeline::retain_colocated_others(&mut proposal.others, &brief.co_located_agents);
    if !proposal.others.is_empty() {
        let mut identified = Vec::new();
        for name in &proposal.others {
            if let Some(raw) = world.agent_persona(name)
                && let Ok(persona) =
                    serde_json::from_value::<kernel::schema::material_pack::Persona>(raw)
            {
                identified.push((name.clone(), persona));
            } else {
                identified.push((
                    name.clone(),
                    kernel::schema::material_pack::Persona {
                        freud_id: name.clone(),
                        freud_core_conflict: String::new(),
                        freud_defenses: Vec::new(),
                        jung_archetype: String::new(),
                        jung_individuation_stage: String::new(),
                        consistency_rules: Vec::new(),
                        freud_superego: None,
                        jung_shadow: None,
                    },
                ));
            }
        }
        proposal.others =
            app::pipeline::filter_others_by_identity(port, ledger, &identified, &proposal.action)
                .await;
    }
    let propose_ms = propose_started.elapsed().as_secs_f64() * 1000.0;
    let llm_ok = source == app::planner::ProposalSource::Llm;
    let plan = app::planner::to_plan(&actor, &proposal, cause_eid);
    tracing::debug!(?source, actor, "planned turn");
    let round_started = Instant::now();
    match world::asm::engine::run_round(world, &plan, turn_class, port).await {
        Ok(summary) => {
            let round_ms = round_started.elapsed().as_secs_f64() * 1000.0;
            let mut traded = false;
            let action_won = summary.judge_state == world::mech::judge::Voted::Ok
                && !world.last_turn_metrics().major_event;
            if let Some(trade) = proposal.trade.as_ref()
                && action_won
            {
                if world
                    .apply_trade(&trade.mode, &actor, &trade.dst, &trade.good, trade.qty)
                    .is_ok()
                {
                    traded = true;
                } else {
                    tracing::warn!(
                        actor,
                        mode = %trade.mode,
                        dst = %trade.dst,
                        good = %trade.good,
                        qty = trade.qty,
                        "planner: trade rejected"
                    );
                }
            }
            let tm = world.take_turn_metrics();
            let (progressed, blocked) = app::pipeline::bdi_round_outcome(
                summary.judge_state == world::mech::judge::Voted::Ok,
                tm.major_event,
            );
            let transition = bdi.step(&active_goal, progressed, blocked);
            app::pipeline::note_plan_stall_sources(&actor, &bdi.plan.to_plan(), proposal.in_loop);
            if transition == BdiTransition::ReplanRequired {
                let _ = bdi.mark_abandoned(&active_goal);
                tracing::info!(actor, turn = summary.turn, "bdi requested replan");
            } else if app::pipeline::bdi_goal_completed(
                &active_goal,
                &goals,
                progressed && !blocked,
            ) {
                let _ = bdi.mark_completed(&active_goal);
                tracing::info!(actor, turn = summary.turn, "bdi marked goal completed");
            }
            if world.set_agent_bdi_json(&actor, &bdi.to_json()).is_err() {
                tracing::warn!(actor, turn = summary.turn, "failed to persist BdiSnapshot");
            }
            let anxiety = world
                .actor_brief(&actor)
                .needs
                .get("safety")
                .copied()
                .map(|safety| (1.0 - safety).clamp(0.0, 1.0))
                .unwrap_or(0.2);
            let decayed = mind::sim::drives::apply_trauma_decay(world.agent_trauma(&actor), 0.08);
            let next_trauma = decayed.max(anxiety);
            world.set_agent_trauma(&actor, next_trauma);
            if evolve_persona && tm.major_event {
                maybe_evolve_persona(
                    world,
                    run_dir,
                    &actor,
                    summary.turn,
                    &proposal.action,
                    port,
                    ledger,
                    last_evolved,
                    &cancel,
                )
                .await;
                if run_cancelled(ctx, &cancel) {
                    eprintln!("app: wiring: 人格演化期间收到取消信号，中止后续回合");
                    return Err(finish(Exit::Failure));
                }
            }
            flush_llm_usage(run_dir, summary.turn, usage_asker, metrics);
            let checkpoint_ms = if save_checkpoint_now {
                let ckpt_started = Instant::now();
                if let Err(err) = world.save_checkpoint(summary.turn) {
                    eprintln!(
                        "app: wiring: 第 {} 回合后写断点档失败（中止）：{err}",
                        summary.turn
                    );
                    return Err(finish(Exit::Failure));
                }
                if prune_checkpoints > 0 {
                    match world.prune_checkpoints(prune_checkpoints) {
                        Ok(pruned) if pruned > 0 => {
                            tracing::debug!(
                                pruned,
                                keep = prune_checkpoints,
                                "pruned old checkpoints"
                            );
                        }
                        Ok(_) => {}
                        Err(err) => {
                            tracing::warn!(
                                keep = prune_checkpoints,
                                error = %err,
                                "failed to prune checkpoints"
                            );
                        }
                    }
                }
                ckpt_started.elapsed().as_secs_f64() * 1000.0
            } else {
                0.0
            };
            let (note_rumors, note_deaths) = parse_settle_emergence(&summary.settle_notes);
            let rumors = u64::from(tm.rumors_propagated).max(note_rumors);
            let deaths = u64::from(tm.deaths).max(note_deaths);
            let total_ms = turn_started.elapsed().as_secs_f64() * 1000.0;
            Ok(TurnSample {
                turn: summary.turn,
                propose_ms,
                round_ms,
                checkpoint_ms,
                eval_ms: 0.0,
                total_ms,
                llm_ok,
                events: u64::try_from(summary.turn_record.eids.len()).unwrap_or(u64::MAX),
                moved: moved || tm.moved,
                traded: traded || tm.traded,
                debts_added: u64::from(tm.debts_added),
                debts_overdue: u64::from(tm.debts_overdue),
                exposure_penalties: u64::from(tm.exposure_penalties),
                deaths,
                rumors,
                findings: u64::try_from(summary.findings.len())
                    .unwrap_or(u64::MAX)
                    .saturating_add(u64::from(tm.major_event)),
            })
        }
        Err(err) => {
            // 库中止已恢复回合内钟面；回合前跨格移动仍发生在 `run_round` 之前，必须回滚。
            rollback_pre_round_move(world, &actor, moved_from.as_deref(), saved_clock);
            flush_llm_usage(run_dir, saved_clock.2, usage_asker, metrics);
            match err {
                Refuse::State(fault) => {
                    eprintln!("app: wiring: 第 {turn_idx} 回合被中止：{fault}");
                    Err(finish(exit_code(&fault)))
                }
                other => {
                    eprintln!("app: wiring: 第 {turn_idx} 回合失败：{other}");
                    Err(finish(Exit::Failure))
                }
            }
        }
    }
}

/// 判定某回合下标（0-based）是否命中给定节奏间隔（`every == 0` 仅收尾执行）。
fn should_run_cadence(step_idx: u32, total: u32, every: u32) -> bool {
    let is_last = step_idx + 1 >= total;
    if is_last {
        return true;
    }
    every > 0 && (step_idx + 1).is_multiple_of(every)
}

/// 写出结构化运行报告（失败仅打印警告，不覆盖已有退出结论）。
fn flush_metrics(run_dir: &Path, opts: &RunOptions, metrics: &mut RunMetrics, ledger: &mut Ledger) {
    metrics.sync_ledger(ledger);
    let path = opts.report_path(run_dir);
    if let Err(err) = metrics.write_report_json(&path, ledger) {
        eprintln!(
            "app: metrics: 运行报告落盘失败（{}）：{err}",
            path.display()
        );
    }
}

/// 中途刷新角色评估：`load_world` / 导出失败即停，不沿用旧 `spawned_goals`。
fn refresh_prior_evals(
    run_dir: &Path,
    strict: bool,
    ledger: &mut Ledger,
) -> Result<Vec<app::pipeline::AgentEval>, ExitCode> {
    match app::pipeline::refresh_agent_eval(run_dir, strict, ledger) {
        Ok((_, evals)) => Ok(evals),
        Err(err) => {
            eprintln!("app: wiring: 中途评估刷新失败（不沿用旧目标）：{err}");
            ledger.degrade(
                SinkKind::AdapterBadJson,
                Ctx {
                    kind: Model::JudgeAgency,
                    domain: Domain::Storygen,
                    run_dir: Some(run_dir),
                },
                &err,
            );
            Err(finish(Exit::Failure))
        }
    }
}

/// 回合前跨格移动发生在 `run_round` 之前；失败或取消时把位置与旅行钟面滚回。
fn rollback_pre_round_move(
    world: &mut world::World,
    actor: &str,
    moved_from: Option<&str>,
    saved_clock: (u32, Option<f64>, i64),
) {
    if let Some(prev) = moved_from
        && world.move_agent(actor, prev).is_err()
    {
        tracing::warn!(
            actor,
            prev,
            "planner: failed to roll back move_agent after turn failure"
        );
    }
    if world
        .restore_clock(saved_clock.0, saved_clock.1, saved_clock.2)
        .is_err()
    {
        tracing::warn!(
            actor,
            "planner: failed to roll back clock after turn failure"
        );
    }
}

/// 绑定世界令牌，并把已置位的进程取消同步过去。
fn attach_world_cancel(
    ctx: &RunContext<'_>,
    world: &mut world::World,
) -> tokio::task::JoinHandle<()> {
    world.adopt_cancel(ctx.shutdown_cancel.clone());
    let world_cancel = world.cancel_handle();
    bind_cancel_slot(ctx.cancel_slot, world_cancel.clone());
    sync_world_cancel(ctx, &world_cancel);
    spawn_cancel_bridge(ctx.shutdown_cancel.clone(), world_cancel)
}

/// 绑定活跃世界的取消句柄至租约续租槽位。
fn bind_cancel_slot(slot: &Mutex<Option<Cancel>>, cancel: Cancel) {
    let mut guard = match slot.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    *guard = Some(cancel);
}

/// ⑥ `chain`：装配世界 → 轮转推进 `turns` 回合并按节奏落断点档/评估/守恒 → 导出产物与运行报告。
#[expect(
    clippy::too_many_arguments,
    reason = "薄壳子命令入口聚合配置、端口、账本、指标与运行上下文"
)]
async fn run_chain(
    run_dir: &Path,
    seed: i64,
    opts: &RunOptions,
    cfg: &Config,
    port: &dyn Ask,
    usage_asker: Option<&Asker>,
    gate: &app::wiring::Gate,
    ledger: &mut Ledger,
    metrics: &mut RunMetrics,
    ctx: &RunContext<'_>,
) -> ExitCode {
    let args = app::wiring::Args {
        run_dir: run_dir.to_path_buf(),
        seed,
        config: cfg.worldsim.clone(),
    };
    let mut world = match app::wiring::build_world(&args, port) {
        Ok(world) => world,
        Err(err) => {
            eprintln!("app: wiring: 世界装配失败（{}）：{err}", run_dir.display());
            return finish(Exit::Failure);
        }
    };
    let actor_names = app::pipeline::load_actor_names(run_dir);
    let mut prior_evals = app::pipeline::load_agent_eval(run_dir);
    if app::pipeline::plan_for_turn_with_actors(&actor_names, 0, &prior_evals).is_none() {
        eprintln!(
            "app: wiring: 运行目录缺回合计划输入（{}cards.yaml 的角色卡）",
            run_dir.display()
        );
        return finish(Exit::Failure);
    }
    let stop = attach_world_cancel(ctx, &mut world);
    let _slot_guard = CancelSlotGuard(ctx.cancel_slot);
    if ctx.shutdown_cancel.is_cancelled() {
        stop.abort();
        drop(world);
        flush_metrics(run_dir, opts, metrics, ledger);
        eprintln!("app: wiring: 收到取消信号，中止 chain 装配后启动");
        return finish(Exit::Failure);
    }
    if opts.bootstrap_baseline {
        let era = app::pipeline::read_world_era(run_dir);
        let boot_port = CancelAsk {
            inner: port,
            cancel: ctx.shutdown_cancel.clone(),
        };
        let baseline = tokio::select! {
            baseline = app::wiring::derive_world_baseline(&boot_port, &era, ledger) => baseline,
            () = wait_cancelled(ctx.shutdown_cancel.clone()) => {
                stop.abort();
                drop(world);
                flush_metrics(run_dir, opts, metrics, ledger);
                eprintln!("app: wiring: bootstrap 期间收到取消信号，中止 chain");
                return finish(Exit::Failure);
            }
        };
        if let Err(err) = app::pipeline::save_world_baseline(run_dir, &baseline, ledger) {
            tracing::warn!(error = %err, "bootstrap baseline save failed (continuing)");
        } else {
            tracing::info!(era = %era, "bootstrapped world_baseline.json before turn 0");
        }
    }
    let mut last_evolved: BTreeMap<String, i64> = BTreeMap::new();
    let mut conservation_err = false;
    if opts.cassette_replay.is_none()
        && let Err(code) =
            maybe_augment_personas_once(&mut world, run_dir, &actor_names, port, ledger, ctx).await
    {
        stop.abort();
        drop(world);
        flush_metrics(run_dir, opts, metrics, ledger);
        return code;
    }
    for turn in 0..opts.turns {
        let idx = usize::try_from(turn).unwrap_or(0);
        let save_ckpt = should_run_cadence(turn, opts.turns, opts.checkpoint_every);
        let mut sample = match step_turn(
            &mut world,
            run_dir,
            &actor_names,
            idx,
            &prior_evals,
            &cfg.model_name,
            port,
            usage_asker,
            save_ckpt,
            opts.prune_checkpoints,
            opts.evolve_persona,
            &mut last_evolved,
            ledger,
            metrics,
            ctx,
        )
        .await
        {
            Ok(sample) => sample,
            Err(code) => {
                stop.abort();
                drop(world);
                flush_metrics(run_dir, opts, metrics, ledger);
                return code;
            }
        };
        if opts.audit_every > 0
            && (turn + 1).is_multiple_of(opts.audit_every)
            && world.check_conservation().is_err()
        {
            conservation_err = true;
            metrics.set_conservation_error(true);
            eprintln!("app: audit: 周期守恒对账不一致（turn={}）", sample.turn);
            if gate.strict() {
                stop.abort();
                drop(world);
                flush_metrics(run_dir, opts, metrics, ledger);
                return finish(Exit::Failure);
            }
        }
        if turn + 1 < opts.turns && should_run_cadence(turn, opts.turns, opts.eval_every) {
            let eval_started = Instant::now();
            match refresh_prior_evals(run_dir, gate.strict(), ledger) {
                Ok(evals) => prior_evals = evals,
                Err(code) => {
                    stop.abort();
                    drop(world);
                    flush_metrics(run_dir, opts, metrics, ledger);
                    return code;
                }
            }
            sample.eval_ms = eval_started.elapsed().as_secs_f64() * 1000.0;
        }
        metrics.push_turn(sample);
    }
    stop.abort();
    if opts.prune_checkpoints > 0
        && let Err(err) = world.prune_checkpoints(opts.prune_checkpoints)
    {
        tracing::warn!(keep = opts.prune_checkpoints, error = %err, "final checkpoint prune failed");
    }
    if world.check_conservation().is_err() {
        conservation_err = true;
        metrics.set_conservation_error(true);
        eprintln!("app: audit: 守恒对账不一致（chain 结束）");
    }
    let final_day = world.day();
    drop(world);
    match app::pipeline::finalize_worldsim_artifacts_until(
        run_dir,
        Some(final_day),
        port,
        gate.strict(),
        ledger,
        &ctx.shutdown_cancel,
    )
    .await
    {
        Ok((Some(path), evals)) => {
            eprintln!(
                "app: worldsim: 完成（pack={}, agents={}）",
                path.display(),
                evals.len()
            );
        }
        Ok((None, _)) => {}
        Err(err) => {
            eprintln!("app: worldsim: 收尾导出失败：{err}");
            flush_metrics(run_dir, opts, metrics, ledger);
            return finish(Exit::Failure);
        }
    }
    flush_metrics(run_dir, opts, metrics, ledger);
    if conservation_err && gate.strict() {
        return finish(Exit::Failure);
    }
    finish(Exit::Ok)
}

/// ⑦ `resume`：从既有 `run_dir` 的 checkpoint 恢复出世界并走统一 `step_turn` 闭环推进 `turns` 回合。
#[expect(
    clippy::too_many_arguments,
    reason = "薄壳子命令入口聚合配置、端口、账本、指标与运行上下文"
)]
async fn run_resume(
    run_dir: &Path,
    opts: &RunOptions,
    cfg: &Config,
    port: &dyn Ask,
    usage_asker: Option<&Asker>,
    gate: &app::wiring::Gate,
    ledger: &mut Ledger,
    metrics: &mut RunMetrics,
    ctx: &RunContext<'_>,
) -> ExitCode {
    let mut world = tokio::select! {
        resumed = world::asm::engine::resume(run_dir, port) => match resumed {
            Ok(world) => world,
            Err(err) => {
                eprintln!(
                    "app: wiring: checkpoint 恢复失败（{}）：{err}",
                    run_dir.display()
                );
                return finish(Exit::Failure);
            }
        },
        () = wait_cancelled(ctx.shutdown_cancel.clone()) => {
            eprintln!("app: wiring: checkpoint 恢复期间收到取消信号");
            return finish(Exit::Failure);
        }
    };
    if let Err(err) = world.adopt_worldsim(cfg.worldsim.clone()) {
        eprintln!(
            "app: wiring: 续跑采用 worldsim 失败（{}）：{err}",
            run_dir.display()
        );
        return finish(Exit::Config);
    }
    let actor_names = app::pipeline::load_actor_names(run_dir);
    let start_turn = usize::try_from(world.turn()).unwrap_or(0);
    let mut prior_evals = app::pipeline::load_agent_eval(run_dir);
    let stop = attach_world_cancel(ctx, &mut world);
    let _slot_guard = CancelSlotGuard(ctx.cancel_slot);
    if ctx.shutdown_cancel.is_cancelled() {
        stop.abort();
        drop(world);
        flush_metrics(run_dir, opts, metrics, ledger);
        eprintln!("app: wiring: 收到取消信号，中止 resume 启动");
        return finish(Exit::Failure);
    }
    let mut last_evolved: BTreeMap<String, i64> = BTreeMap::new();
    let mut conservation_err = false;
    if opts.cassette_replay.is_none()
        && let Err(code) =
            maybe_augment_personas_once(&mut world, run_dir, &actor_names, port, ledger, ctx).await
    {
        stop.abort();
        drop(world);
        flush_metrics(run_dir, opts, metrics, ledger);
        return code;
    }
    for offset in 0..opts.turns {
        let turn_idx = start_turn.saturating_add(usize::try_from(offset).unwrap_or(0));
        let save_ckpt = should_run_cadence(offset, opts.turns, opts.checkpoint_every);
        let mut sample = match step_turn(
            &mut world,
            run_dir,
            &actor_names,
            turn_idx,
            &prior_evals,
            &cfg.model_name,
            port,
            usage_asker,
            save_ckpt,
            opts.prune_checkpoints,
            opts.evolve_persona,
            &mut last_evolved,
            ledger,
            metrics,
            ctx,
        )
        .await
        {
            Ok(sample) => sample,
            Err(code) => {
                stop.abort();
                drop(world);
                flush_metrics(run_dir, opts, metrics, ledger);
                return code;
            }
        };
        if opts.audit_every > 0
            && (offset + 1).is_multiple_of(opts.audit_every)
            && world.check_conservation().is_err()
        {
            conservation_err = true;
            metrics.set_conservation_error(true);
            eprintln!("app: audit: 周期守恒对账不一致（turn={}）", sample.turn);
            if gate.strict() {
                stop.abort();
                drop(world);
                flush_metrics(run_dir, opts, metrics, ledger);
                return finish(Exit::Failure);
            }
        }
        if offset + 1 < opts.turns && should_run_cadence(offset, opts.turns, opts.eval_every) {
            let eval_started = Instant::now();
            match refresh_prior_evals(run_dir, gate.strict(), ledger) {
                Ok(evals) => prior_evals = evals,
                Err(code) => {
                    stop.abort();
                    drop(world);
                    flush_metrics(run_dir, opts, metrics, ledger);
                    return code;
                }
            }
            sample.eval_ms = eval_started.elapsed().as_secs_f64() * 1000.0;
        }
        metrics.push_turn(sample);
    }
    stop.abort();
    if opts.prune_checkpoints > 0
        && let Err(err) = world.prune_checkpoints(opts.prune_checkpoints)
    {
        tracing::warn!(keep = opts.prune_checkpoints, error = %err, "final checkpoint prune failed");
    }
    if world.check_conservation().is_err() {
        conservation_err = true;
        metrics.set_conservation_error(true);
        eprintln!("app: audit: 守恒对账不一致（resume 结束）");
    }
    let final_day = world.day();
    drop(world);
    if let Err(err) = app::pipeline::finalize_worldsim_artifacts_until(
        run_dir,
        Some(final_day),
        port,
        gate.strict(),
        ledger,
        &ctx.shutdown_cancel,
    )
    .await
    {
        eprintln!("app: worldsim: 续跑后导出失败：{err}");
        flush_metrics(run_dir, opts, metrics, ledger);
        return finish(Exit::Failure);
    }
    flush_metrics(run_dir, opts, metrics, ledger);
    if conservation_err && gate.strict() {
        return finish(Exit::Failure);
    }
    finish(Exit::Ok)
}

/// 按策略挂载并按需轮转 `judge_cache.jsonl`。
fn attach_cache_with_policy(
    run_dir: &Path,
    opts: &RunOptions,
    asker: &mut Asker,
    ledger: &mut Ledger,
    metrics: &mut RunMetrics,
) {
    if opts.no_cache {
        return;
    }
    let cache_path = run_dir.join(JUDGE_CACHE_FILE);
    if opts.max_cache_mb > 0 {
        match app::wiring::rotate_judge_cache_if_oversized(&cache_path, opts.max_cache_mb) {
            Ok(true) => {
                eprintln!(
                    "app: wiring: judge_cache 超过 {} MiB，已轮转为 .bak",
                    opts.max_cache_mb
                );
            }
            Ok(false) => {}
            Err(err) => {
                let note = format!("judge_cache rotate failed: {err}");
                eprintln!("app: wiring: {note}");
                ledger.degrade(
                    SinkKind::LlmCacheCorruptLine,
                    Ctx {
                        kind: Model::JudgeAgency,
                        domain: Domain::Storygen,
                        run_dir: Some(run_dir),
                    },
                    &note,
                );
                metrics.record_degrade(1);
            }
        }
    }
    if let Err(err) = asker.attach_judge_cache(&cache_path) {
        let note = format!("judge_cache open failed: {err}");
        eprintln!("app: wiring: {note}（继续无缓存）");
        ledger.degrade(
            SinkKind::LlmCacheCorruptLine,
            Ctx {
                kind: Model::JudgeAgency,
                domain: Domain::Storygen,
                run_dir: Some(run_dir),
            },
            &note,
        );
        metrics.record_degrade(1);
    }
}
