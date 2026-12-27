//! 唯一可执行入口（薄壳）：`#[tokio::main]`、启动序 / 关闭序、子命令分派、退出码映射。
//!
//! 本文件是**薄壳**：不含业务逻辑、不定义错误枚举，只做「解析 → 装载 → 初始化 → 接线 →
//! 启动三段 → 取租约 → 分派 → 停机 → 关闭三段 → 退出码」十步。
//!
//! # 进程纪律
//!
//! # 实现期定夺（规格未逐字可编译 / 未定，逐条注明依据）

#![forbid(unsafe_code)]
#![warn(unreachable_pub)]
#![warn(missing_debug_implementations)]
#![warn(missing_docs)]

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use app::cli::{Cli, Command, Exit, exit_code};
use app::config::Config;
use app::metrics::{RUN_REPORT_REL_PATH, RunMetrics, TurnSample, parse_settle_emergence};
use app::wiring::Asker;
use clap::Parser as _;
use kernel::schema::consts::{Domain, Model};
use kernel::schema::port::{Ask, Cancel, Ctx, Kind as SinkKind, Ledger, Pending, Reply, Request};
use kernel::schema::tuning::{LLM_CLIENT_READY_BUDGET_S, USAGE_CODE};
use llm::client::Health;
use mind::sim::bdi::{BdiSnapshot, BdiTransition};
use world::asm::engine::Refuse;

/// run_dir 级租约的文件名（与 `world` 装配期租约同源：`run_dir/.world-lease`）。
const LEASE_FILE: &str = ".world-lease";

/// 持久化 LLM 判定缓存文件名（随 `run_dir` 走）。
const JUDGE_CACHE_FILE: &str = "judge_cache.jsonl";

/// 未显式传入 `--config-dir` 时的缺省配置目录。
const DEFAULT_CONFIG_DIR: &str = "configs";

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

/// 长跑节奏旋钮与报告配置。
#[derive(Clone, Debug)]
struct RunOptions {
    turns: u32,
    checkpoint_every: u32,
    eval_every: u32,
    audit_every: u32,
    report_json: Option<PathBuf>,
    no_cache: bool,
    evolve_persona: bool,
    prune_checkpoints: usize,
    max_cache_mb: u64,
    bootstrap_baseline: bool,
}

impl RunOptions {
    fn report_path(&self, run_dir: &Path) -> PathBuf {
        self.report_json
            .clone()
            .unwrap_or_else(|| run_dir.join(RUN_REPORT_REL_PATH))
    }
}

/// 运行期共享上下文（健康探针 + 显存探针 + 租约失守标志 + 活跃取消句柄槽位）。
struct RunContext<'a> {
    health_rx: &'a tokio::sync::watch::Receiver<Health>,
    vram_rx: &'a tokio::sync::watch::Receiver<Option<u64>>,
    lease_lost: &'a AtomicBool,
    cancel_slot: &'a Mutex<Option<Cancel>>,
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

/// tracing 初始化；级别来源是 `Config.log_level`（**本函数不读 env**）。
fn init_tracing(
    level: tracing::Level,
) -> Result<(), Box<dyn std::error::Error + Send + Sync + 'static>> {
    tracing_subscriber::fmt().with_max_level(level).try_init()
}

/// 唯一可执行入口：薄壳序十步（`refactor-spec-v2/specs/app.md:104`）。
#[tokio::main]
async fn main() -> ExitCode {
    // ① 解析命令行：clap 的用法错误由 parse 接管（64 / EX_USAGE），不进 Exit 闭集。
    let cli = parse();

    // 离线/只读子命令早退：不看推理配置、不建客户端、不起推理子进程。
    match &cli.cmd {
        Command::CheckRunDir { run_dir } => return report(run_dir),
        Command::Init {
            run_dir,
            config_dir,
            partial,
            force,
        } => {
            let cfg_dir = config_dir
                .clone()
                .unwrap_or_else(|| PathBuf::from(DEFAULT_CONFIG_DIR));
            return run_init(run_dir, &cfg_dir, partial.as_deref(), *force);
        }
        Command::Validate {
            run_dir,
            config_dir,
        } => {
            let cfg_dir = config_dir
                .clone()
                .unwrap_or_else(|| PathBuf::from(DEFAULT_CONFIG_DIR));
            return run_validate(run_dir, &cfg_dir);
        }
        Command::Inspect {
            run_dir,
            format,
            from_turn,
            actor,
        } => {
            return run_inspect(run_dir, *format, *from_turn, actor.as_deref());
        }
        Command::Export {
            run_dir,
            verify_only,
        } => {
            return run_export(run_dir, *verify_only);
        }
        Command::Rewind {
            run_dir,
            to_turn,
            force,
            ..
        } => {
            return run_rewind(run_dir, *to_turn, *force);
        }
        Command::Inject {
            run_dir,
            config_dir,
            actor,
            text,
            others,
        } => {
            let cfg_dir = config_dir
                .clone()
                .unwrap_or_else(|| PathBuf::from(DEFAULT_CONFIG_DIR));
            return run_inject(run_dir, &cfg_dir, actor, text, others).await;
        }
        Command::Chain { .. } | Command::Resume { .. } => {}
    }

    // ② 装载配置：Err ⇒ 打印后 exit(2)（Exit::Config）。
    let config_dir = config_dir(&cli.cmd);
    let cfg = match app::config::load(&config_dir) {
        Ok(cfg) => cfg,
        Err(err) => {
            eprintln!(
                "app: config: 配置装载失败（{}）：{err}",
                config_dir.display()
            );
            std::process::exit(i32::from(Exit::Config.code()));
        }
    };

    // ③ 初始化 tracing：级别来自配置，main 只消费不读 env。
    if let Err(err) = init_tracing(cfg.log_level) {
        eprintln!("app: wiring: tracing 初始化失败：{err}");
        return finish(Exit::Failure);
    }

    // ④ 接线：判定端口（Client 的唯一构造点）→ 传输对象 → 账本 → 显存采样任务。
    let mut asker = match app::wiring::llm_ask_port(&cfg.strata) {
        Ok(asker) => asker.with_model(cfg.model_name.clone()),
        Err(err) => {
            eprintln!("app: wiring: 判定端口构造失败：{err}");
            return finish(Exit::Failure);
        }
    };
    if let Some(effort) = cfg.reasoning_effort.clone() {
        asker = asker.with_reasoning_effort(Some(effort));
    }
    let transport = asker.client().transport().clone();
    let mut ledger = app::wiring::decon_ledger();
    // `DEGRADE_STRICT` 的唯一注入点（`refactor-spec-v2/specs/app.md:81`）：读数只在
    // `app::config`，注入在 `app::wiring::Gate`，本文件只把两者接起来。
    let gate = app::wiring::Gate::new(app::config::degrade_strict());
    let (vram, vram_rx) = app::wiring::spawn_vram_probe_watch(transport.clone());

    // 提前启动全局 Ctrl-C 取消监听，覆盖 `await_ready` 与慢 LLM `propose_action` 阶段。
    let shutdown_cancel = Cancel::new();
    let global_stop = spawn_stop(shutdown_cancel.clone());

    // ⑤ 启动序（M9 三段，**序不可换**——`refactor-spec-v2/specs/app.md:87`-`:89`）：
    //    ① 拉起推理服务进程 → ② 等 `/health` 就绪 → ③ 起运行期健康探针。
    let spec = match app::config::inference(&config_dir) {
        Ok(spec) => spec,
        Err(err) => {
            eprintln!("app: config: 推理服务拉起规格读定失败：{err}");
            global_stop.abort();
            vram.abort();
            return finish(Exit::Failure);
        }
    };
    let mut child = match app::wiring::spawn_inference(&spec) {
        Ok(child) => child,
        Err(err) => {
            eprintln!("app: wiring: 推理服务进程拉起失败：{err}");
            global_stop.abort();
            vram.abort();
            return finish(Exit::Failure);
        }
    };
    // ② 就绪等待：支持 Ctrl-C 即时中断收尾。
    let ready_res = tokio::select! {
        res = app::wiring::await_ready(&transport, Duration::from_secs(LLM_CLIENT_READY_BUDGET_S)) => res,
        _ = wait_cancelled(shutdown_cancel.clone()) => {
            eprintln!("app: wiring: 收到取消信号，终止推理服务就绪等待");
            global_stop.abort();
            if let Err(err) = app::wiring::stop_inference(&mut child) {
                eprintln!("app: wiring: 推理服务进程终止失败：{err}");
            }
            vram.abort();
            return finish(Exit::Failure);
        }
    };
    if let Err(err) = ready_res {
        eprintln!("app: wiring: 推理服务就绪等待失败：{err}");
        global_stop.abort();
        if let Err(err) = app::wiring::stop_inference(&mut child) {
            eprintln!("app: wiring: 推理服务进程终止失败：{err}");
        }
        vram.abort();
        return finish(Exit::Failure);
    }
    // ③ 运行期健康探针：只采样与广播，记账在主线程消费 receiver 后完成。
    let health_rx = app::wiring::spawn_health_probe(transport.clone());

    // ⑥ run_dir 级租约：`Chain` / `Resume` 取；其余只读/离线子命令已在上方早退。
    let lease = match acquire_lease(&cli.cmd) {
        Ok(lease) => lease,
        Err(err) => {
            eprintln!("app: wiring: 运行目录租约取得失败：{err}");
            global_stop.abort();
            if let Err(err) = app::wiring::stop_inference(&mut child) {
                eprintln!("app: wiring: 推理服务进程终止失败：{err}");
            }
            vram.abort();
            return finish(Exit::Failure);
        }
    };

    let lease_ttl_ms = lease.lease.ttl_ms;
    let lease_arc = Arc::new(Mutex::new(lease));
    let lease_lost = Arc::new(AtomicBool::new(false));
    let cancel_slot: Arc<Mutex<Option<Cancel>>> = Arc::new(Mutex::new(None));
    let renew_task = spawn_lease_renewer(
        Arc::clone(&lease_arc),
        lease_ttl_ms,
        Arc::clone(&cancel_slot),
        Arc::clone(&lease_lost),
    );
    let run_ctx = RunContext {
        health_rx: &health_rx,
        vram_rx: &vram_rx,
        lease_lost: &lease_lost,
        cancel_slot: &cancel_slot,
    };

    // ⑦ 子命令分派：穷尽匹配。
    let outcome = match &cli.cmd {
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
            ..
        } => {
            let opts = RunOptions {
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
            };
            let mut metrics = RunMetrics::new("chain", gate.strict());
            attach_cache_with_policy(run_dir, &opts, &mut asker, &mut ledger, &mut metrics);
            chain(
                run_dir,
                *seed,
                &opts,
                &cfg,
                &asker,
                &gate,
                &mut ledger,
                &mut metrics,
                &run_ctx,
            )
            .await
        }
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
            ..
        } => {
            let opts = RunOptions {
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
            };
            let mut metrics = RunMetrics::new("resume", gate.strict());
            attach_cache_with_policy(run_dir, &opts, &mut asker, &mut ledger, &mut metrics);
            resume(
                run_dir,
                &opts,
                &cfg.model_name,
                &asker,
                &gate,
                &mut ledger,
                &mut metrics,
                &run_ctx,
            )
            .await
        }
        // 上面已早退；保留本臂使 `Command` 新增变体时仍在编译期报错。
        Command::Init { .. }
        | Command::Validate { .. }
        | Command::Rewind { .. }
        | Command::Inject { .. }
        | Command::Inspect { .. }
        | Command::Export { .. }
        | Command::CheckRunDir { .. } => finish(Exit::Ok),
    };

    // ⑧ 停掉全局取消监听与租约续租任务并汇总未消费的账本条目（不静默丢弃 `ledger`）。
    global_stop.abort();
    renew_task.abort();
    let _ = renew_task.await;
    report_ledger(&ledger);

    // ⑨ 关闭序（M9 三段，**序不可换**）：
    //    ① 控制面卸载 → ② drop 客户端 → ③ 终止进程。
    //    卸载失败**打印后继续**：后两段（drop 客户端、终止进程）必须执行，否则子进程泄漏。
    if let Err(err) = app::wiring::unload_models(&transport, &cfg.model_name).await {
        eprintln!("app: wiring: 推理服务控制面卸载失败：{err}");
    }
    // ② drop 客户端：连接池随最后一个句柄释放。
    //    探针与显存采样任务各持一份传输对象克隆，故一并停掉 / 丢弃，让句柄真正归零。
    vram.abort();
    drop(vram_rx);
    drop(health_rx);
    drop(transport);
    drop(asker);
    // ③ 终止进程：kill + wait；已退出的子进程不再 kill，只回收状态。
    if let Err(err) = app::wiring::stop_inference(&mut child) {
        eprintln!("app: wiring: 推理服务进程终止失败：{err}");
    }
    // 租约随本作用域结束释放（`Lock` 的 `Drop` 只删「owner 仍是本 owner」的锁文件）。
    if let Ok(mut guard) = lease_arc.lock()
        && let Err(err) = app::roundlock::release_round_lock(&mut guard)
    {
        eprintln!("app: wiring: 运行目录租约释放失败：{err}");
    }
    drop(lease_arc);

    // ⑩ 退出码映射（分派处已按 Exit / exit_code 折好）。
    outcome
}

/// 后台周期续租任务：每 `ttl_ms / 3` 续租一次；失守则置位 `lease_lost` 并取消活跃世界。
fn spawn_lease_renewer(
    lease: Arc<Mutex<app::roundlock::Lock>>,
    ttl_ms: u64,
    cancel_slot: Arc<Mutex<Option<Cancel>>>,
    lease_lost: Arc<AtomicBool>,
) -> tokio::task::JoinHandle<()> {
    let period_ms = (ttl_ms / 3).max(LEASE_RENEW_FLOOR_MS);
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_millis(period_ms));
        // 首拍立即触发，先消费掉，避免刚取得租约即多余重写一次磁盘。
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

/// 将进程级账本中记录的降级/丢弃计数与尾部明细输出到 stderr（避免静默丢弃）。
fn report_ledger(ledger: &Ledger) {
    if ledger.counts().is_empty() {
        return;
    }
    let mut out = String::new();
    let _ = writeln!(out, "app: ledger: non-empty entries detected:");
    for ((ns, kind), count) in ledger.counts() {
        let _ = writeln!(out, "  [{ns}] {}: {count}", kind.as_str());
    }
    for entry in ledger.tail() {
        let _ = writeln!(
            out,
            "  detail [{}] {}: {}",
            entry.ns.as_str(),
            entry.kind.as_str(),
            entry.note
        );
    }
    eprint!("{out}");
}

/// 取 `run_dir` 级租约：`Chain` / `Resume` 取，`CheckRunDir` 不取。
///
/// 实现口径：租约面复用 `app::roundlock` 的**既有租约机制**
/// （`rewrite/crates/app/src/roundlock.rs`（自 decon crate 迁入，decon 退役后本 crate 是唯一消费方）：`OpenOptions::new().create_new(true)` 独占
/// 建档、owner = pid + 随机 token、租约含 `expires_at_ms`、`Drop` 时只删「owner 仍是本
/// owner」的锁文件）⇒ 租约文件与内容格式**与 `world_asm` 装配期租约同源**，且本 crate 不另写
/// 第二份租约实现、不新增墙钟读点。
///
/// 失败面：锁被他人持有 ⇒ `app::roundlock::Error::Held`；锁文件不可写 ⇒
/// `Error::Unreadable`。两者都是**运行期**失败 ⇒ 调用点折 `Exit::Failure`（退出码 1）。
fn acquire_lease(cmd: &Command) -> Result<app::roundlock::Lock, app::roundlock::Error> {
    let run_dir = match cmd {
        Command::Chain { run_dir, .. } | Command::Resume { run_dir, .. } => run_dir,
        // 只读/离线子命令不取租约；调用点已早退，本臂只为穷尽 `match` 而在。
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

/// `CheckRunDir` 分支的占位租约（本文件只在早退后才走到该臂）。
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

/// 校验健康探针与租约状态；异常时打印诊断并中止当前运行。
fn ensure_runtime_healthy(ctx: &RunContext<'_>, cancel: &Cancel) -> Result<(), ExitCode> {
    if ctx.lease_lost.load(Ordering::SeqCst) {
        eprintln!("app: wiring: 运行目录租约已失守，中止后续回合");
        return Err(finish(Exit::Failure));
    }
    if cancel.is_cancelled() {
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

/// 轮询等待 `Cancel` 置位（供 `tokio::select!` 包裹异步等待阶段）。
async fn wait_cancelled(cancel: Cancel) {
    let mut ticker = tokio::time::interval(Duration::from_millis(100));
    loop {
        ticker.tick().await;
        if cancel.is_cancelled() {
            return;
        }
    }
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

/// 可选触发角色荣格人格演化闭环（仅在重大事件且冷却期满足时调用 LLM）。
async fn maybe_evolve_persona(
    world: &mut world::World,
    actor: &str,
    turn: i64,
    trigger: &str,
    asker: &Asker,
    ledger: &mut Ledger,
    last_evolved: &mut BTreeMap<String, i64>,
) {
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
    let shift = app::pipeline::evolve_persona_jung(asker, ledger, &persona, trigger).await;
    last_evolved.insert(actor.to_string(), turn);
    if !shift.changed.is_empty()
        && let Ok(updated) = serde_json::to_value(&shift.persona)
        && world.set_agent_persona(actor, &updated).is_err()
    {
        tracing::warn!(actor, turn, "failed to persist evolved persona");
    }
}

/// 提取并记录本回合 LLM `UsageEvent` 观测样本至 `RunMetrics` 与 `audit/llm_metrics.jsonl`。
fn flush_llm_usage(run_dir: &Path, turn: i64, asker: &Asker, metrics: &mut RunMetrics) {
    let obs = asker.take_usage_observations();
    if obs.is_empty() {
        return;
    }
    metrics.record_usage_events(&obs);
    if let Err(err) = RunMetrics::append_llm_metrics_jsonl(run_dir, turn, &obs) {
        tracing::warn!(turn, error = %err, "failed to append audit/llm_metrics.jsonl");
    }
}

/// `chain` 与 `resume` 共用的单回合闭环：
/// 健康/显存/租约检查 → 调度 → 感知与 `ActorBrief` → 自主规划（支持取消中断）→ 移动与耗时推进（含完整时钟回滚）→ 回合引擎 → 交易执行 → 可选人格演化 → 按节奏落断点档。
#[expect(
    clippy::too_many_arguments,
    reason = "单回合闭环统一接收名册、评估、指标、演化冷却与取消上下文"
)]
async fn step_turn(
    world: &mut world::World,
    run_dir: &Path,
    actor_names: &[String],
    turn_idx: usize,
    prior_evals: &[app::pipeline::AgentEval],
    model_name: &str,
    asker: &Asker,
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
    ensure_runtime_healthy(ctx, &cancel)?;
    observe_vram(ctx, metrics);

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
    let brief = world.actor_brief(&actor);
    // 经 `mind::sim::memory` 对私有记忆做相关性排序与溢出摘要压实。
    perception.memories =
        app::planner::rank_planner_memories(world, &actor, &brief, &goals, PLANNER_MEM_LIMIT);

    // 零 LLM 跨回合 BDI 状态机：加载既有快照（或按当前目标初始化）并透传活跃计划/停滞提示。
    let mut bdi = world
        .agent_bdi_json(&actor)
        .as_ref()
        .and_then(BdiSnapshot::from_json)
        .unwrap_or_else(|| BdiSnapshot::new(goals.first().map_or("", String::as_str)));
    let mut planner_goals = goals.clone();
    let bdi_plan_text = bdi.plan.text.trim();
    if !bdi_plan_text.is_empty() {
        let hint = if bdi.plan.stall {
            format!("[停滞-需调整] {bdi_plan_text}")
        } else {
            bdi_plan_text.to_string()
        };
        if planner_goals.first().map(String::as_str) != Some(hint.as_str()) {
            planner_goals.insert(0, hint);
        }
    }

    let propose_started = Instant::now();
    let (proposal, source) = tokio::select! {
        res = app::planner::propose_action_with_brief(&perception, &brief, &planner_goals, asker, model_name) => res,
        _ = wait_cancelled(cancel.clone()) => {
            eprintln!("app: wiring: 规划阶段收到取消信号，中止本回合");
            return Err(finish(Exit::Failure));
        }
    };
    let propose_ms = propose_started.elapsed().as_secs_f64() * 1000.0;
    let llm_ok = source == app::planner::ProposalSource::Llm;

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
                // 跨格移动按步数及当前天气强度推进权威逻辑钟（上限 TRAVEL_MAX_HOURS），避免零成本瞬移。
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
    let plan = app::planner::to_plan(&actor, &proposal, cause_eid);
    tracing::debug!(?source, actor, "planned turn");
    let round_started = Instant::now();
    match world::asm::engine::run_round(world, &plan, turn_class, asker).await {
        Ok(summary) => {
            let round_ms = round_started.elapsed().as_secs_f64() * 1000.0;
            let mut traded = false;
            if let Some(trade) = proposal.trade.as_ref()
                && summary.judge_state == world::mech::judge::Voted::Ok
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
            // 推进并持久化角色跨回合 BDI 状态机（零 LLM，默认开启）。
            let progressed = summary.judge_state == world::mech::judge::Voted::Ok
                && (moved || tm.moved || traded || tm.traded || tm.major_event);
            let blocked = summary.judge_state != world::mech::judge::Voted::Ok;
            let active_goal = goals
                .first()
                .map_or(proposal.action.as_str(), String::as_str);
            let transition = bdi.step(active_goal, progressed, blocked);
            if transition == BdiTransition::ReplanRequired {
                tracing::info!(actor, turn = summary.turn, "bdi requested replan");
            }
            if world.set_agent_bdi_json(&actor, &bdi.to_json()).is_err() {
                tracing::warn!(actor, turn = summary.turn, "failed to persist BdiSnapshot");
            }
            if evolve_persona && tm.major_event {
                maybe_evolve_persona(
                    world,
                    &actor,
                    summary.turn,
                    &proposal.action,
                    asker,
                    ledger,
                    last_evolved,
                )
                .await;
            }
            flush_llm_usage(run_dir, summary.turn, asker, metrics);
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
            // 回合失败时同时回滚位移与权威逻辑钟快照（day / hour / turn）。
            if let Some(prev) = moved_from.as_deref()
                && world.move_agent(&actor, prev).is_err()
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
            flush_llm_usage(run_dir, saved_clock.2, asker, metrics);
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
    reason = "薄壳子命令入口聚合配置、账本、指标与运行上下文"
)]
async fn chain(
    run_dir: &Path,
    seed: i64,
    opts: &RunOptions,
    cfg: &Config,
    asker: &Asker,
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
    let mut world = match app::wiring::build_world(&args, asker) {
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
    bind_cancel_slot(ctx.cancel_slot, world.cancel_handle());
    let _slot_guard = CancelSlotGuard(ctx.cancel_slot);
    if opts.bootstrap_baseline {
        let era = app::pipeline::read_world_era(run_dir);
        let baseline = app::wiring::derive_world_baseline(asker, &era, ledger).await;
        if let Err(err) = app::pipeline::save_world_baseline(run_dir, &baseline, ledger) {
            tracing::warn!(error = %err, "bootstrap baseline save failed (continuing)");
        } else {
            tracing::info!(era = %era, "bootstrapped world_baseline.json before turn 0");
        }
    }
    let stop = spawn_stop(world.cancel_handle());
    let mut last_evolved: BTreeMap<String, i64> = BTreeMap::new();
    let mut conservation_err = false;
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
            asker,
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
        // 多回合运行中按节奏刷新角色涌现目标（纯本地零 LLM）。
        if turn + 1 < opts.turns && should_run_cadence(turn, opts.turns, opts.eval_every) {
            let eval_started = Instant::now();
            match app::pipeline::refresh_agent_eval(run_dir, gate.strict(), ledger) {
                Ok((_, evals)) if !evals.is_empty() => prior_evals = evals,
                Ok(_) => {}
                Err(err) => {
                    tracing::warn!(turn = idx, error = %err, "failed to refresh agent_eval mid-chain");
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
    // 释放世界句柄后再打开流件导出素材包与评估快照，确保单写者边界清晰。
    let final_day = world.day();
    drop(world);
    match app::pipeline::finalize_worldsim_artifacts_with_day(
        run_dir,
        Some(final_day),
        asker,
        gate.strict(),
        ledger,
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
///
/// 无 checkpoint ⇒ `world::asm::engine::resume` 的 `Rewind::MissingCheckpoint`，退出码非 0，
/// **不静默新建世界**。
#[expect(
    clippy::too_many_arguments,
    reason = "薄壳子命令入口聚合配置、账本、指标与运行上下文"
)]
async fn resume(
    run_dir: &Path,
    opts: &RunOptions,
    model_name: &str,
    asker: &Asker,
    gate: &app::wiring::Gate,
    ledger: &mut Ledger,
    metrics: &mut RunMetrics,
    ctx: &RunContext<'_>,
) -> ExitCode {
    let mut world = match world::asm::engine::resume(run_dir, asker).await {
        Ok(world) => world,
        Err(err) => {
            eprintln!(
                "app: wiring: checkpoint 恢复失败（{}）：{err}",
                run_dir.display()
            );
            return finish(Exit::Failure);
        }
    };
    let actor_names = app::pipeline::load_actor_names(run_dir);
    let start_turn = usize::try_from(world.turn()).unwrap_or(0);
    let mut prior_evals = app::pipeline::load_agent_eval(run_dir);
    bind_cancel_slot(ctx.cancel_slot, world.cancel_handle());
    let _slot_guard = CancelSlotGuard(ctx.cancel_slot);
    let stop = spawn_stop(world.cancel_handle());
    let mut last_evolved: BTreeMap<String, i64> = BTreeMap::new();
    let mut conservation_err = false;
    for offset in 0..opts.turns {
        let turn_idx = start_turn.saturating_add(usize::try_from(offset).unwrap_or(0));
        let save_ckpt = should_run_cadence(offset, opts.turns, opts.checkpoint_every);
        let mut sample = match step_turn(
            &mut world,
            run_dir,
            &actor_names,
            turn_idx,
            &prior_evals,
            model_name,
            asker,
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
            match app::pipeline::refresh_agent_eval(run_dir, gate.strict(), ledger) {
                Ok((_, evals)) if !evals.is_empty() => prior_evals = evals,
                Ok(_) => {}
                Err(err) => {
                    tracing::warn!(turn = turn_idx, error = %err, "failed to refresh agent_eval mid-resume");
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
    if let Err(err) = app::pipeline::finalize_worldsim_artifacts_with_day(
        run_dir,
        Some(final_day),
        asker,
        gate.strict(),
        ledger,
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

/// 离线子命令 `inject` 专用零网络 `Ask` 占位。
struct OfflineAsk;

impl Ask for OfflineAsk {
    fn ask<'a>(&'a self, _req: &'a Request) -> Pending<'a> {
        Box::pin(async move {
            Ok(Reply {
                text: String::new(),
            })
        })
    }
}

/// 离线子命令 `inject`：持 `.world-lease` 互斥锁注入导演事件并落盘检查点（无需 LLM 服务）。
async fn run_inject(
    run_dir: &Path,
    config_dir: &Path,
    actor: &str,
    text: &str,
    others: &[String],
) -> ExitCode {
    if !run_dir.is_dir() {
        eprintln!("app: inject: run_dir 不存在（{}）", run_dir.display());
        return finish(Exit::Failure);
    }
    let lease = match app::roundlock::acquire_round_lock(&run_dir.join(LEASE_FILE)) {
        Ok(lease) => lease,
        Err(err) => {
            eprintln!("app: inject: 运行目录租约取得失败：{err}");
            return finish(Exit::Failure);
        }
    };
    let offline = OfflineAsk;
    let snap_meta = world::asm::world::snapshot_dir(run_dir).join("meta.json");
    let mut world = if snap_meta.is_file() {
        match world::asm::engine::resume(run_dir, &offline).await {
            Ok(w) => w,
            Err(err) => {
                eprintln!("app: inject: checkpoint 恢复失败：{err}");
                drop(lease);
                return finish(Exit::Failure);
            }
        }
    } else {
        let cfg = match app::config::load(config_dir) {
            Ok(c) => c,
            Err(err) => {
                eprintln!(
                    "app: inject: 配置装载失败（{}）：{err}",
                    config_dir.display()
                );
                drop(lease);
                return finish(Exit::Config);
            }
        };
        let args = app::wiring::Args {
            run_dir: run_dir.to_path_buf(),
            seed: 0,
            config: cfg.worldsim,
        };
        match app::wiring::build_world(&args, &offline) {
            Ok(w) => w,
            Err(err) => {
                eprintln!("app: inject: 世界装配失败：{err}");
                drop(lease);
                return finish(Exit::Failure);
            }
        }
    };
    let eid = match world.inject_director_event(actor, text, others) {
        Ok(eid) => eid,
        Err(err) => {
            eprintln!("app: inject: 注入导演事件失败：{err}");
            drop(world);
            drop(lease);
            return finish(Exit::Failure);
        }
    };
    let turn = world.clock_snapshot().2;
    if let Err(err) = world.save_checkpoint(turn) {
        eprintln!("app: inject: 保存检查点失败：{err}");
        drop(world);
        drop(lease);
        return finish(Exit::Failure);
    }
    println!("inject ok: eid={eid} turn={turn}");
    drop(world);
    drop(lease);
    finish(Exit::Ok)
}

/// 离线子命令 `rewind`：安全回滚活跃检查点至指定回合。
fn run_rewind(run_dir: &Path, to_turn: i64, force: bool) -> ExitCode {
    match app::rewind::rewind_to_turn(run_dir, to_turn, force) {
        Ok(rep) => {
            println!(
                "rewind ok: from_round={} to_round={} checkpoint={} backed_up={} backup_dir={}",
                rep.from_round,
                rep.to_round,
                rep.checkpoint_file,
                rep.backed_up_count,
                rep.backup_dir
                    .as_ref()
                    .map_or_else(|| "-".to_string(), |p| p.display().to_string())
            );
            finish(Exit::Ok)
        }
        Err(err) => {
            eprintln!("app: rewind: 回滚失败：{err}");
            finish(Exit::Failure)
        }
    }
}

/// 离线子命令 `init`：创建最小合法配置与初始运行目录。
fn run_init(run_dir: &Path, config_dir: &Path, partial: Option<&Path>, force: bool) -> ExitCode {
    let partial_yaml = match partial {
        Some(path) => match std::fs::read_to_string(path) {
            Ok(text) => Some(text),
            Err(err) => {
                eprintln!("app: init: 读取部分设定失败（{}）：{err}", path.display());
                return finish(Exit::Config);
            }
        },
        None => None,
    };
    match app::scaffold::init_project(run_dir, config_dir, partial_yaml.as_deref(), force) {
        Ok(rep) => {
            println!(
                "init ok: run_dir={} config_dir={} written={} skipped={}",
                rep.run_dir.display(),
                rep.config_dir.display(),
                rep.files_written,
                rep.files_skipped
            );
            finish(Exit::Ok)
        }
        Err(err) => {
            eprintln!("app: init: 初始化失败：{err}");
            finish(Exit::Config)
        }
    }
}

/// 离线子命令 `validate`：零 LLM、零进程一次性预检配置与装配件。
fn run_validate(run_dir: &Path, config_dir: &Path) -> ExitCode {
    match app::scaffold::validate_project(run_dir, config_dir) {
        Ok(rep) => {
            println!(
                "validate ok: model={} era={} places={} actors={} warnings={}",
                rep.model_name,
                if rep.era.is_empty() {
                    "-"
                } else {
                    rep.era.as_str()
                },
                rep.places,
                rep.actors,
                rep.warnings.len()
            );
            for w in &rep.warnings {
                eprintln!("app: validate: warning: {w}");
            }
            finish(Exit::Ok)
        }
        Err(err) => {
            eprintln!("app: validate: 预检失败：{err}");
            finish(Exit::Config)
        }
    }
}

/// 只读子命令 `inspect`：输出时间线、角色表与异常摘要。
fn run_inspect(
    run_dir: &Path,
    format: app::inspect::OutputFormat,
    from_turn: Option<i64>,
    actor: Option<&str>,
) -> ExitCode {
    let filter = app::inspect::InspectFilter {
        from_turn,
        actor: actor.map(str::to_string),
    };
    let report = match app::inspect::inspect_run_dir(run_dir, &filter) {
        Ok(report) => report,
        Err(err) => {
            eprintln!("app: inspect: 观测失败：{err}");
            return finish(Exit::Failure);
        }
    };
    match app::inspect::format_report(&report, format) {
        Ok(text) => {
            print!("{text}");
            finish(Exit::Ok)
        }
        Err(err) => {
            eprintln!("app: inspect: 格式化失败：{err}");
            finish(Exit::Failure)
        }
    }
}

/// 离线子命令 `export`：重导出或只读校验 `material_pack.json`。
fn run_export(run_dir: &Path, verify_only: bool) -> ExitCode {
    let pack_path = run_dir.join("material_pack.json");
    let mut ledger = app::wiring::decon_ledger();
    let target = if verify_only {
        if !pack_path.is_file() {
            eprintln!("app: export: 校验失败，缺少 {}", pack_path.display());
            return finish(Exit::Failure);
        }
        pack_path
    } else {
        match app::wiring::export_material_pack(run_dir, &mut ledger) {
            Ok(Some(path)) => path,
            Ok(None) => {
                println!("export skipped: no events in {}", run_dir.display());
                report_ledger(&ledger);
                return finish(Exit::Ok);
            }
            Err(err) => {
                eprintln!("app: export: 导出失败：{err}");
                report_ledger(&ledger);
                return finish(Exit::Failure);
            }
        }
    };
    match mind::adapter::adapter_worldsim::load_world(mind::adapter::adapter_worldsim::Input {
        pack: Some(target.as_path()),
        events_path: None,
        per_turn: None,
        strict: app::config::degrade_strict(),
    }) {
        Ok(view) => {
            println!(
                "export ok: pack={} agents={} verify_only={}",
                target.display(),
                view.agents().len(),
                verify_only
            );
            report_ledger(&ledger);
            finish(Exit::Ok)
        }
        Err(err) => {
            eprintln!("app: export: 契约校验失败：{err}");
            report_ledger(&ledger);
            finish(Exit::Failure)
        }
    }
}

/// ⑦ `check-run-dir`：输出各流件的 `Report` 与首个坏字节偏移（**只报告、不删除、不改写**）。
fn report(run_dir: &Path) -> ExitCode {
    let reports = match kernel::store::diagnostics::scan_run_dir(run_dir) {
        Ok(reports) => reports,
        Err(err) => {
            eprintln!("app: wiring: 诊断失败（{}）：{err}", run_dir.display());
            return finish(Exit::Failure);
        }
    };
    // 格式化进已有 String（不产生中间 String，`rewrite/RUST-FEATURES.md:68`-`:74` 的 `write!` 条）。
    let mut out = String::new();
    for (name, item) in &reports {
        let _ = writeln!(
            out,
            "{name}: scanned={} corrupt={} first_bad_byte_offset={:?}",
            item.scanned, item.corrupt, item.first_bad_byte_offset
        );
    }
    print!("{out}");
    finish(Exit::Ok)
}

/// ⑧ 优雅停机：`tokio::signal::ctrl_c().await` ⇒ `Cancel::cancel()`
/// （`refactor-spec-v2/10-能力-画面组合根与门禁.md:451`）。
///
/// 返回的任务句柄在回合结束后 `abort()`（回合已结束则不再需要监听）。
fn spawn_stop(cancel: kernel::schema::port::Cancel) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        if let Err(err) = tokio::signal::ctrl_c().await {
            eprintln!("app: wiring: ctrl_c 监听失败：{err}");
            return;
        }
        cancel.cancel();
    })
}

// plan_for 已收敛至 `app::pipeline::plan_for_turn`（支持多角色轮转与涌现目标消费）。

/// 配置目录：`chain` / `resume` 的 `--config-dir`；其余情形取缺省相对目录 `configs`。
fn config_dir(cmd: &Command) -> PathBuf {
    match cmd {
        Command::Chain {
            config_dir: Some(dir),
            ..
        }
        | Command::Resume {
            config_dir: Some(dir),
            ..
        }
        | Command::Init {
            config_dir: Some(dir),
            ..
        }
        | Command::Validate {
            config_dir: Some(dir),
            ..
        }
        | Command::Rewind {
            config_dir: Some(dir),
            ..
        }
        | Command::Inject {
            config_dir: Some(dir),
            ..
        } => dir.clone(),
        Command::Chain {
            config_dir: None, ..
        }
        | Command::Resume {
            config_dir: None, ..
        }
        | Command::Init {
            config_dir: None, ..
        }
        | Command::Validate {
            config_dir: None, ..
        }
        | Command::Rewind {
            config_dir: None, ..
        }
        | Command::Inject {
            config_dir: None, ..
        }
        | Command::Inspect { .. }
        | Command::Export { .. }
        | Command::CheckRunDir { .. } => PathBuf::from(DEFAULT_CONFIG_DIR),
    }
}

/// 解析命令行：clap 用法错误打印后以 [`USAGE_CODE`]（64）退出；`--help` / `--version` 以 0 退出。
fn parse() -> Cli {
    match Cli::try_parse() {
        Ok(cli) => cli,
        Err(err) => {
            let _ = err.print();
            if err.use_stderr() {
                std::process::exit(USAGE_CODE);
            }
            std::process::exit(0);
        }
    }
}

/// 退出码闭集 → 进程退出码（码值只从 [`Exit::code`] 取，**不用 `as` 转换**）。
fn finish(exit: Exit) -> ExitCode {
    ExitCode::from(exit.code())
}
