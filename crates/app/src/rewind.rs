//! 安全检查点回滚（`rewind`）。
//!
//! 纪律：
//! - **严禁永久删除用户数据**：所有被回退的后续检查点（以及原 `meta.json` 与既有
//!   `audit/rollback.jsonl` 副本）一律**移动/备份**到 `<snapshot_dir>/rewound_backup_<ts>/`；
//! - **先留痕再切头**：在切换 `meta.json` 指针前先向 `audit/rollback.jsonl` 写入
//!   `ckpt_restore` 审计条目（记录 `from_round`、`to_round`、`checkpoint_file`、`timestamp`），
//!   并立刻用 `Audit::check_rollback` 核对同 `(round, kind, target)` 行；核对失败则
//!   fail-closed，不切换 `meta.json`。

use std::path::{Path, PathBuf};

use kernel::schema::consts::SCHEMA_VERSION;
use kernel::schema::model::Checkpoint;
use kernel::schema::port::Ledger;
use kernel::schema::value::canonical_json;
use kernel::store::checkpoint::Meta;

/// 检查点档名前缀（与 `kernel::store::checkpoint` 同源）。
const ARCHIVE_PREFIX: &str = "checkpoint-";

/// 检查点档名后缀。
const ARCHIVE_SUFFIX: &str = ".json";

/// 链头指针档名。
const META_NAME: &str = "meta.json";

/// 回滚审计记录类型（`world::mech::audit::Kind::CkptRestore`）。
const ROLLBACK_KIND_CKPT_RESTORE: &str = "ckpt_restore";

/// 单份检查点索引项。
#[derive(Clone, Debug, PartialEq, Eq)]
struct ArchiveEntry {
    generation: i64,
    round_no: i64,
    file_name: String,
    path: PathBuf,
}

/// 检查点回滚完成摘要。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RewindReport {
    /// 目标运行目录。
    pub run_dir: PathBuf,
    /// 快照目录（`world::asm::world::snapshot_dir`）。
    pub snapshot_dir: PathBuf,
    /// 回滚前的最新回合号。
    pub from_round: i64,
    /// 回滚后的活跃回合号。
    pub to_round: i64,
    /// 切换后的活跃检查点文件名（`checkpoint-<gen>-<round>.json`）。
    pub checkpoint_file: String,
    /// 被移动至备份目录的后续检查点数量。
    pub backed_up_count: usize,
    /// 可恢复备份目录路径（发生备份时为 `Some`）。
    pub backup_dir: Option<PathBuf>,
    /// 本次写入的 ISO-8601 时间戳。
    pub timestamp: String,
}

/// 将 `run_dir` 的活跃检查点安全回滚至 `round_no <= to_turn` 的最新有效快照。
///
/// # Errors
///
/// - 快照目录或有效目标检查点不存在时返回错误；
/// - 存在后续检查点且 `force == false` 时拒绝执行并提示传 `--force`；
/// - 目标快照校验失败、备份/移动失败或审计/原子写失败时返回错误。
pub fn rewind_to_turn(run_dir: &Path, to_turn: i64, force: bool) -> Result<RewindReport, String> {
    if !run_dir.is_dir() {
        return Err(format!("run_dir does not exist: {}", run_dir.display()));
    }
    let snapshot_dir = world::asm::world::snapshot_dir(run_dir);
    if !snapshot_dir.is_dir() {
        return Err(format!(
            "snapshot_dir does not exist: {}",
            snapshot_dir.display()
        ));
    }

    let archives = list_archives(&snapshot_dir)?;
    if archives.is_empty() {
        return Err(format!(
            "no checkpoint archives found in {}",
            snapshot_dir.display()
        ));
    }

    let from_round = archives.last().map_or(to_turn, |latest| latest.round_no);

    let target = archives
        .iter()
        .rev()
        .find(|entry| entry.round_no <= to_turn)
        .cloned()
        .ok_or_else(|| {
            format!(
                "no checkpoint with round <= {to_turn} found in {}",
                snapshot_dir.display()
            )
        })?;

    let later: Vec<ArchiveEntry> = archives
        .iter()
        .filter(|entry| {
            entry.generation > target.generation
                || (entry.generation == target.generation && entry.round_no > target.round_no)
        })
        .cloned()
        .collect();

    if !later.is_empty() && !force {
        return Err(format!(
            "refusing to rewind past {} later checkpoint(s) (latest round={from_round}, target round={}); re-run with --force to move them into a reversible backup directory",
            later.len(),
            target.round_no
        ));
    }

    let target_raw = std::fs::read_to_string(&target.path)
        .map_err(|err| format!("read target checkpoint ({}): {err}", target.path.display()))?;
    let checkpoint: Checkpoint = serde_json::from_str(&target_raw)
        .map_err(|err| format!("parse target checkpoint ({}): {err}", target.path.display()))?;
    checkpoint
        .validate()
        .map_err(|err| format!("target checkpoint failed validation: {err}"))?;
    if checkpoint.version != SCHEMA_VERSION {
        return Err(format!(
            "target checkpoint schema version mismatch: got {}, want {SCHEMA_VERSION}",
            checkpoint.version
        ));
    }

    let timestamp = kernel::store::fsio::now_iso8601();
    let backup_tag = sanitize_timestamp(&timestamp);
    let backup_dir = create_unique_backup_dir(&snapshot_dir, &backup_tag)?;

    // 1. 备份既有 meta.json（若存在）与既有 audit/rollback.jsonl（若存在）。
    let meta_path = snapshot_dir.join(META_NAME);
    if meta_path.is_file() {
        std::fs::copy(&meta_path, backup_dir.join(META_NAME))
            .map_err(|err| format!("backup meta.json: {err}"))?;
    }
    let rollback_log = run_dir.join("audit").join("rollback.jsonl");
    if rollback_log.is_file() {
        std::fs::copy(&rollback_log, backup_dir.join("rollback.jsonl"))
            .map_err(|err| format!("backup audit/rollback.jsonl: {err}"))?;
    }

    // 2. 先落回滚审计记录并核对留痕，再移动文件与切换 meta.json。
    let round_u64 = u64::try_from(target.round_no.max(0)).unwrap_or(0);
    let reason = format!(
        "from_round={from_round} to_round={} checkpoint_file={} timestamp={timestamp} backup_dir={}",
        target.round_no,
        target.file_name,
        backup_dir.display()
    );
    let mut audit = world::mech::audit::Audit::new(run_dir);
    audit
        .rollback_entry(
            round_u64,
            &target.file_name,
            ROLLBACK_KIND_CKPT_RESTORE,
            &reason,
        )
        .map_err(|err| format!("record rollback audit entry: {err}"))?;
    audit
        .check_rollback(
            round_u64,
            &[world::mech::audit::Action {
                kind: ROLLBACK_KIND_CKPT_RESTORE.to_string(),
                target: target.file_name.clone(),
            }],
        )
        .map_err(|err| format!("verify rollback audit entry: {err}"))?;

    // 3. 先恢复目标检查点状态并截断其后流件；失败则 fail-closed，检查点档仍留在原处。
    restore_checkpoint_cut(run_dir, &snapshot_dir, &target.file_name, &backup_dir)?;

    // 4. 将所有后续检查点及其旁路档移动至可恢复备份目录（严禁直接删除）。
    let mut backed_up_count = 0usize;
    for entry in &later {
        move_checkpoint_with_sidecars(&snapshot_dir, &backup_dir, &entry.file_name)?;
        backed_up_count += 1;
    }

    // 5. 原子更新 meta.json 指向目标检查点（五键与 kernel::store::checkpoint::Meta 严格同形）。
    let meta = Meta {
        version: SCHEMA_VERSION.to_string(),
        generation: checkpoint.generation,
        created_wall: checkpoint.created_wall,
        head_fingerprint: checkpoint.head_fingerprint,
        prev_fingerprint: checkpoint.prev_fingerprint,
    };
    let meta_val =
        serde_json::to_value(&meta).map_err(|err| format!("serialize rewound meta: {err}"))?;
    let meta_text =
        canonical_json(&meta_val).map_err(|err| format!("canonicalize rewound meta: {err}"))?;
    let mut ledger = Ledger::new();
    kernel::store::fsio::write_text(&meta_path, &meta_text, true, &mut ledger)
        .map_err(|err| format!("write rewound meta.json: {err}"))?;

    Ok(RewindReport {
        run_dir: run_dir.to_path_buf(),
        snapshot_dir,
        from_round,
        to_round: target.round_no,
        checkpoint_file: target.file_name,
        backed_up_count,
        backup_dir: Some(backup_dir),
        timestamp,
    })
}

/// 扫描并按 `(generation, round_no)` 升序排列所有检查点档。
fn list_archives(dir: &Path) -> Result<Vec<ArchiveEntry>, String> {
    let entries = std::fs::read_dir(dir)
        .map_err(|err| format!("read snapshot dir ({}): {err}", dir.display()))?;
    let mut out = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|err| format!("read snapshot dir entry: {err}"))?;
        if !entry.path().is_file() {
            continue;
        }
        let raw_name = entry.file_name();
        let Some(file_name) = raw_name.to_str() else {
            continue;
        };
        let Some(rest) = file_name
            .strip_prefix(ARCHIVE_PREFIX)
            .and_then(|s| s.strip_suffix(ARCHIVE_SUFFIX))
        else {
            continue;
        };
        let Some((gen_str, round_str)) = rest.split_once('-') else {
            continue;
        };
        let (Ok(generation), Ok(round_no)) = (gen_str.parse::<i64>(), round_str.parse::<i64>())
        else {
            continue;
        };
        out.push(ArchiveEntry {
            generation,
            round_no,
            file_name: file_name.to_string(),
            path: entry.path(),
        });
    }
    out.sort_by_key(|e| (e.generation, e.round_no));
    Ok(out)
}

/// 将 ISO-8601 时间戳转换为跨平台安全目录名片段。
fn sanitize_timestamp(ts: &str) -> String {
    ts.chars().filter(|c| c.is_ascii_alphanumeric()).collect()
}

/// 移动一份检查点及其状态 / 水位 / 审计旁路档。
fn move_checkpoint_with_sidecars(
    snapshot_dir: &Path,
    backup_dir: &Path,
    file_name: &str,
) -> Result<(), String> {
    let names = [
        file_name.to_string(),
        world::asm::world::checkpoint_state_sidecar(file_name),
        world::asm::world::checkpoint_cut_sidecar(file_name),
        world::asm::world::checkpoint_cost_sidecar(file_name),
        world::asm::world::checkpoint_degrade_sidecar(file_name),
    ];
    for name in names {
        let src = snapshot_dir.join(&name);
        if !src.exists() {
            continue;
        }
        let dest = backup_dir.join(&name);
        std::fs::rename(&src, &dest).map_err(|err| {
            format!(
                "move later checkpoint sidecar {} -> {}: {err}",
                src.display(),
                dest.display()
            )
        })?;
    }
    Ok(())
}

/// 按目标检查点旁路恢复 `state.json` 并截断 events / atoms / edges / cost / degrade。
///
/// 旁路缺失或截断失败即返回错误；截断前把现流件复制进备份目录，失败时尽量滚回备份副本。
fn restore_checkpoint_cut(
    run_dir: &Path,
    snapshot_dir: &Path,
    checkpoint_file: &str,
    backup_dir: &Path,
) -> Result<(), String> {
    let state_sidecar =
        snapshot_dir.join(world::asm::world::checkpoint_state_sidecar(checkpoint_file));
    let cut_sidecar = snapshot_dir.join(world::asm::world::checkpoint_cut_sidecar(checkpoint_file));
    if !state_sidecar.is_file() || !cut_sidecar.is_file() {
        return Err(format!(
            "checkpoint cut sidecar missing for {checkpoint_file}; rewind refuses to leave later stream rows in place"
        ));
    }
    let cut_text = std::fs::read_to_string(&cut_sidecar)
        .map_err(|err| format!("read cut sidecar ({}): {err}", cut_sidecar.display()))?;
    let cut: serde_json::Value = serde_json::from_str(&cut_text)
        .map_err(|err| format!("parse cut sidecar ({}): {err}", cut_sidecar.display()))?;
    let next_aid = cut
        .get("next_aid")
        .and_then(serde_json::Value::as_i64)
        .ok_or_else(|| format!("cut sidecar missing next_aid: {}", cut_sidecar.display()))?;
    let next_eid = cut
        .get("next_eid")
        .and_then(serde_json::Value::as_i64)
        .ok_or_else(|| format!("cut sidecar missing next_eid: {}", cut_sidecar.display()))?;

    backup_run_streams(run_dir, backup_dir)?;

    let keep_aid = next_aid.saturating_sub(1);
    let keep_eid = next_eid.saturating_sub(1);
    let cap = kernel::schema::port::LEDGER_TAIL_CAP;
    let truncate_result = (|| -> Result<(), String> {
        let mut events = kernel::store::eventlog::Log::open(run_dir)
            .map_err(|err| format!("open events for truncate: {err}"))?;
        events
            .truncate_through_eid(keep_eid)
            .map_err(|err| format!("truncate events.jsonl: {err}"))?;
        drop(events);
        let mut atoms = kernel::store::atomlog::Log::open(run_dir, cap)
            .map_err(|err| format!("open atoms for truncate: {err}"))?;
        atoms
            .truncate_through_aid(keep_aid)
            .map_err(|err| format!("truncate atoms.jsonl: {err}"))?;
        drop(atoms);
        std::fs::copy(&state_sidecar, run_dir.join("state.json"))
            .map_err(|err| format!("restore state.json from checkpoint sidecar: {err}"))?;
        restore_audit_sidecar(snapshot_dir, backup_dir, run_dir, checkpoint_file, true)?;
        restore_audit_sidecar(snapshot_dir, backup_dir, run_dir, checkpoint_file, false)?;
        Ok(())
    })();
    if let Err(err) = truncate_result {
        let _ = restore_run_streams_from_backup(run_dir, backup_dir);
        return Err(err);
    }
    Ok(())
}

fn backup_run_streams(run_dir: &Path, backup_dir: &Path) -> Result<(), String> {
    for name in [
        "events.jsonl",
        "atoms.jsonl",
        "edges.jsonl",
        "state.json",
        "atoms.txn",
    ] {
        let src = run_dir.join(name);
        if src.is_file() {
            std::fs::copy(&src, backup_dir.join(name))
                .map_err(|err| format!("backup {name}: {err}"))?;
        }
    }
    let audit = run_dir.join("audit");
    for name in ["cost.jsonl", "degrade.jsonl"] {
        let src = audit.join(name);
        if src.is_file() {
            std::fs::copy(&src, backup_dir.join(name))
                .map_err(|err| format!("backup audit/{name}: {err}"))?;
        }
    }
    Ok(())
}

fn restore_run_streams_from_backup(run_dir: &Path, backup_dir: &Path) -> Result<(), String> {
    for name in [
        "events.jsonl",
        "atoms.jsonl",
        "edges.jsonl",
        "state.json",
        "atoms.txn",
    ] {
        let src = backup_dir.join(name);
        if src.is_file() {
            std::fs::copy(&src, run_dir.join(name))
                .map_err(|err| format!("rollback restore {name}: {err}"))?;
        }
    }
    let audit = run_dir.join("audit");
    for name in ["cost.jsonl", "degrade.jsonl"] {
        let src = backup_dir.join(name);
        if src.is_file() {
            std::fs::create_dir_all(&audit).map_err(|err| format!("rollback audit dir: {err}"))?;
            std::fs::copy(&src, audit.join(name))
                .map_err(|err| format!("rollback restore audit/{name}: {err}"))?;
        }
    }
    Ok(())
}

fn restore_audit_sidecar(
    snapshot_dir: &Path,
    _backup_dir: &Path,
    run_dir: &Path,
    checkpoint_file: &str,
    cost: bool,
) -> Result<(), String> {
    let sidecar_name = if cost {
        world::asm::world::checkpoint_cost_sidecar(checkpoint_file)
    } else {
        world::asm::world::checkpoint_degrade_sidecar(checkpoint_file)
    };
    let sidecar = snapshot_dir.join(&sidecar_name);
    let dest = if cost {
        world::mech::audit::cost_file_path(run_dir)
    } else {
        world::mech::audit::degrade_file_path(run_dir)
    };
    if sidecar.is_file() {
        if let Some(dir) = dest.parent() {
            std::fs::create_dir_all(dir).map_err(|err| format!("create audit dir: {err}"))?;
        }
        std::fs::copy(&sidecar, &dest)
            .map_err(|err| format!("restore {} from sidecar: {err}", dest.display()))?;
        Ok(())
    } else if dest.exists() {
        std::fs::remove_file(&dest)
            .map_err(|err| format!("remove later {}: {err}", dest.display()))?;
        Ok(())
    } else {
        Ok(())
    }
}

/// 在 `snapshot_dir` 下创建唯一的 `rewound_backup_<ts>` 子目录。
fn create_unique_backup_dir(snapshot_dir: &Path, tag: &str) -> Result<PathBuf, String> {
    let base = snapshot_dir.join(format!("rewound_backup_{tag}"));
    if !base.exists() {
        std::fs::create_dir_all(&base)
            .map_err(|err| format!("create backup dir ({}): {err}", base.display()))?;
        return Ok(base);
    }
    for seq in 1..=1000u32 {
        let candidate = snapshot_dir.join(format!("rewound_backup_{tag}_{seq}"));
        if !candidate.exists() {
            std::fs::create_dir_all(&candidate)
                .map_err(|err| format!("create backup dir ({}): {err}", candidate.display()))?;
            return Ok(candidate);
        }
    }
    Err(format!(
        "could not allocate unique backup dir under {}",
        snapshot_dir.display()
    ))
}
