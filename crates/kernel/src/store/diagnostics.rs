//! run_dir 损坏诊断面：逐流件给出 `Report` 与首个坏字节偏移，**只报告、不删除、不改写**。
//!
//! 失败面只有一个：模块级 `Error::Io { path, source }`（IO 失败，沿 L1
//! `crate::schema::fsio::Error` 的形态，01:168）。**坏行不是失败面**（计入
//! `Report.corrupt`），**缺流件不是失败面**（该流件不出现在结果里）。
//! **`run_dir` 缺失或不是目录是失败面**（不得装成空扫描成功）。流件不可读仍是失败面。
//! 无 `Other(String)` 兜底变体，也不在 crate 根另立第二个同名根。
//!
//! 结果面 `Report` 是 L1 `crate::schema::model::Report`（`scanned` / `corrupt` /
//! `first_bad_byte_offset`）：按 §11.4.11 与 02:495，它是**下沉到 L1 的跨 crate 值类型**
//! （生产方 `kernel_store`、消费方 `app`），本 crate 只生产不重定义。
//!
//! ## 为什么本面不调 `crate::store::atomlog::Log` / `crate::store::eventlog::Log`
//!
//! 恢复读 `scan_lenient` 是**已开册的内存面**上的读口，而开册（`Log::open`）会建目录、
//! 写流件头行；诊断面必须**零写盘**（只报告、不删除、不改写），因此本面按与恢复读
//! **同源的口径**只读扫描流件字节：行型取 L1 `crate::schema::model::{Atom, Edge, Event}`
//! （与写侧同一份契约），行级坏行判定 = JSON 坏 / 非 JSON 对象 / L1 `validate()` 拒收，
//! 单调编号（atoms 的 `aid`、events 的 `eid`）回退或重复亦计坏行。口径逐条写在
//! [`scan_run_dir`] 的文档里，供 `atomlog` / `eventlog` 两件的恢复读对齐。
//!
//! ## 本模块的写面
//!
//! 零：本文件只 `File::open` + `read_until`，不建目录、不建文件、不删、不改写。

#![forbid(unsafe_code)]

use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use crate::schema::model::{Atom, Edge, Event, Report};

/// 诊断面失败面：只承载 IO 失败（目录缺失 / 不是目录 / 目录或流件不可读）。
///
/// 坏行不是失败面（走 `Report.corrupt`），缺流件不是失败面（该流件不出现在结果里）。
/// `run_dir` 本身缺失或不是目录是失败面。
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// 目录或流件不可读（IO 失败）。
    #[error("diagnostics io failed: {path}: {source}")]
    Io {
        /// 出问题的路径（流件路径）。
        path: PathBuf,
        /// 底层 IO 错误。
        source: std::io::Error,
    },
}

/// 流件行型（内部判别器）。
///
/// 无落盘串（不参与任何 wire 契约），故不走 `crate::wire_closed_set!`。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stream {
    /// `atoms.jsonl`：行型是 L1 `crate::schema::model::Atom`。
    Atoms,
    /// `edges.jsonl`：行型是 L1 `crate::schema::model::Edge`。
    Edges,
    /// `events.jsonl`：行型是 L1 `crate::schema::model::Event`。
    Events,
}

/// 三条流件的固定扫描序（诊断结果的键、流件名、行型）。
const STREAMS: [(&str, &str, Stream); 3] = [
    ("atoms", "atoms.jsonl", Stream::Atoms),
    ("edges", "edges.jsonl", Stream::Edges),
    ("events", "events.jsonl", Stream::Events),
];

/// 逐流件的扫描结果：`("atoms", report)` / `("edges", report)` / `("events", report)`。
///
/// `dir` 缺失或不是目录时返回 [`Error::Io`]（fail-closed，不得装成空结果成功）。
/// 目录存在时：缺流件不是失败面（该流件不出现在结果里）；坏行不是失败面（计入
/// `Report.corrupt`）；流件不可读仍返回 [`Error::Io`]。
/// 本面**只读**——不删除、不改写、不创建任何文件。
///
/// # 口径（与恢复读 `scan_lenient` 同源）
///
/// - `scanned` = 数据行数（**不含**头行、**含**坏行）；良好行数 = `scanned - corrupt`。
/// - `corrupt` = 坏行数：JSON 坏 / 非 JSON 对象 / L1 `validate()` 拒收 / 单调编号回退或重复。
/// - `first_bad_byte_offset` = 首个坏行的**行首字节偏移**（无坏行时 `None`）。
/// - 头行：仅 `atoms` / `edges` 的首行，若是 JSON 对象且**不是**合法数据行，判作头行；
///   头行不是数据行，不计 `scanned`。`events` 不写头行，首行按数据行处理。
/// - 空流件（零字节）：`atoms` / `edges` 按「缺头行」记一处坏行；`events` 视为尚无事件。
///
/// - 悬边（`Why::DanglingEdge`）与边撞键不在本面判定：归档分片与悬边的关系规格未定，
///   本面只做**行级**坏行判定。
/// - 头行的**内容形状**规格未钉死（流件头行未下沉到 L1），故本面只按
///   「首行是 JSON 对象且不是合法数据行」识别头行，不校验头行自身的键面。
pub fn scan_run_dir(dir: &Path) -> Result<Vec<(&'static str, Report)>, Error> {
    match std::fs::metadata(dir) {
        Ok(meta) if meta.is_dir() => {}
        Ok(_) => {
            return Err(Error::Io {
                path: dir.to_path_buf(),
                source: std::io::Error::new(
                    std::io::ErrorKind::NotADirectory,
                    "run_dir is not a directory",
                ),
            });
        }
        Err(source) => {
            return Err(Error::Io {
                path: dir.to_path_buf(),
                source,
            });
        }
    }
    let mut out: Vec<(&'static str, Report)> = Vec::with_capacity(STREAMS.len());
    for (name, file, kind) in STREAMS {
        let path = dir.join(file);
        // 缺流件不是失败面：跳过，该流件不出现在结果里。
        let Some(report) = scan_stream(&path, kind)? else {
            continue;
        };
        out.push((name, report));
    }
    Ok(out)
}

/// 扫一条流件：`None` = 流件不存在（缺流件不是失败面）。
///
/// 只读：只 `File::open` + `read_until`，零写盘。
fn scan_stream(path: &Path, kind: Stream) -> Result<Option<Report>, Error> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(source) if source.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(source) => {
            return Err(Error::Io {
                path: path.to_path_buf(),
                source,
            });
        }
    };
    let mut reader = BufReader::new(file);
    let mut buf: Vec<u8> = Vec::new();
    let mut offset: usize = 0;
    let mut lines: u64 = 0;
    let mut scanned: u64 = 0;
    let mut corrupt: u64 = 0;
    let mut first_bad: Option<usize> = None;
    let mut last_id: Option<i64> = None;

    loop {
        buf.clear();
        let read = match reader.read_until(b'\n', &mut buf) {
            Ok(read) => read,
            Err(source) => {
                return Err(Error::Io {
                    path: path.to_path_buf(),
                    source,
                });
            }
        };
        if read == 0 {
            break;
        }
        let line_start = offset;
        offset += read;
        lines += 1;
        let line = strip_eol(&buf);
        // atoms/edges 首行若不是合法数据行，判作流件头行；events 不写头行。
        if lines == 1 && kind != Stream::Events && is_header_line(line, kind) {
            continue;
        }
        scanned += 1;
        match parse_row(line, kind) {
            Row::Bad => {
                corrupt += 1;
                if first_bad.is_none() {
                    first_bad = Some(line_start);
                }
            }
            Row::Good(id) => {
                // 单调编号（atoms 的 `aid`、events 的 `eid`）回退或重复 → 坏行。
                if let Some(prev) = last_id
                    && let Some(cur) = id
                    && cur <= prev
                {
                    corrupt += 1;
                    if first_bad.is_none() {
                        first_bad = Some(line_start);
                    }
                } else if let Some(cur) = id {
                    last_id = Some(cur);
                }
            }
        }
    }

    if lines == 0 {
        if kind == Stream::Events {
            return Ok(Some(Report {
                scanned: 0,
                corrupt: 0,
                first_bad_byte_offset: None,
            }));
        }
        // atoms/edges 空流件：缺头行记一处坏行，偏移指向文件头。
        return Ok(Some(Report {
            scanned: 0,
            corrupt: 1,
            first_bad_byte_offset: Some(0),
        }));
    }
    Ok(Some(Report {
        scanned,
        corrupt,
        first_bad_byte_offset: first_bad,
    }))
}

/// 一行的判定结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Row {
    /// 合法行；`id` 是该流件的单调编号（边流件无单调编号 → `None`）。
    Good(Option<i64>),
    /// 坏行：JSON 坏 / 非 JSON 对象 / L1 `validate()` 拒收。
    Bad,
}

/// 判一行是不是流件头行：首行是 JSON 对象、且不是该流件的合法数据行。
///
/// 头行的键面规格未钉死，故只按「是 JSON 对象」+「不是合法数据行」两条件识别。
fn is_header_line(line: &[u8], kind: Stream) -> bool {
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(line) else {
        // 连 JSON 都不是 → 是坏数据行，不是头行。
        return false;
    };
    if !value.is_object() {
        return false;
    }
    matches!(parse_row(line, kind), Row::Bad)
}

/// 判一行是不是合法数据行（行型取 L1 契约类型，判定走 L1 `validate()`）。
fn parse_row(line: &[u8], kind: Stream) -> Row {
    match kind {
        Stream::Atoms => match serde_json::from_slice::<Atom>(line) {
            Ok(atom) => match atom.validate() {
                Ok(()) => Row::Good(Some(atom.aid)),
                Err(_) => Row::Bad,
            },
            Err(_) => Row::Bad,
        },
        Stream::Edges => match serde_json::from_slice::<Edge>(line) {
            Ok(edge) => match edge.validate() {
                // 边行没有单调编号（`src` / `dst` 是引用，不是本流件的序号）。
                Ok(()) => Row::Good(None),
                Err(_) => Row::Bad,
            },
            Err(_) => Row::Bad,
        },
        Stream::Events => match serde_json::from_slice::<Event>(line) {
            Ok(event) => match event.validate() {
                Ok(()) => Row::Good(Some(event.eid)),
                Err(_) => Row::Bad,
            },
            Err(_) => Row::Bad,
        },
    }
}

/// 去掉行尾的 `\n` 与 `\r`（流件行尾是 `\n`；`\r\n` 也收）。
fn strip_eol(buf: &[u8]) -> &[u8] {
    let mut line = buf;
    if let Some(stripped) = line.strip_suffix(b"\n") {
        line = stripped;
    }
    if let Some(stripped) = line.strip_suffix(b"\r") {
        line = stripped;
    }
    line
}
