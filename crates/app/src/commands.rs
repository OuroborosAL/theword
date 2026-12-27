//! 离线与运维子命令实现（`init` / `validate` / `inspect` / `export` / `rewind` / `inject` / `check-run-dir`）。

use std::fmt::Write as _;
use std::path::Path;
use std::process::ExitCode;

use app::cli::Exit;
use kernel::schema::port::{Ask, Ledger, Pending, Reply, Request};

/// `run_dir` 级租约的文件名（与 `world` 装配期租约同源：`run_dir/.world-lease`）。
pub(crate) const LEASE_FILE: &str = ".world-lease";

/// 未显式传入 `--config-dir` 时的缺省配置目录。
pub(crate) const DEFAULT_CONFIG_DIR: &str = "configs";

/// 离线子命令专用零网络 `Ask` 占位。
pub(crate) struct OfflineAsk;

impl Ask for OfflineAsk {
    fn ask<'a>(&'a self, _req: &'a Request) -> Pending<'a> {
        Box::pin(async move {
            Ok(Reply {
                text: String::new(),
            })
        })
    }
}

/// 退出码闭集 → 进程退出码（码值只从 [`Exit::code`] 取，不用 `as` 转换）。
pub(crate) fn finish(exit: Exit) -> ExitCode {
    ExitCode::from(exit.code())
}

/// 将进程级账本中记录的降级/丢弃计数与尾部明细输出到 stderr（避免静默丢弃）。
pub(crate) fn report_ledger(ledger: &Ledger) {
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

/// 离线子命令 `check-run-dir`：输出各流件的 `Report` 与首个坏字节偏移（只报告、不删除、不改写）。
pub(crate) fn run_check_run_dir(run_dir: &Path) -> ExitCode {
    let reports = match kernel::store::diagnostics::scan_run_dir(run_dir) {
        Ok(reports) => reports,
        Err(err) => {
            eprintln!("app: wiring: 诊断失败（{}）：{err}", run_dir.display());
            return finish(Exit::Failure);
        }
    };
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

/// 离线子命令 `init`：创建最小合法配置与初始运行目录。
pub(crate) fn run_init(
    run_dir: &Path,
    config_dir: &Path,
    partial: Option<&Path>,
    force: bool,
) -> ExitCode {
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
pub(crate) fn run_validate(run_dir: &Path, config_dir: &Path) -> ExitCode {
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
pub(crate) fn run_inspect(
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
pub(crate) fn run_export(run_dir: &Path, verify_only: bool) -> ExitCode {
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

/// 离线子命令 `rewind`：安全回滚活跃检查点至指定回合。
pub(crate) fn run_rewind(run_dir: &Path, to_turn: i64, force: bool) -> ExitCode {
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

/// 离线子命令 `inject`：持 `.world-lease` 互斥锁注入导演事件并落盘检查点（无需 LLM 服务）。
pub(crate) async fn run_inject(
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
