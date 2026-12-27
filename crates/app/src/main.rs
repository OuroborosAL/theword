//! 唯一可执行入口（薄壳）：参数解析、tracing 初始化、子命令分派、M9 启动/关闭序与退出码映射。

#![forbid(unsafe_code)]
#![warn(unreachable_pub)]
#![warn(missing_debug_implementations)]
#![warn(missing_docs)]

mod commands;
mod runner;

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use app::cli::{Cli, Command, Exit};
use clap::Parser as _;
use kernel::schema::port::Cancel;
use kernel::schema::tuning::{LLM_CLIENT_READY_BUDGET_S, USAGE_CODE};

use crate::commands::{
    DEFAULT_CONFIG_DIR, finish, report_ledger, run_check_run_dir, run_export, run_init, run_inject,
    run_inspect, run_rewind, run_validate,
};
use crate::runner::{
    RunContext, RunOptions, acquire_lease, run_live_command, run_replay_command,
    spawn_lease_renewer, spawn_stop, wait_cancelled,
};

/// tracing 初始化；级别来源是 `Config.log_level`（本函数不读 env）。
fn init_tracing(
    level: tracing::Level,
) -> Result<(), Box<dyn std::error::Error + Send + Sync + 'static>> {
    tracing_subscriber::fmt().with_max_level(level).try_init()
}

/// 唯一可执行入口。
#[tokio::main]
async fn main() -> ExitCode {
    let cli = parse();

    // ① 离线/运维子命令早退：不看推理配置、不建客户端、不起推理子进程。
    match &cli.cmd {
        Command::CheckRunDir { run_dir } => return run_check_run_dir(run_dir),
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
        } => return run_inspect(run_dir, *format, *from_turn, actor.as_deref()),
        Command::Export {
            run_dir,
            verify_only,
        } => return run_export(run_dir, *verify_only),
        Command::Rewind {
            run_dir,
            to_turn,
            force,
            ..
        } => return run_rewind(run_dir, *to_turn, *force),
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
    let cfg_dir = config_dir(&cli.cmd);
    let cfg = match app::config::load(&cfg_dir) {
        Ok(cfg) => cfg,
        Err(err) => {
            eprintln!("app: config: 配置装载失败（{}）：{err}", cfg_dir.display());
            std::process::exit(i32::from(Exit::Config.code()));
        }
    };
    if let Err(err) = init_tracing(cfg.log_level) {
        eprintln!("app: wiring: tracing 初始化失败：{err}");
        return finish(Exit::Failure);
    }

    let Some((run_dir, seed, opts)) = RunOptions::from_command(&cli.cmd) else {
        return finish(Exit::Ok);
    };
    if opts.cassette_record.is_some() && opts.cassette_replay.is_some() {
        eprintln!("app: cli: --cassette-record 与 --cassette-replay 互斥");
        return finish(Exit::Config);
    }
    // 离线回放模式：零网络、零拉起推理服务。
    if opts.cassette_replay.is_some() {
        return run_replay_command(&cli.cmd, &run_dir, seed, &opts, &cfg).await;
    }

    // ③ 在线接线：判定端口 → 传输对象 → 账本 → 显存探针 → 提前挂 Ctrl-C。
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
    let gate = app::wiring::Gate::new(app::config::degrade_strict());
    let (vram, vram_rx) = app::wiring::spawn_vram_probe_watch(transport.clone());
    let shutdown_cancel = Cancel::new();
    let global_stop = spawn_stop(shutdown_cancel.clone());

    // ④ 启动序（M9 三段）：拉起推理服务 → 等 `/health` 就绪 → 健康探针。
    let spec = match app::config::inference(&cfg_dir) {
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
    let ready_res = tokio::select! {
        res = app::wiring::await_ready(&transport, Duration::from_secs(LLM_CLIENT_READY_BUDGET_S)) => res,
        _ = wait_cancelled(shutdown_cancel.clone()) => {
            eprintln!("app: wiring: 收到取消信号，终止推理服务就绪等待");
            global_stop.abort();
            let _ = app::wiring::stop_inference(&mut child);
            vram.abort();
            return finish(Exit::Failure);
        }
    };
    if let Err(err) = ready_res {
        eprintln!("app: wiring: 推理服务就绪等待失败：{err}");
        global_stop.abort();
        let _ = app::wiring::stop_inference(&mut child);
        vram.abort();
        return finish(Exit::Failure);
    }
    let health_rx = app::wiring::spawn_health_probe(transport.clone());

    // ⑤ 租约与周期续租。
    let lease = match acquire_lease(&cli.cmd) {
        Ok(lease) => lease,
        Err(err) => {
            eprintln!("app: wiring: 运行目录租约取得失败：{err}");
            global_stop.abort();
            let _ = app::wiring::stop_inference(&mut child);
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

    // ⑥ 分派在线运行（支持可选 `--cassette-record`）。
    let outcome = run_live_command(
        &run_dir,
        seed,
        &opts,
        &cfg,
        &mut asker,
        &gate,
        &mut ledger,
        &run_ctx,
    )
    .await;

    global_stop.abort();
    renew_task.abort();
    let _ = renew_task.await;
    report_ledger(&ledger);

    // ⑦ 关闭序（M9 三段，序不可换）：卸载模型 → drop 客户端 → 终止子进程。
    if let Err(err) = app::wiring::unload_models(&transport, &cfg.model_name).await {
        eprintln!("app: wiring: 推理服务控制面卸载失败：{err}");
    }
    vram.abort();
    drop(vram_rx);
    drop(health_rx);
    drop(transport);
    drop(asker);
    if let Err(err) = app::wiring::stop_inference(&mut child) {
        eprintln!("app: wiring: 推理服务进程终止失败：{err}");
    }
    if let Ok(mut guard) = lease_arc.lock()
        && let Err(err) = app::roundlock::release_round_lock(&mut guard)
    {
        eprintln!("app: wiring: 运行目录租约释放失败：{err}");
    }
    drop(lease_arc);
    outcome
}

/// 配置目录解析：优先 `--config-dir`，否则取缺省 `configs`。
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
        _ => PathBuf::from(DEFAULT_CONFIG_DIR),
    }
}

/// 解析命令行：clap 用法错误以 [`USAGE_CODE`]（64）退出；`--help` / `--version` 以 0 退出。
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
