//! 世界域落盘薄壳：canonical 原子写的再导出面、四条路径闸、`now_iso8601` 墙钟读点。
//!
//! 失败面（分两条，不新增变体）：
//!
//! - **路径拒收面**：四闸的唯一实现在 L1 `kernel_schema::fsio`，拒收时返回的是
//!   `kernel_schema::error::Error`（契约校验面，newtype String），**不是** IO 失败面。
//!   本壳只调用不另立，出面走 crate 根 `Error::Schema(#[from] kernel_schema::error::Error)`。
//! - **原子写 IO 失败面**：L1 `kernel_schema::fsio::Error`（只含 `Io` 一个变体），
//!   出面走 crate 根 `Error::Fs(#[from] kernel_schema::fsio::Error)`。
//!
//! 禁把路径闸拒收塞进 `Error::Fs`，禁为闸失败另立变体或 `Other(String)`。
//!
//! 规格类型面写的是 `pub use kernel_schema::fsio::{atomic_write_text, Error};`；本件的
//! 再导出只取 `atomic_write_text`——第二项若逐字再导出，本模块内会与 crate 根 `Error`
//! 同名（同一模块文件内不得有两个同名 pub 类型），且与本补丁口径「失败面走 crate 根
//! `Error` 的两条承载」相抵。L1 的 IO 错误类型按全路径 `kernel_schema::fsio::Error` 引用。
//!
//! ## 再导出清单（逐字定版，只此一项）
//!
//! `fsio` 的公开再导出面只有 `atomic_write_text` 一个名字；`Error` 不在其中（理由如上）。
//! 本行即该清单的定版口径，规格 §3 `fsio.rs` 类型面须同步为只列 `atomic_write_text`。
//!
//! ## 路径闸失败面的承载（口径定版，规格侧待同步）
//!
//! 四闸拒收是**契约校验**失败（L1 返回 `kernel_schema::error::Error`），出面走 crate 根
//! `Error::Schema`；L1 的 `kernel_schema::fsio::Error` **只有 `Io` 一个变体**，装不进契约
//! 拒收，故走 `Error::Fs` 在类型上就做不到（除非跨 crate 给 L1 增承载变体，那要经总结员）。
//! 规格 §1.7 口径注 3、§3 `fsio.rs` 的「错误面」与四闸签名注释三处仍写作「经 `Error::Fs`
//! 出面」，与本实现口径冲突；**本实现按 `Error::Schema` 定版**（语义更正确：拒收不是 IO
//! 失败），三处规格文本待总结员同步为 `Error::Schema`。判据见 `tests/path_gates.rs`。

#![forbid(unsafe_code)]

use core::fmt::Write as _;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use kernel_schema::consts::{Domain, Model};
use kernel_schema::port::{Ctx, Kind, Loud, Sink};

use crate::Error;

/// 原子写原语的再导出面（唯一实现在 L1 `kernel_schema::fsio`）。
///
/// 单源判据（§12.4）：`fn atomic_write_` 的定义只许落在 `kernel_schema/src/fsio.rs`，
/// 本 crate 只持再导出面，不另写第二份原子写实现。
pub use kernel_schema::fsio::atomic_write_text;

/// 残 tmp 记账的 note 串（固定；规格 §3 `fsio.rs`）。
const TMP_CLEANUP_NOTE: &str = "fsio.tmp_cleanup";

/// 世界域薄壳：写盘一律经它；字节序只经 `kernel_schema::value::canonical_json`。
///
/// 落盘前扫同目录残 tmp（名形如 `^.+\.\d+\.\d+\.tmp$`），逐个记 `Kind::AtomicWriteTmpLeft`
/// （note 串固定 `fsio.tmp_cleanup`），主链仍 `Ok`；残 tmp 只记账、不删（它可能属于
/// 另一次并发写，删除是域内门面的清理职责）。
///
/// `text` 入参是**已定序**的字节序文本（由调用方经 `kernel_schema::value::canonical_json`
/// 产出）；本壳不自写第二份序列化器。
///
/// 失败面：原子写四步任一步的 IO 失败走 crate 根 `Error::Fs`（承载 L1 的
/// `kernel_schema::fsio::Error`）；残 tmp 记账不是失败面。
pub fn write_text(
    path: &Path,
    text: &str,
    durable: bool,
    sink: &mut dyn Sink,
) -> Result<(), Error> {
    let mut accounted: HashSet<String> = HashSet::new();
    if let Some(dir) = path.parent() {
        account_leftovers(dir, sink, &mut accounted);
    }
    // L1 的残 tmp 记账不透传（域内已按固定 note 逐个记过，避免重复记账与口径分裂）。
    let result = {
        let mut relay = Relay { inner: &mut *sink };
        atomic_write_text(path, text, durable, &mut relay)
    };
    // 写失败时自建 tmp 可能残留：补记一次（主链仍返 `Err`）。
    if let Some(dir) = path.parent() {
        account_leftovers(dir, sink, &mut accounted);
    }
    result.map_err(Error::Fs)
}

/// 四闸薄壳：唯一实现在 L1 `kernel_schema::fsio`，本处只调用不另立。
///
/// 失败面：路径拒收是契约校验失败（L1 返回 `kernel_schema::error::Error`），
/// 经 crate 根 `Error::Schema` 出面——**不走** `Error::Fs`（那是 IO 失败面）。
///
/// 闸的作用域是「当前工作目录下的相对片段」：绝对路径、带 `..` 段的路径、
/// realpath 越出当前工作目录的路径一律拒收。
pub fn safe_path(p: &Path) -> Result<PathBuf, Error> {
    Ok(kernel_schema::fsio::safe_path(p)?)
}

/// 四闸之一：档名闸（单一路径段的闭集形状）。
///
/// 失败面：crate 根 `Error::Schema`（路径拒收面）。
pub fn safe_name(name: &str) -> Result<&str, Error> {
    Ok(kernel_schema::fsio::safe_name(name)?)
}

/// 四闸之一：目录闸（相对、无 `..`、存在时必须是目录、目录内不得有指向目录外的符号链接）。
///
/// 失败面：crate 根 `Error::Schema`（路径拒收面）。
pub fn safe_dir(p: &Path) -> Result<PathBuf, Error> {
    Ok(kernel_schema::fsio::safe_dir(p)?)
}

/// 四闸之一：目录 + 档名的组合闸（档路径不得等于目录本体、realpath 不得越出目录）。
///
/// 失败面：crate 根 `Error::Schema`（路径拒收面）。
pub fn contained(dir: &Path, name: &str) -> Result<PathBuf, Error> {
    Ok(kernel_schema::fsio::contained(dir, name)?)
}

/// 世界侧（`kernel_store`）唯一的墙钟读点：合法 ISO-8601 秒级 UTC 串
/// （形如 `2026-10-25T09:12:33Z`，共 20 字符）。
///
/// 手写 UTC 历法换算（禁 `chrono` / `time` / `regex`：per-crate 第三方依赖只有
/// `serde` / `serde_json` / `thiserror`）。本函数是本 crate `src/` 下唯一的
/// `SystemTime::now` 调用点（§11.4.7 墙钟读点收敛）。
pub fn now_iso8601() -> String {
    let secs = unix_secs();
    let days = secs.div_euclid(86_400);
    let rest = secs.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let hour = rest / 3_600;
    let minute = (rest % 3_600) / 60;
    let second = rest % 60;
    let mut out = String::with_capacity(20);
    let _ = write!(
        out,
        "{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z"
    );
    out
}

/// 记账转接：把 L1 原语的记账转给注入的账本，但吞掉 L1 的残 tmp 记账。
///
/// 理由：残 tmp 的 note 串由本模块固定为 `fsio.tmp_cleanup`（规格 §3 `fsio.rs`），
/// 且由本模块自己逐个记账（[`account_leftovers`]）；L1 的同名记账若透传，
/// 同一个残 tmp 会被记两笔且 note 口径分裂。其余记账（降级 / 丢弃 / 计数 / 硬失败）
/// 原样透传。
struct Relay<'a> {
    inner: &'a mut dyn Sink,
}

impl Sink for Relay<'_> {
    fn degrade(&mut self, kind: Kind, ctx: Ctx<'_>, note: &str) {
        if kind == Kind::AtomicWriteTmpLeft {
            return;
        }
        self.inner.degrade(kind, ctx, note);
    }

    fn drop_item(&mut self, kind: Kind, ctx: Ctx<'_>, note: &str) {
        self.inner.drop_item(kind, ctx, note);
    }

    fn tick(&mut self, kind: Kind, n: u64) {
        self.inner.tick(kind, n);
    }

    fn fail(&mut self, kind: Kind, ctx: Ctx<'_>, note: &str) -> Loud {
        self.inner.fail(kind, ctx, note)
    }
}

/// 残 tmp 记账：目录里名形如 `^.+\.\d+\.\d+\.tmp$` 的残留 tmp 逐个记账（主链仍 `Ok`）。
///
/// `accounted` 是本轮已记过的名字（写前扫与写后补记共用，避免同一残 tmp 记两笔）。
fn account_leftovers(dir: &Path, sink: &mut dyn Sink, accounted: &mut HashSet<String>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if !is_tmp_name(name) {
            continue;
        }
        if !accounted.insert(name.to_string()) {
            continue;
        }
        sink.degrade(Kind::AtomicWriteTmpLeft, tmp_ctx(dir), TMP_CLEANUP_NOTE);
    }
}

/// 残 tmp 的名形状：`.+` + `.` + 数字 + `.` + 数字 + `.tmp`。
///
/// 与 L1 的扫描口径同形（`kernel_schema::fsio` 的残 tmp 判定），
/// 保证两处认的是同一批残 tmp。
fn is_tmp_name(name: &str) -> bool {
    let Some(rest) = name.strip_suffix(".tmp") else {
        return false;
    };
    let mut parts: Vec<&str> = rest.split('.').collect();
    if parts.len() < 3 {
        return false;
    }
    let Some(ns) = parts.pop() else {
        return false;
    };
    let Some(pid) = parts.pop() else {
        return false;
    };
    if ns.is_empty() || !ns.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    if pid.is_empty() || !pid.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    !parts.join(".").is_empty()
}

/// 残 tmp 记账用的 ctx。
///
/// 口径说明：`run_dir` 取残 tmp 所在目录（账本落盘时能看出是哪一次运行留下的）。
fn tmp_ctx<'a>(run_dir: &'a Path) -> Ctx<'a> {
    Ctx {
        kind: Model::JudgeClassify,
        domain: Domain::Storygen,
        run_dir: Some(run_dir),
    }
}

/// 墙钟读点：Unix 纪元以来的整秒（本模块唯一的 `SystemTime::now` 调用）。
fn unix_secs() -> i64 {
    let Ok(delta) = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) else {
        return 0;
    };
    // 饱和取值：纪元秒越出 `i64` 时取 `i64::MAX`（`unwrap_or` 不 panic，非 `.unwrap()`）。
    i64::try_from(delta.as_secs()).unwrap_or(i64::MAX)
}

/// Unix 日序 → 民用日历（Howard Hinnant 的 `civil_from_days` 口径）。
///
/// 全程 `i64` 运算，不做数值截断（禁 `as`）。
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m, d)
}
