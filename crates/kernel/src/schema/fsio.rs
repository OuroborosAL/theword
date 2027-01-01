//! 落盘原语与路径闸原语（全仓唯一一份）。
//!
//! 说明：落盘字节的 canonical 序由 `crate::schema::value::canonical_json` 产出（字节序单源在
//! `value.rs`），本模块只管「把一段已定序的字节原子地落盘」与「路径穿越闸」。
//!
//! 本件两块内容：
//!
//! 1. **原子写原语**：写序固定 `create_new` → `write_all` → `sync_all` → `rename`；
//!    tmp 名 `{suffix}.{pid}.{ns}.tmp`；写失败删自建 tmp 并返 `Err(Error::Io)`；
//!    崩溃残留 tmp 走 `sink.degrade(Kind::AtomicWriteTmpLeft, ..)` 记账，主链仍 `Ok`。
//! 2. **路径闸四原语**（路径穿越闸的唯一实现）：`safe_path` / `safe_name` / `safe_dir` /
//!    `contained`；拒收面走 `crate::schema::error::Error`（契约校验面），不是 IO 失败面。
//!
//! 错误面分工：本模块的 [`Error`] 只含 `Io` 一个变体（契约表 `01-契约与错误面.md:168` 定死）；
//! 路径闸的拒收面是契约校验面，归 `crate::schema::error::Error`（newtype，诊断文本即载荷）——
//! 路径拒收不是 IO 失败，因此不塞进本模块的 [`Error`]。
//!
//! 命名纪律：本模块只有一个公开类型 [`Error`]（单英文词）；`crate::schema::error::Error` 一律走全路径。

use core::fmt::Write as _;
use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::Write as IoWrite;
use std::path::{Component, Path, PathBuf};

use crate::schema::consts::{Domain, Model};
use crate::schema::port::{Ctx, Kind, Sink};

// tmp 名撞车时的重试上限（`create_new` 撞到既有 tmp 就换 ns 重来）。
use crate::schema::tuning::TMP_RETRY;

/// fsio 的 IO 失败面：原子写四步任一步的 IO 失败。
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// 原子写四步中某一步的 IO 失败。
    #[error("io error at {path}: {source}")]
    Io {
        /// 失败点对应的路径（`create_new` / `write_all` / `sync_all` 三步是 tmp 路径，
        /// `rename` 步是目标档路径）。
        path: PathBuf,
        /// 底层 IO 错误。
        source: std::io::Error,
    },
}

/// 原子写原语：写序固定 `create_new` → `write_all` → `sync_all` → `rename`。
///
/// tmp 名 `{suffix}.{pid}.{ns}.tmp`（`suffix` 取目标档的档名）；写失败删自建 tmp 并返
/// `Err(Error::Io)`；崩溃残留 tmp 走 `sink.degrade(Kind::AtomicWriteTmpLeft, ..)` 记账，
/// 主链仍 `Ok`。
///
/// `durable` 为假时**不**触发 `sync_all`（中间暂存件用假，流件与快照用真）。
pub fn atomic_write_text(
    path: &Path,
    text: &str,
    durable: bool,
    sink: &mut dyn Sink,
) -> Result<(), Error> {
    let mut flush = Durable;
    atomic_write_flushed(path, text, durable, true, sink, &mut flush)
}

/// 原子写原语（跳过写前残 tmp 扫描）：供已自行扫过目录并记账的域内薄壳（`store::fsio`）复用，
/// 避免同一次写入对同一目录重复 `read_dir`。
pub fn atomic_write_text_no_scan(
    path: &Path,
    text: &str,
    durable: bool,
    sink: &mut dyn Sink,
) -> Result<(), Error> {
    let mut flush = Durable;
    atomic_write_flushed(path, text, durable, false, sink, &mut flush)
}

/// 内部写序实现：`create_new` → `write_all` → `sync_all` → `rename`。
///
/// sync 动作经私有 seam [`Flush`] 注入（公开签名不变；`#[cfg(test)]` 单元测试据此计数与观测顺序）。
fn atomic_write_flushed<F: Flush + ?Sized>(
    path: &Path,
    text: &str,
    durable: bool,
    scan_leftovers: bool,
    sink: &mut dyn Sink,
    flush: &mut F,
) -> Result<(), Error> {
    // 父目录：相对目标（`pack.json`）的父目录是空串，归一为 `.`——
    // 否则残 tmp 扫描（`read_dir("")`）会扫不到，落盘目录里的残 tmp 就静默了。
    let dir: &Path = match path.parent() {
        Some(parent) if parent.as_os_str().is_empty() => Path::new("."),
        Some(parent) => parent,
        None => {
            return Err(Error::Io {
                path: path.to_path_buf(),
                source: std::io::Error::new(std::io::ErrorKind::InvalidInput, "目标路径没有父目录"),
            });
        }
    };
    // 残 tmp 记账：崩溃留下的残 tmp 不是失败面，主链仍 Ok。
    if scan_leftovers {
        account_leftovers(dir, sink);
    }
    let (tmp, mut file) = create_tmp(path, dir, std::process::id(), now_ns())?;
    // 写序第二步（write_all）与第三步（sync_all）串接：`durable` 为假时**不**触发 sync。
    //
    // 口径：sync 只在「durable 为真」且「写成功」时发生；写失败时不进 sync 步。
    let written = file.write_all(text.as_bytes());
    let step = match (durable, written) {
        (true, Ok(())) => flush.flush(&tmp, &file),
        (_, other) => other,
    };
    if let Err(source) = step {
        return Err(failed(&tmp, &tmp, source, sink));
    }
    // rename 之前必须关掉句柄（Windows 上开着句柄改名会撞 ERROR_SHARING_VIOLATION）。
    drop(file);
    if let Err(source) = rename_with_sharing_retry(&tmp, path) {
        return Err(failed(&tmp, path, source, sink));
    }
    Ok(())
}

/// 原子改名：在 Windows 上对瞬态共享冲突（`ERROR_SHARING_VIOLATION`=32 /
/// `ERROR_ACCESS_DENIED`=5 / `PermissionDenied`）做有界重试（无墙钟超时）。
fn rename_with_sharing_retry(tmp: &Path, path: &Path) -> std::io::Result<()> {
    let mut last_err = None;
    for attempt in 0..TMP_RETRY {
        match fs::rename(tmp, path) {
            Ok(()) => return Ok(()),
            Err(err) if is_transient_sharing_error(&err) && attempt + 1 < TMP_RETRY => {
                last_err = Some(err);
                std::thread::yield_now();
            }
            Err(err) => return Err(err),
        }
    }
    Err(last_err.unwrap_or_else(|| std::io::Error::other("rename retry exhausted")))
}

/// 判别是否为 Windows 常见瞬态文件锁/共享冲突。
fn is_transient_sharing_error(err: &std::io::Error) -> bool {
    if !cfg!(windows) {
        return false;
    }
    err.kind() == std::io::ErrorKind::PermissionDenied
        || matches!(err.raw_os_error(), Some(5) | Some(32))
}

/// 私有 seam：sync 动作的注入点（公开签名不变）。
trait Flush {
    /// 对已写完的 tmp 档做一次 sync（只在 `durable` 为真时被调用）。
    fn flush(&mut self, tmp: &Path, file: &File) -> std::io::Result<()>;
}

/// 默认 sync 动作：`File::sync_all`。
struct Durable;

impl Flush for Durable {
    fn flush(&mut self, _tmp: &Path, file: &File) -> std::io::Result<()> {
        file.sync_all()
    }
}

/// 建 tmp 档：`create_new`（绝不覆盖既有 tmp）；名字撞车时换 ns 重试。
fn create_tmp(path: &Path, dir: &Path, pid: u32, ns: u128) -> Result<(PathBuf, File), Error> {
    for attempt in 0..TMP_RETRY {
        let tmp = dir.join(tmp_name(path, pid, ns + u128::from(attempt)));
        match OpenOptions::new().write(true).create_new(true).open(&tmp) {
            Ok(file) => return Ok((tmp, file)),
            Err(source) if source.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(source) => return Err(Error::Io { path: tmp, source }),
        }
    }
    Err(Error::Io {
        path: path.to_path_buf(),
        source: std::io::Error::other("tmp 名连续撞车"),
    })
}

/// tmp 名：`{suffix}.{pid}.{ns}.tmp`。
fn tmp_name(path: &Path, pid: u32, ns: u128) -> String {
    let suffix = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "out".to_string());
    let mut name = String::with_capacity(suffix.len() + 24);
    let _ = write!(name, "{suffix}.{pid}.{ns}.tmp");
    name
}

/// 墙钟读点：tmp 名里的 ns 段（本模块只有这一处 `SystemTime::now`）。
fn now_ns() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

/// 残 tmp 记账：目录里形如 `{suffix}.{pid}.{ns}.tmp` 的残留 tmp 逐个记账（主链仍 `Ok`）。
///
/// 只记账、不删——残 tmp 可能属于另一次并发写，删它是域内门面的清理职责。
fn account_leftovers(dir: &Path, sink: &mut dyn Sink) {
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
        sink.degrade(
            Kind::AtomicWriteTmpLeft,
            tmp_left_ctx(Some(dir)),
            &tmp_note(name),
        );
    }
}

/// 残 tmp 的名形状：`.+` + `.` + 数字 + `.` + 数字 + `.tmp`。
///
/// 与域内门面的扫描口径同形（`^.+\.\d+\.\d+\.tmp$`），保证两处认的是同一批残 tmp。
pub fn is_tmp_name(name: &str) -> bool {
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

/// 残 tmp 的记账载荷（诊断文本）。
fn tmp_note(name: &str) -> String {
    let mut note = String::with_capacity(name.len() + 16);
    let _ = write!(note, "fsio.tmp_left:{name}");
    note
}

/// 写失败：删自建 tmp；删不掉 ⇒ 残 tmp 记账（残 tmp 不静默吞），主链仍返 `Err`。
fn failed(tmp: &Path, report_path: &Path, source: std::io::Error, sink: &mut dyn Sink) -> Error {
    let err = Error::Io {
        path: report_path.to_path_buf(),
        source,
    };
    match fs::remove_file(tmp) {
        Ok(()) => err,
        Err(rm) if rm.kind() == std::io::ErrorKind::NotFound => err,
        Err(_) => {
            let name = tmp
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            sink.degrade(
                Kind::AtomicWriteTmpLeft,
                tmp_left_ctx(report_path.parent()),
                &tmp_note(&name),
            );
            err
        }
    }
}

/// 残 tmp 记账用的 ctx。
///
/// 口径说明：`run_dir` 取残 tmp 所在目录（账本落盘时能看出是哪一次运行留下的）。
fn tmp_left_ctx<'a>(run_dir: Option<&'a Path>) -> Ctx<'a> {
    Ctx {
        kind: Model::JudgeClassify,
        domain: Domain::Storygen,
        run_dir,
    }
}

/// 相对路径闸：拒 `..` 段、根与前缀（绝对路径），并保证 realpath 不越出当前工作目录。
///
/// 口径：闸的作用域是**根下的相对片段**——绝对路径与带盘符前缀的路径一律拒收；
/// realpath 越界的判据是「解析后的路径仍在当前工作目录（进程沙箱根）之内」。
pub fn safe_path(p: &Path) -> Result<PathBuf, crate::schema::error::Error> {
    let rel = relative_of(p)?;
    let root = root_dir()?;
    let (ancestor, tail) = resolve(&rel)?;
    let full = join_tail(&ancestor, &tail);
    if !full.starts_with(&root) {
        return Err(reject("realpath 越界", &rel));
    }
    Ok(rel)
}

/// 档名闸：档名必须是单一 `Normal` 段（闭集形状）。
///
/// 闭集口径：规格只给「档名越闭集」这一拒收类别，未给具体档名清单，故本件按
/// **档名形状闭集**实现（非空、单一路径段、无分隔符与盘符冒号、非 `.` / `..`、无 NUL）。
pub fn safe_name(name: &str) -> Result<&str, crate::schema::error::Error> {
    if name.is_empty() {
        return Err(reject("档名为空", name));
    }
    let mut comps = Path::new(name).components();
    let Some(Component::Normal(seg)) = comps.next() else {
        return Err(reject("档名不是单一路径段", name));
    };
    if comps.next().is_some() {
        return Err(reject("档名含路径分隔符", name));
    }
    if seg != std::ffi::OsStr::new(name) {
        return Err(reject("档名不是单一路径段", name));
    }
    if name.contains('/') || name.contains('\\') || name.contains(':') {
        return Err(reject("档名含分隔符或盘符", name));
    }
    if name == "." || name == ".." {
        return Err(reject("档名是相对引用", name));
    }
    if name.contains('\0') {
        return Err(reject("档名含 NUL", name));
    }
    Ok(name)
}

/// 目录闸：词法闸（相对、无 `..`、无根与前缀）+ 存在时必须是目录 + 目录内不得有指向目录外的符号链接。
///
/// 拒收面覆盖「目录含入外」（目录里的符号链接指向目录外）与 realpath 越界。
pub fn safe_dir(p: &Path) -> Result<PathBuf, crate::schema::error::Error> {
    let rel = relative_of(p)?;
    let root = root_dir()?;
    let (ancestor, tail) = resolve(&rel)?;
    let full = join_tail(&ancestor, &tail);
    if !full.starts_with(&root) {
        return Err(reject("realpath 越界", &rel));
    }
    check_dir_target(&full, &rel)?;
    Ok(rel)
}

/// 显式根锚定目录闸：校验 `target` 是无 `..` 的相对路径、其 realpath 落在 `root` 之下、
/// 存在时必须是目录且目录内直接符号链接不得指向该目录之外。
///
/// 返回锚定在 canonical `root` 下的绝对目录路径（不依赖进程 CWD）。
pub fn safe_dir_under(root: &Path, target: &Path) -> Result<PathBuf, crate::schema::error::Error> {
    let root_full = fs::canonicalize(root).map_err(|e| reject_io("根目录不可解析", root, &e))?;
    if !root_full.is_dir() {
        return Err(reject("根目录不是目录", root));
    }
    let rel = relative_of(target)?;
    let joined = root_full.join(&rel);
    let (ancestor, tail) = resolve(&joined)?;
    let full = join_tail(&ancestor, &tail);
    if !full.starts_with(&root_full) {
        return Err(reject("realpath 越界", &rel));
    }
    check_dir_target(&full, &rel)?;
    Ok(full)
}

/// 目录目标存在性及直接符号链接不越界检查（`safe_dir` / `safe_dir_under` 共用）。
fn check_dir_target(full: &Path, rel: &Path) -> Result<(), crate::schema::error::Error> {
    if !full.exists() {
        return Ok(());
    }
    if !full.is_dir() {
        return Err(reject("不是目录", rel));
    }
    let entries = fs::read_dir(full).map_err(|e| reject_io("目录不可读", rel, &e))?;
    for entry in entries {
        let entry = entry.map_err(|e| reject_io("目录项不可读", rel, &e))?;
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if !file_type.is_symlink() {
            continue;
        }
        let target = fs::canonicalize(entry.path())
            .map_err(|e| reject_io("目录内链接不可解析", &entry.path(), &e))?;
        if !target.starts_with(full) {
            return Err(reject("目录含入外", &entry.path()));
        }
    }
    Ok(())
}

/// 目录 + 档名的组合闸：档名过档名闸、目录过目录闸、档路径不得等于目录本体、
/// 档的 realpath 不得越出目录。
///
/// 拒收面覆盖「档路径等于目录本体」与 realpath 越界。
pub fn contained(dir: &Path, name: &str) -> Result<PathBuf, crate::schema::error::Error> {
    let safe = safe_name(name)?;
    let dir_rel = safe_dir(dir)?;
    let joined = dir_rel.join(safe);
    if joined == dir_rel {
        return Err(reject("档路径等于目录本体", &joined));
    }
    let (dir_ancestor, dir_tail) = resolve(&dir_rel)?;
    let dir_full = join_tail(&dir_ancestor, &dir_tail);
    let (joined_ancestor, joined_tail) = resolve(&joined)?;
    let joined_full = join_tail(&joined_ancestor, &joined_tail);
    if joined_full == dir_full {
        return Err(reject("档路径等于目录本体", &joined));
    }
    if !joined_full.starts_with(&dir_full) {
        return Err(reject("realpath 越界", &joined));
    }
    Ok(joined)
}

/// 词法闸：只收相对路径（`Normal` 段），拒 `..` 段、根与前缀。
fn relative_of(p: &Path) -> Result<PathBuf, crate::schema::error::Error> {
    let mut out = PathBuf::new();
    for comp in p.components() {
        match comp {
            Component::Normal(seg) => out.push(seg),
            Component::CurDir => {}
            Component::ParentDir => return Err(reject("路径含 '..' 段", p)),
            Component::RootDir => return Err(reject("绝对路径（根）", p)),
            Component::Prefix(_) => return Err(reject("绝对路径（前缀）", p)),
        }
    }
    if out.as_os_str().is_empty() {
        return Err(reject("路径为空", p));
    }
    Ok(out)
}

/// 沙箱根：当前工作目录的 realpath（路径闸的越界判据）。
fn root_dir() -> Result<PathBuf, crate::schema::error::Error> {
    fs::canonicalize(".").map_err(|e| reject_io("工作目录不可解析", ".", &e))
}

/// 解析相对路径：返回最长存在祖先的 realpath 与其后缺失段。
///
/// 缺失段全是纯 `Normal` 段（`..` 已在词法闸拒收），拼回祖先不会越界。
fn resolve(rel: &Path) -> Result<(PathBuf, Vec<OsString>), crate::schema::error::Error> {
    let mut cur = rel.to_path_buf();
    let mut tail: Vec<OsString> = Vec::new();
    loop {
        match fs::canonicalize(&cur) {
            Ok(canon) => return Ok((canon, tail)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let Some(name) = cur.file_name().map(OsString::from) else {
                    return Err(reject_io("路径段不可解析", &cur, &e));
                };
                tail.push(name);
                let parent = cur.parent().map(Path::to_path_buf).unwrap_or_default();
                cur = if parent.as_os_str().is_empty() {
                    PathBuf::from(".")
                } else {
                    parent
                };
            }
            Err(e) => return Err(reject_io("路径不可解析", &cur, &e)),
        }
    }
}

/// 祖先 realpath 拼回缺失段。
fn join_tail(base: &Path, tail: &[OsString]) -> PathBuf {
    let mut out = base.to_path_buf();
    for seg in tail.iter().rev() {
        out.push(seg);
    }
    out
}

/// 闸拒收面的诊断细节：文本与路径两类。
///
/// 路径类型本身不实现 `Display`（`Path::display()` 才是它的显示形态），故此处自备一个
/// 私有 trait：文本原样、路径取 `Path::display()`。这样四个路径闸的拒收点都能把路径
/// 写进诊断文本，而不必在每个调用点手写 `display()`。
trait Detail {
    /// 该细节的诊断文本。
    fn detail(&self) -> String;
}

impl Detail for str {
    fn detail(&self) -> String {
        (*self).to_string()
    }
}

impl Detail for Path {
    fn detail(&self) -> String {
        self.display().to_string()
    }
}

impl Detail for PathBuf {
    fn detail(&self) -> String {
        self.display().to_string()
    }
}

/// 闸的拒收载荷：诊断文本即契约错误根的载荷（`crate::schema::error::Error` 是 newtype String）。
fn reject<D: Detail + ?Sized>(reason: &str, detail: &D) -> crate::schema::error::Error {
    let mut msg = String::with_capacity(reason.len() + 16);
    let _ = write!(msg, "fsio: {reason}: {}", detail.detail());
    crate::schema::error::Error(msg)
}

/// 闸的拒收载荷（附底层 IO 诊断）。
fn reject_io<D: Detail + ?Sized>(
    reason: &str,
    detail: &D,
    source: &std::io::Error,
) -> crate::schema::error::Error {
    let mut msg = String::with_capacity(reason.len() + 24);
    let _ = write!(msg, "fsio: {reason}: {}: {source}", detail.detail());
    crate::schema::error::Error(msg)
}

#[cfg(test)]
#[expect(clippy::unwrap_used, reason = "测试")]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    use crate::schema::port::Loud;
    use support::assert_matches;

    /// sync 时刻的观测：tmp 路径 + tmp 字节 + 目标档字节。
    struct Observation {
        tmp: PathBuf,
        tmp_text: String,
        target_text: String,
    }

    /// 计数 + 观测的 sync 注入点（私有 seam 的测试实现）。
    struct Recorder {
        calls: Cell<u32>,
        target: PathBuf,
        seen: RefCell<Option<Observation>>,
    }

    impl Recorder {
        fn new(target: PathBuf) -> Self {
            Self {
                calls: Cell::new(0),
                target,
                seen: RefCell::new(None),
            }
        }
    }

    impl Flush for Recorder {
        fn flush(&mut self, tmp: &Path, _file: &File) -> std::io::Result<()> {
            self.calls.set(self.calls.get() + 1);
            let tmp_text = fs::read_to_string(tmp).unwrap_or_default();
            let target_text = fs::read_to_string(&self.target).unwrap_or_default();
            *self.seen.borrow_mut() = Some(Observation {
                tmp: tmp.to_path_buf(),
                tmp_text,
                target_text,
            });
            Ok(())
        }
    }

    /// 空账本：只记事件条数（原子写成功路径不该有降级事件）。
    #[derive(Default)]
    struct Null {
        events: usize,
    }

    impl Sink for Null {
        fn degrade(&mut self, _kind: Kind, _ctx: Ctx<'_>, _note: &str) {
            self.events += 1;
        }
        fn drop_item(&mut self, _kind: Kind, _ctx: Ctx<'_>, _note: &str) {
            self.events += 1;
        }
        fn tick(&mut self, _kind: Kind, _n: u64) {
            self.events += 1;
        }
        fn fail(&mut self, kind: Kind, _ctx: Ctx<'_>, note: &str) -> Loud {
            Loud {
                kind,
                note: note.to_string(),
            }
        }
    }

    /// 唯一临时目录。
    fn temp_dir(tag: &str) -> PathBuf {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "kernel-schema-fsio-unit-{tag}-{}-{stamp}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn durable_为真时_sync_恰好一次且序为_先写后_sync_再_rename() {
        let dir = temp_dir("order");
        let target = dir.join("pack.json");
        fs::write(&target, "旧全量").unwrap();
        let mut sink = Null::default();
        let mut recorder = Recorder::new(target.clone());
        atomic_write_flushed(&target, "新全量", true, true, &mut sink, &mut recorder).unwrap();
        assert_eq!(recorder.calls.get(), 1);
        let seen = recorder.seen.borrow();
        let seen = seen.as_ref().unwrap();
        assert_eq!(seen.tmp_text, "新全量", "write_all 必须早于 sync");
        assert_eq!(seen.target_text, "旧全量", "rename 必须晚于 sync");
        assert_eq!(fs::read_to_string(&target).unwrap(), "新全量");
        assert_eq!(sink.events, 0);
    }

    #[test]
    fn durable_为假时不触发_sync() {
        let dir = temp_dir("nodurable");
        let target = dir.join("pack.json");
        let mut sink = Null::default();
        let mut recorder = Recorder::new(target.clone());
        atomic_write_flushed(&target, "新全量", false, true, &mut sink, &mut recorder).unwrap();
        assert_eq!(recorder.calls.get(), 0);
        assert_eq!(fs::read_to_string(&target).unwrap(), "新全量");
    }

    #[test]
    fn 相对目标_父目录为空_仍能落盘() {
        // 目标 `档名` 的父目录是空串（归一为 `.`）：落盘不得因父目录为空而失败。
        let name = format!("rel-pack-{}-{}.json", std::process::id(), now_ns());
        let target = PathBuf::from(&name);
        let mut sink = Null::default();
        atomic_write_flushed(
            &target,
            "内容",
            false,
            true,
            &mut sink,
            &mut recorder_stub(),
        )
        .unwrap();
        assert_eq!(fs::read_to_string(&target).unwrap(), "内容");
        fs::remove_file(&target).unwrap();
    }

    #[test]
    fn tmp_名是_suffix_pid_ns_tmp() {
        let dir = temp_dir("tmpname");
        let target = dir.join("pack.json");
        let mut sink = Null::default();
        let mut recorder = Recorder::new(target.clone());
        atomic_write_flushed(&target, "新全量", true, true, &mut sink, &mut recorder).unwrap();
        let seen = recorder.seen.borrow();
        let seen = seen.as_ref().unwrap();
        let name = seen
            .tmp
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap();
        assert!(name.starts_with("pack.json."), "tmp 名缺少 suffix：{name}");
        assert!(name.ends_with(".tmp"), "tmp 名后缀不对：{name}");
        assert!(is_tmp_name(&name), "tmp 名不是残 tmp 形状：{name}");
        // tmp 名形状是 `{suffix}.{pid}.{ns}.tmp`（规格 §3 `fsio.rs`）：pid 段紧跟 suffix 之后，
        // 故此处比对 `pack.json.{pid}.`，而不是带前导点的 `.pack.json.{pid}.`。
        let pid = std::process::id().to_string();
        assert!(
            name.contains(&format!("pack.json.{pid}.")),
            "tmp 名缺 pid 段：{name}"
        );
    }

    #[test]
    fn 残_tmp_被记账且主链_仍_ok() {
        let dir = temp_dir("leftover");
        let stale = dir.join("pack.json.111.222.tmp");
        fs::write(&stale, "半截").unwrap();
        let target = dir.join("pack.json");
        let mut sink = Null::default();
        atomic_write_flushed(
            &target,
            "新全量",
            true,
            true,
            &mut sink,
            &mut recorder_stub(),
        )
        .unwrap();
        assert_eq!(sink.events, 1);
    }

    /// 给残 tmp 用例用的空注入点（sync 不被观测）。
    fn recorder_stub() -> impl Flush {
        struct Stub;
        impl Flush for Stub {
            fn flush(&mut self, _tmp: &Path, _file: &File) -> std::io::Result<()> {
                Ok(())
            }
        }
        Stub
    }

    #[test]
    fn 写失败后自建_tmp_已删() {
        let dir = temp_dir("failure");
        let target = dir.join("target-dir");
        fs::create_dir_all(&target).unwrap();
        let mut sink = Null::default();
        let err =
            atomic_write_flushed(&target, "内容", true, true, &mut sink, &mut recorder_stub())
                .unwrap_err();
        assert_matches!(err, Error::Io { .. });
        for entry in fs::read_dir(&dir).unwrap() {
            let name = entry.unwrap().file_name().to_string_lossy().into_owned();
            assert!(!name.ends_with(".tmp"), "残 tmp 未删：{name}");
        }
        assert_eq!(sink.events, 0);
    }
}
