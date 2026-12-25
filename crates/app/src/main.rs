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

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use app::cli::{Cli, Command, Exit, exit_code};
use app::config::Config;
use app::wiring::Asker;
use clap::Parser as _;
// 退出码常量：定义点在 `kernel::schema::tuning`（`refactor-spec-v2/02-crate与目标文件.md:17`
// 「数值可调项单源」），本文件只 `use`。`USAGE_CODE`（64 / `EX_USAGE`）**不进** [`Exit`]
// 闭集：2 是配置错误的语义位，用法错误必须可与之判别
// （`refactor-spec-v2/02-crate与目标文件.md:421`）；配置错误的码值走 `Exit::Config` 的
// `code()`，别处不再取字面量。
use kernel::schema::port::Ledger;
use kernel::schema::tuning::{LLM_CLIENT_READY_BUDGET_S, USAGE_CODE};
use world::asm::engine::Refuse;

/// run_dir 级租约的文件名（与 `world_asm` 装配期租约同源：
/// `refactor-spec-v2/specs/world_asm.md:376` 的「守卫载体升级为**租约文件**
/// （`run_dir/.world-lease`）」）。
const LEASE_FILE: &str = ".world-lease";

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

    // 诊断子命令只读盘（模块文档第 4 条）：不看配置、不建客户端、不起生命周期序列。
    if let Command::CheckRunDir { run_dir } = &cli.cmd {
        return report(run_dir);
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

    // ④ 接线：判定端口（Client 的唯一构造点）→ 传输对象 → decon 侧账本 → 显存采样任务。
    let reasoning_effort = match app::config::model_reasoning_effort(&config_dir) {
        Ok(effort) => effort,
        Err(err) => {
            eprintln!("app: config: strata reasoning_effort 读取失败：{err}");
            return finish(Exit::Config);
        }
    };
    let mut asker = match app::wiring::llm_ask_port(&cfg.strata) {
        Ok(asker) => asker.with_model(cfg.model_name.clone()),
        Err(err) => {
            eprintln!("app: wiring: 判定端口构造失败：{err}");
            return finish(Exit::Failure);
        }
    };
    if let Some(effort) = reasoning_effort.clone() {
        asker = asker.with_reasoning_effort(Some(effort));
    }
    let transport = asker.client().transport().clone();
    let mut ledger = app::wiring::decon_ledger();
    // `DEGRADE_STRICT` 的唯一注入点（`refactor-spec-v2/specs/app.md:81`）：读数只在
    // `app::config`，注入在 `app::wiring::Gate`，本文件只把两者接起来。
    let gate = app::wiring::Gate::new(app::config::degrade_strict());
    let vram = app::wiring::spawn_vram_probe(transport.clone());

    // ⑤ 启动序（M9 三段，**序不可换**——`refactor-spec-v2/specs/app.md:87`-`:89`）：
    //    ① 拉起推理服务进程 → ② 等 `/health` 就绪 → ③ 起运行期健康探针。
    //    旧的 `startup_seq(&t, Some(&cfg.model_name))` 已退役
    //    （`refactor-spec-v2/specs/app.md:106`）：`loaded` 的新语义是「模型是否已驻留」，装入 /
    //    重配驻留归控制面，不是启动序的隐式步骤。
    let spec = match app::config::inference(&config_dir) {
        Ok(spec) => spec,
        Err(err) => {
            eprintln!("app: config: 推理服务拉起规格读定失败：{err}");
            vram.abort();
            return finish(Exit::Failure);
        }
    };
    let mut child = match app::wiring::spawn_inference(&spec) {
        Ok(child) => child,
        Err(err) => {
            eprintln!("app: wiring: 推理服务进程拉起失败：{err}");
            vram.abort();
            return finish(Exit::Failure);
        }
    };
    // ② 就绪等待：预算是**启动期就绪预算** `LLM_CLIENT_READY_BUDGET_S`（唯一定义点在
    // `kernel::schema::tuning`），与运行期单次探针预算 `LLM_CLIENT_PROBE_BUDGET_S`（同模块）
    // **是两个数**，不得互相顶替（`refactor-spec-v2/03-推理后端与客户端.md:189`-`:190`）。
    // 就绪预算**按本机三层装载口径重定**（GGUF 单文件 mmap + NVMe 冷页惰性分页 → RAM 专家
    // 全集 → VRAM 热集），**首 token 不等全量载入**——旧口径「整份权重一次性载入」不成立
    // （`specs/app.md` §1.1 就绪预算条、§3.3 的 T2 条；`arch-flint.md` **G3** / **D18** /
    // **M9** 锚点）。故本等待只要 `/health` 首次应答成功，不要求模型全量驻留。
    if let Err(err) =
        app::wiring::await_ready(&transport, Duration::from_secs(LLM_CLIENT_READY_BUDGET_S)).await
    {
        eprintln!("app: wiring: 推理服务就绪等待失败：{err}");
        if let Err(err) = app::wiring::stop_inference(&mut child) {
            eprintln!("app: wiring: 推理服务进程终止失败：{err}");
        }
        vram.abort();
        return finish(Exit::Failure);
    }
    // ③ 运行期健康探针：只采样与广播，记账在主线程消费 receiver 后完成
    // （`refactor-spec-v2/10-能力-画面组合根与门禁.md:336`）。
    let health_rx = app::wiring::spawn_health_probe(transport.clone());

    // ⑥ run_dir 级租约：`Chain` / `Resume` 取；`CheckRunDir` 已在上方早退（不取）。
    //    取锁失败 ⇒ 运行期失败（`Class::Runtime` ⇒ 退出码 1）。
    let lease = match acquire_lease(&cli.cmd) {
        Ok(lease) => lease,
        Err(err) => {
            eprintln!("app: wiring: 运行目录租约取得失败：{err}");
            if let Err(err) = app::wiring::stop_inference(&mut child) {
                eprintln!("app: wiring: 推理服务进程终止失败：{err}");
            }
            vram.abort();
            return finish(Exit::Failure);
        }
    };

    // ⑦ 子命令分派：三变体穷尽（§11.15.1 的「`--help` 恰列三个子命令」验收的编译期穷尽判据）。
    let outcome = match &cli.cmd {
        Command::Chain {
            run_dir,
            turns,
            seed,
            ..
        } => {
            if let Err(err) = asker.attach_judge_cache(&run_dir.join("judge_cache.jsonl")) {
                eprintln!("app: wiring: 判定缓存打开失败（继续无缓存）：{err}");
            }
            chain(run_dir, *turns, *seed, &cfg, &asker, &gate, &mut ledger).await
        }
        Command::Resume { run_dir } => {
            if let Err(err) = asker.attach_judge_cache(&run_dir.join("judge_cache.jsonl")) {
                eprintln!("app: wiring: 判定缓存打开失败（继续无缓存）：{err}");
            }
            resume(run_dir, &cfg.model_name, &asker, &gate, &mut ledger).await
        }
        // 上面已早退；保留本臂使 `Command` 新增变体时仍在编译期报错。
        Command::CheckRunDir { .. } => finish(Exit::Ok),
    };

    // ⑨ 关闭序（M9 三段，**序不可换**——`refactor-spec-v2/specs/app.md:90`-`:92`）：
    //    ① 控制面卸载 → ② drop 客户端 → ③ 终止进程。
    //    ① 卸载按**实例**卸：驻留实例即服务进程启动时那一实例，其 id 是服务端的 `--model`
    //    实参（`rewrite/flint_engine/src/server/mod.rs:786`），而配置面把 `--model` 与
    //    `strata.toml` 的 `[model].name` 钉成同一值（`rewrite/configs/inference.toml` 头注的
    //    「模型 id 两处同改」不变量）⇒ 传 `Config.model_name`。
    //    卸载失败**打印后继续**：后两段（drop 客户端、终止进程）必须执行，否则子进程泄漏。
    if let Err(err) = app::wiring::unload_models(&transport, &cfg.model_name).await {
        eprintln!("app: wiring: 推理服务控制面卸载失败：{err}");
    }
    // ② drop 客户端：连接池随最后一个句柄释放（`refactor-spec-v2/03-推理后端与客户端.md:211`）。
    //    探针与显存采样任务各持一份传输对象克隆，故一并停掉 / 丢弃，让句柄真正归零。
    vram.abort();
    drop(health_rx);
    drop(transport);
    drop(asker);
    // ③ 终止进程：kill + wait；已退出的子进程不再 kill，只回收状态。
    if let Err(err) = app::wiring::stop_inference(&mut child) {
        eprintln!("app: wiring: 推理服务进程终止失败：{err}");
    }
    // 租约随本作用域结束释放（`Lock` 的 `Drop` 只删「owner 仍是本 owner」的锁文件）。
    drop(lease);

    // ⑩ 退出码映射（分派处已按 Exit / exit_code 折好）。
    outcome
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
        Command::Chain { run_dir, .. } | Command::Resume { run_dir } => run_dir,
        // `CheckRunDir` 不取租约；调用点已早退，本臂只为穷尽 `match` 而在。
        Command::CheckRunDir { .. } => return Ok(unused_lease()),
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

/// `chain` 与 `resume` 共用的单回合闭环：
/// 调度（Reaction → Queue → 轮转）→ 感知快照 → 自主规划 → 移动与耗时推进 → 回合引擎 → 交易执行 → 断点落盘。
async fn step_turn(
    world: &mut world::World,
    run_dir: &Path,
    turn_idx: usize,
    prior_evals: &[app::pipeline::AgentEval],
    model_name: &str,
    asker: &Asker,
) -> Result<world::Summary, ExitCode> {
    let scheduled = world.next_scheduled_turn();
    let (actor, turn_class, cause_eid) = match scheduled {
        Some((actor, class, cause_eid)) => (actor, Some(class), cause_eid),
        None => {
            let Some(fallback_plan) = app::pipeline::plan_for_turn(run_dir, turn_idx, prior_evals)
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
    let perception = world.perceive_snapshot(&actor, 5);
    let (proposal, source) =
        app::planner::propose_action(&perception, &goals, asker, model_name).await;
    if let Some(dest) = proposal.target_location.as_deref() {
        match world.move_agent(&actor, dest) {
            Ok(steps) if steps > 0 => {
                // 跨格移动按步数及当前天气强度推进权威逻辑钟（上限 6h），避免零成本瞬移。
                let weather_mult = 1.0 + world.weather_level().clamp(0.0, 1.0) * 0.75;
                let travel_h = (f64::from(u32::try_from(steps).unwrap_or(u32::MAX))
                    * 0.25
                    * weather_mult)
                    .min(6.0);
                if world.advance(Some(travel_h)).is_err() {
                    world.record_degrade(
                        kernel::schema::port::Kind::StoreCorruptRow,
                        "planner: move clock advance failed",
                    );
                }
            }
            Ok(_) => {}
            Err(_) => {
                world.record_degrade(
                    kernel::schema::port::Kind::StoreCorruptRow,
                    &format!("planner: move rejected ({actor} -> {dest})"),
                );
            }
        }
    }
    let plan = app::planner::to_plan(&actor, &proposal, cause_eid);
    tracing::debug!(?source, actor, "planned turn");
    match world::asm::engine::run_round(world, &plan, turn_class, asker).await {
        Ok(summary) => {
            if let Some(trade) = proposal.trade.as_ref()
                && summary.judge_state == world::mech::judge::Voted::Ok
                && world
                    .apply_trade(&trade.mode, &actor, &trade.dst, &trade.good, trade.qty)
                    .is_err()
            {
                world.record_degrade(
                    kernel::schema::port::Kind::StoreCorruptRow,
                    &format!("planner: trade rejected ({actor} -> {})", trade.dst),
                );
            }
            if let Err(err) = world.save_checkpoint(summary.turn) {
                eprintln!("app: wiring: 第 {} 回合后写断点档失败（中止）：{err}", summary.turn);
                return Err(finish(Exit::Failure));
            }
            Ok(summary)
        }
        Err(Refuse::State(fault)) => {
            eprintln!("app: wiring: 第 {turn_idx} 回合被中止：{fault}");
            Err(finish(exit_code(&fault)))
        }
        Err(err) => {
            eprintln!("app: wiring: 第 {turn_idx} 回合失败：{err}");
            Err(finish(Exit::Failure))
        }
    }
}

/// ⑥ `chain`：装配世界 → 轮转推进 `turns` 回合并每回合落断点档 → 导出 `material_pack.json` / `world_baseline.json` / `agent_eval.json`。
///
/// 停机接线（第 ⑧ 步）是「`ctrl_c` ⇒ `Cancel::cancel()`」，这里把同一取消令牌交给监听任务。
async fn chain(
    run_dir: &Path,
    turns: u32,
    seed: i64,
    cfg: &Config,
    asker: &Asker,
    gate: &app::wiring::Gate,
    ledger: &mut Ledger,
) -> ExitCode {
    let args = app::wiring::Args {
        run_dir: run_dir.to_path_buf(),
        seed,
        config: cfg.worldsim.clone(),
    };
    let mut registry = kernel::engine::rng_book::Registry::default();
    let mut world = match app::wiring::build_world_with_registry(&args, asker, &mut registry) {
        Ok(world) => world,
        Err(err) => {
            eprintln!("app: wiring: 世界装配失败（{}）：{err}", run_dir.display());
            return finish(Exit::Failure);
        }
    };
    let prior_evals = app::pipeline::load_agent_eval(run_dir);
    if app::pipeline::plan_for_turn(run_dir, 0, &prior_evals).is_none() {
        eprintln!(
            "app: wiring: 运行目录缺回合计划输入（{}cards.yaml 的角色卡）",
            run_dir.display()
        );
        return finish(Exit::Failure);
    }
    let stop = spawn_stop(world.cancel_handle());
    for turn in 0..turns {
        let idx = usize::try_from(turn).unwrap_or(0);
        if let Err(code) =
            step_turn(&mut world, run_dir, idx, &prior_evals, &cfg.model_name, asker).await
        {
            stop.abort();
            return code;
        }
    }
    stop.abort();
    if world.check_conservation().is_err() {
        world.record_degrade(
            kernel::schema::port::Kind::StoreCorruptRow,
            "audit: conservation mismatch at chain end",
        );
    }
    // 释放世界句柄后再打开流件导出素材包与评估快照，确保单写者边界清晰。
    drop(world);
    match app::pipeline::finalize_worldsim_artifacts(run_dir, asker, gate.strict(), ledger) {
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
            return finish(Exit::Failure);
        }
    }
    finish(Exit::Ok)
}

/// ⑦ `resume`：从既有 `run_dir` 的 checkpoint 恢复出世界并走统一 `step_turn` 闭环推进一回合。
///
/// 无 checkpoint ⇒ `world::asm::engine::resume` 的 `Rewind::MissingCheckpoint`，退出码非 0，
/// **不静默新建世界**。
async fn resume(
    run_dir: &Path,
    model_name: &str,
    asker: &Asker,
    gate: &app::wiring::Gate,
    ledger: &mut Ledger,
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
    let turn_idx = usize::try_from(world.turn()).unwrap_or(0);
    let prior_evals = app::pipeline::load_agent_eval(run_dir);
    let stop = spawn_stop(world.cancel_handle());
    if let Err(code) =
        step_turn(&mut world, run_dir, turn_idx, &prior_evals, model_name, asker).await
    {
        stop.abort();
        return code;
    }
    stop.abort();
    if world.check_conservation().is_err() {
        world.record_degrade(
            kernel::schema::port::Kind::StoreCorruptRow,
            "audit: conservation mismatch at resume end",
        );
    }
    drop(world);
    if let Err(err) =
        app::pipeline::finalize_worldsim_artifacts(run_dir, asker, gate.strict(), ledger)
    {
        eprintln!("app: worldsim: 续跑后导出失败：{err}");
        return finish(Exit::Failure);
    }
    finish(Exit::Ok)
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

/// 配置目录：`chain` 的 `--config-dir`；其余情形取相对目录 `configs`（模块文档第 3 条）。
fn config_dir(cmd: &Command) -> PathBuf {
    match cmd {
        Command::Chain {
            config_dir: Some(dir),
            ..
        } => dir.clone(),
        Command::Chain {
            config_dir: None, ..
        }
        | Command::Resume { .. }
        | Command::CheckRunDir { .. } => PathBuf::from("configs"),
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
