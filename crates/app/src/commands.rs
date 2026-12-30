//! 离线与运维子命令实现（`init` / `validate` / `inspect` / `export` / `rewind` / `inject` / `check-run-dir`）。

use std::fmt::Write as _;
use std::path::Path;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use app::cli::Exit;
use kernel::schema::port::{Ask, Ledger, Pending, Reply, Request};

/// `run_dir` 级租约的文件名（与 `world` 装配期租约同源：`run_dir/.world-lease`）。
pub(crate) const LEASE_FILE: &str = ".world-lease";

/// 未显式传入 `--config-dir` 时的缺省配置目录。
pub(crate) const DEFAULT_CONFIG_DIR: &str = "configs";

/// 规则局用的离线应答：规划走空回复以触发规则回退，裁决一律判成。
pub(crate) struct RuleAsk;

impl Ask for RuleAsk {
    fn ask<'a>(&'a self, req: &'a Request) -> Pending<'a> {
        Box::pin(async move {
            let text = match req.kind {
                kernel::schema::consts::Model::PlannerPropose => String::new(),
                kernel::schema::consts::Model::JudgeClassify => {
                    r#"{"result":"成","why":"","defense":"","drive_delta":{},"superego_violation":false,"confidence":1.0,"evidence":[]}"#.to_string()
                }
                kernel::schema::consts::Model::JudgeCause => r#"{"cause":"规则局"}"#.to_string(),
                kernel::schema::consts::Model::JudgeConsequences => {
                    r#"{"items":["事态照常","无人受伤","地点未改"]}"#.to_string()
                }
                kernel::schema::consts::Model::JudgeAgency => r#"{"answers":{}}"#.to_string(),
                _ => String::new(),
            };
            Ok(Reply { text })
        })
    }
}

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

/// 离线写路径持有的 `run_dir/.world-lease`：后台按 TTL/3 续租，Drop 时停续租并释放。
struct HeldLease {
    lock: Arc<Mutex<app::roundlock::Lock>>,
    stop: Arc<AtomicBool>,
    renew: Option<thread::JoinHandle<()>>,
}

impl HeldLease {
    /// 取得租约并启动续租线程。目录必须已存在。
    fn acquire(run_dir: &Path) -> Result<Self, app::roundlock::Error> {
        let lock = app::roundlock::acquire_round_lock(&run_dir.join(LEASE_FILE))?;
        let ttl_ms = lock.lease.ttl_ms;
        let lock = Arc::new(Mutex::new(lock));
        let stop = Arc::new(AtomicBool::new(false));
        let renew = {
            let lock = Arc::clone(&lock);
            let stop = Arc::clone(&stop);
            let period_ms = (ttl_ms / 3).max(1_000);
            thread::spawn(move || {
                let slice = Duration::from_millis(200);
                let period = Duration::from_millis(period_ms);
                let mut waited = Duration::ZERO;
                while !stop.load(Ordering::SeqCst) {
                    thread::sleep(slice);
                    if stop.load(Ordering::SeqCst) {
                        break;
                    }
                    waited = waited.saturating_add(slice);
                    if waited < period {
                        continue;
                    }
                    waited = Duration::ZERO;
                    let mut guard = match lock.lock() {
                        Ok(guard) => guard,
                        Err(poisoned) => poisoned.into_inner(),
                    };
                    if app::roundlock::renew_round_lock(&mut guard).is_err() {
                        break;
                    }
                }
            })
        };
        Ok(Self {
            lock,
            stop,
            renew: Some(renew),
        })
    }
}

impl Drop for HeldLease {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(handle) = self.renew.take() {
            let _ = handle.join();
        }
        if let Ok(mut guard) = self.lock.lock() {
            let _ = app::roundlock::release_round_lock(&mut guard);
        }
    }
}

/// 为写路径取租约；失败时打印并给出退出码。
fn hold_run_lease(run_dir: &Path, label: &str) -> Result<HeldLease, ExitCode> {
    HeldLease::acquire(run_dir).map_err(|err| {
        eprintln!("app: {label}: 运行目录租约取得失败：{err}");
        finish(Exit::Failure)
    })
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
///
/// `run_dir` 缺失或不是目录时 fail-closed（非零退出）。目录内缺个别流件仍按诊断契约报告。
pub(crate) fn run_check_run_dir(run_dir: &Path) -> ExitCode {
    if !run_dir.is_dir() {
        eprintln!(
            "app: check-run-dir: run_dir 不存在或不是目录（{}）",
            run_dir.display()
        );
        return finish(Exit::Failure);
    }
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
    if let Err(err) = std::fs::create_dir_all(run_dir) {
        eprintln!(
            "app: init: 无法创建运行目录（{}）：{err}",
            run_dir.display()
        );
        return finish(Exit::Failure);
    }
    let _lease = match hold_run_lease(run_dir, "init") {
        Ok(lease) => lease,
        Err(code) => return code,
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
///
/// `af_world` 世界观装载失败由 [`app::scaffold::validate_project`] fail-closed，
/// 本入口把该失败折成 [`Exit::Config`]。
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
    if !run_dir.is_dir() {
        eprintln!(
            "app: export: run_dir 不存在或不是目录（{}）",
            run_dir.display()
        );
        return finish(Exit::Failure);
    }
    let _lease = match hold_run_lease(run_dir, "export") {
        Ok(lease) => lease,
        Err(code) => return code,
    };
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
            // `load_world` 已对 pack.clock / 活钟条目 / 事件回合跨度 fail-closed；
            // 校验成功后仍复核事件不得超前于装配钟，避免只凭 Ok 与角色数报成功。
            if let Err(err) = refuse_inconsistent_clock_span(target.as_path(), view.turn()) {
                eprintln!("app: export: 契约校验失败：{err}");
                report_ledger(&ledger);
                return finish(Exit::Failure);
            }
            let day = view
                .clock()
                .day
                .map_or_else(|| "-".to_string(), |day| day.to_string());
            println!(
                "export ok: pack={} agents={} turn={} day={} verify_only={}",
                target.display(),
                view.agents().len(),
                view.turn(),
                day,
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

/// 事件回合不得超前于装配钟；读包失败同样 fail-closed。
fn refuse_inconsistent_clock_span(pack_path: &Path, clock_turn: u32) -> Result<(), String> {
    let pack = kernel::schema::material_pack::Pack::from_file(pack_path)
        .map_err(|err| format!("read pack for clock span: {err}"))?;
    if let Some(max_turn) = pack.events().iter().map(|event| event.when.turn).max()
        && max_turn > i64::from(clock_turn)
    {
        return Err(format!(
            "event turn {max_turn} exceeds clock turn {clock_turn}"
        ));
    }
    if pack.clock().turn != i64::from(clock_turn) {
        return Err(format!(
            "view turn {clock_turn} disagrees with pack clock turn {}",
            pack.clock().turn
        ));
    }
    Ok(())
}

/// 在已持有的运行目录租约下重导出素材包与画面只读件。失败时不得打印成功。
fn refresh_pack_under_lease(run_dir: &Path, label: &str) -> Result<(), ExitCode> {
    let mut ledger = app::wiring::decon_ledger();
    match app::wiring::export_material_pack(run_dir, &mut ledger) {
        Ok(Some(_)) => {
            report_ledger(&ledger);
            Ok(())
        }
        Ok(None) => {
            eprintln!(
                "app: {label}: 导出失败，运行目录没有事件（{}）",
                run_dir.display()
            );
            report_ledger(&ledger);
            Err(finish(Exit::Failure))
        }
        Err(err) => {
            eprintln!("app: {label}: 导出素材包失败：{err}");
            report_ledger(&ledger);
            Err(finish(Exit::Failure))
        }
    }
}

/// 离线子命令 `rewind`：安全回滚活跃检查点至指定回合。
pub(crate) fn run_rewind(run_dir: &Path, to_turn: i64, force: bool) -> ExitCode {
    if !run_dir.is_dir() {
        eprintln!(
            "app: rewind: run_dir 不存在或不是目录（{}）",
            run_dir.display()
        );
        return finish(Exit::Failure);
    }
    let _lease = match hold_run_lease(run_dir, "rewind") {
        Ok(lease) => lease,
        Err(code) => return code,
    };
    match app::rewind::rewind_to_turn(run_dir, to_turn, force) {
        Ok(rep) => {
            if let Err(code) = refresh_pack_under_lease(run_dir, "rewind") {
                return code;
            }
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
    at_hour: Option<f64>,
    at_day: Option<u32>,
) -> ExitCode {
    if !run_dir.is_dir() {
        eprintln!("app: inject: run_dir 不存在（{}）", run_dir.display());
        return finish(Exit::Failure);
    }
    let _lease = match hold_run_lease(run_dir, "inject") {
        Ok(lease) => lease,
        Err(code) => return code,
    };
    let offline = OfflineAsk;
    let cfg = match app::config::load(config_dir) {
        Ok(c) => c,
        Err(err) => {
            eprintln!(
                "app: inject: 配置装载失败（{}）：{err}",
                config_dir.display()
            );
            return finish(Exit::Config);
        }
    };
    let snap_meta = world::asm::world::snapshot_dir(run_dir).join("meta.json");
    let mut world = if snap_meta.is_file() {
        match world::asm::engine::resume(run_dir, &offline).await {
            Ok(mut w) => {
                if let Err(err) = w.adopt_worldsim(cfg.worldsim.clone()) {
                    eprintln!("app: inject: 采用 worldsim 失败：{err}");
                    drop(w);
                    return finish(Exit::Config);
                }
                w
            }
            Err(err) => {
                eprintln!("app: inject: checkpoint 恢复失败：{err}");
                return finish(Exit::Failure);
            }
        }
    } else {
        let args = app::wiring::Args {
            run_dir: run_dir.to_path_buf(),
            seed: 0,
            config: cfg.worldsim,
        };
        match app::wiring::build_world(&args, &offline) {
            Ok(w) => w,
            Err(err) => {
                eprintln!("app: inject: 世界装配失败：{err}");
                return finish(Exit::Failure);
            }
        }
    };
    let eid = match world.inject_director_event(actor, text, others) {
        Ok(eid) => eid,
        Err(err) => {
            eprintln!("app: inject: 注入导演事件失败：{err}");
            drop(world);
            return finish(Exit::Failure);
        }
    };
    if let Some(hour) = at_hour {
        let day = at_day.unwrap_or_else(|| world.clock_snapshot().0);
        if world.schedule_event_at(day, hour, eid).is_err() {
            eprintln!("app: inject: 定时调度失败（day={day} hour={hour}）");
            drop(world);
            return finish(Exit::Failure);
        }
    }
    let turn = world.clock_snapshot().2;
    if let Err(err) = world.save_checkpoint(turn) {
        eprintln!("app: inject: 保存检查点失败：{err}");
        drop(world);
        return finish(Exit::Failure);
    }
    drop(world);
    if let Err(code) = refresh_pack_under_lease(run_dir, "inject") {
        return code;
    }
    println!("inject ok: eid={eid} turn={turn}");
    finish(Exit::Ok)
}
