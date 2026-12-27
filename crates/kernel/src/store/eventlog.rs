//! 事件轴：events 流件的追加与发号、回放闸、行迭代、恢复读。
//!
//! ## 落盘面
//!
//! `events.jsonl`：**只有 11 键事件行**（`eid` / `kind` / `who` / `when` / `where` / `text` /
//! `cause_eid` / `successors` / `dependencies` / `is_major` / `death`），一行一事件，
//! 字节序只经 `crate::schema::value::canonical_json`（键按码点升序、无空白、非 ASCII 原样）。
//!
//! **不写流件头行**（与 `crate::store::atomlog` 的 `atoms.jsonl` 不同形，理由三条）：
//!
//! 1. 规格 §3 `eventlog.rs` 的类型面与 `open` 签名未列头行（对比同文件 §3 `atomlog.rs` 的
//!    `open` 明写「建目录 / 写流件头行」）；
//! 2. 画面层（`07-画面层.md:285`）以 `--events <path>` 只读消费事件流，契约是
//!    「canonical 字节序 + **11 键行**」——头行不是 11 键行，会被画面层计成一处坏行；
//! 3. 规格 §3 `eventlog.rs` 测试清单要求「`events.jsonl` 落盘字节与冻结件**逐字节相等**」，
//!    而头行含墙钟 `created`，整档字节不可能等于冻结件（无头行则整档字节可冻结）。
//!
//! ## 口径与待定
//!
//! 失败面只有 crate 根的两条：`Error::EventLogCorrupt`（坏行面，带 `byte_offset`）与
//! `Error::EventLogReadonly`（回放闸内写入，**可恢复**：捕获后继续回放）；落盘 IO 失败走
//! `Error::Fs`，写侧自闸拒收走 `Error::Schema`。

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Write as _};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::schema::consts::{Domain, Model};
use crate::schema::model::Event;
use crate::schema::port::{Ctx, Kind, Ledger, Sink};
use crate::schema::value::canonical_json;
use serde::Serialize;

use crate::store::{Error, Why};

// ---------------------------------------------------------------------------
// 常量
// ---------------------------------------------------------------------------

/// 事件流件档名。
const EVENTS_NAME: &str = "events.jsonl";

/// 恢复读坏行记账的 note 串（固定；§11.4.11 的 `store.corrupt_row`）。
const CORRUPT_NOTE: &str = "store.corrupt_row";

// ---------------------------------------------------------------------------
// 类型面
// ---------------------------------------------------------------------------

/// 空事件单例（02:487）：免判 `None` 的空对象。
///
/// L1 `Event` 的字段面全是必填（`eid` / `kind` / `who` / `when` / `where` / `text` /
/// `cause_eid` / `successors` / `dependencies` / `is_major` / `death`），故空事件在 Rust 侧
/// 不是「字段全空的 `Event`」，而是**未发号的事件**（`eid == 0`）；判定见 [`is_null_event`]。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Null;

impl Null {
    /// 空事件的 eid 字面（源树 `NULL_EID`，`worldsim/eventlog.py:7`）。
    pub const EID: &'static str = "NULL_EVENT";
}

/// 判定一个事件是不是空事件。
#[must_use]
pub fn is_null_event(ev: &Event) -> bool {
    ev.eid == 0
}

/// events 流件。字段私有：发号与水位只经本件的方法面。
pub struct Log {
    /// 落盘目录（`events.jsonl` 所在目录）。
    dir: PathBuf,
    /// 发号水位（下一个 eid，从 1 起）。
    next_eid: i64,
    /// 内存事件账（只增不改；按 eid 升序）。
    events: BTreeMap<i64, Event>,
    /// 回放闸：置位期间 `append` / `append_durable` 一律 `Err(Error::EventLogReadonly)`。
    readonly: bool,
    /// 降级账本出口（恢复读的坏行记账走这里）。
    sink: Mutex<Box<dyn Sink>>,
    /// 缓存的追加文件句柄（首次写入时打开并复用，避免每次追加重开文件）。
    file: Mutex<Option<File>>,
}

impl fmt::Debug for Log {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Log")
            .field("dir", &self.dir)
            .field("next_eid", &self.next_eid)
            .field("events", &self.events.len())
            .field("readonly", &self.readonly)
            .finish_non_exhaustive()
    }
}

// ---------------------------------------------------------------------------
// 方法面
// ---------------------------------------------------------------------------

impl Log {
    /// 开册：建目录 / 读回流件重建内存镜像与水位；坏行即 `Err`（fail-closed）。
    ///
    /// 降级账本出口用 L1 的 [`Ledger`] 本地构造（只收降级事件，不外泄、不外传）；
    /// 需要自备账本的装配面 / 测试面用 [`Log::open_with_sink`]。
    ///
    /// 本件**不设目录闸**（口径与 `crate::store::atomlog` 同）：闸的作用域是「当前工作目录下的
    /// 相对片段」，而流件目录是运行目录（绝对路径，与 `state` 面、`Store::new` 同一口径）。
    pub fn open(dir: &Path) -> Result<Log, Error> {
        Log::open_with_sink(dir, Box::new(Ledger::new()))
    }

    /// 自带降级账本出口开册：恢复读的坏行记账走注入的账本。
    ///
    /// 出口是 `Box<dyn Sink>`：账本要在 `&self` 的恢复读口里被调用（`Sink` 的方法收
    /// `&mut self`），故须有内部可变性（`Mutex`）；`Box` 不可省——`Mutex<dyn Sink>`
    /// 的 `CoerceUnsized` impl 在标准库尚未稳定，直接持 `dyn Sink` 不可构造。
    /// 装配面若要与别的事件轴共用同一本账，自备一个共享状态的 `Sink` 实现即可。
    pub fn open_with_sink(dir: &Path, sink: Box<dyn Sink>) -> Result<Log, Error> {
        fs::create_dir_all(dir).map_err(|source| io_error(dir, source))?;
        let path = dir.join(EVENTS_NAME);
        let (events, next_eid) = rebuild(&path)?;
        Ok(Log {
            dir: dir.to_path_buf(),
            next_eid,
            events,
            readonly: false,
            sink: Mutex::new(sink),
            file: Mutex::new(None),
        })
    }

    /// 纯只读打开事件流件（不 `create_dir_all`、不写头行、不打开写句柄）。
    ///
    /// 流件或目录不存在时返回空只读账（`next_eid = 1`），绝不改动磁盘；
    /// 后续调用 `append` / `append_durable` 一律返回 `Err(Error::EventLogReadonly)`。
    pub fn open_readonly(dir: &Path) -> Result<Log, Error> {
        let path = dir.join(EVENTS_NAME);
        let (events, next_eid) = rebuild(&path)?;
        Ok(Log {
            dir: dir.to_path_buf(),
            next_eid,
            events,
            readonly: true,
            sink: Mutex::new(Box::new(Ledger::new())),
            file: Mutex::new(None),
        })
    }

    /// 追加一个事件：写前闸序（全过才写，任一不过零改动）→ canonical_json 追加 → 发号返回 eid。
    ///
    /// 闸序：① 回放闸（置位即 `Err(Error::EventLogReadonly)`）；② 行面自闸
    /// （`Event::validate` 不通过即 `Err(Error::Schema(..))`）。两闸都在**写前**，
    /// 任一不过则流件与内存面零改动。
    ///
    /// 发号取本 log 的 `next_eid`（入参 `ev.eid` **不参与发号**，与 `crate::store::atomlog` 的发号
    /// 口径同）；写入流件的行 `eid` 是发到的号。
    pub fn append(&mut self, ev: &Event) -> Result<i64, Error> {
        self.append_inner(ev, false)
    }

    /// durable 面：行写完后 `File::sync_data()`，返回 eid（§11.4.10）。
    pub fn append_durable(&mut self, ev: &Event) -> Result<i64, Error> {
        self.append_inner(ev, true)
    }

    /// 严格口行迭代：逐条产出事件，坏行即 `Err`（`byte_offset` 指回原位置）。
    ///
    /// 严格口 fail-closed：首个坏行即产出 `Err(Error::EventLogCorrupt { .. })`，迭代随即结束
    /// （不再产出其后的行）。
    /// 严格口**不记账**（01:305：只有恢复口 `scan_lenient` 记 `store_corrupt_row`）。
    ///
    /// 头行不是数据行（跳过，口径与 `crate::store::diagnostics` 同源）。
    pub fn iter(&self) -> impl Iterator<Item = Result<Event, Error>> + '_ {
        let path = self.path();
        let mut reader = Reader::open(&path);
        let mut stopped = false;
        std::iter::from_fn(move || {
            if stopped {
                return None;
            }
            loop {
                match reader.next_line() {
                    Ok(None) => return None,
                    Ok(Some((line, offset, no))) => {
                        if no == 1 && is_header_line(&line) {
                            // 首行是头行（不是数据行），跳过。
                            continue;
                        }
                        if line.is_empty() {
                            continue;
                        }
                        return Some(match parse_event_row(&line) {
                            Ok(event) => Ok(event),
                            Err(why) => {
                                // 严格口 fail-closed：首个坏行即止（迭代随即结束）。
                                stopped = true;
                                Err(corrupt(&path, no, offset, why))
                            }
                        });
                    }
                    Err(err) => {
                        stopped = true;
                        return Some(Err(err));
                    }
                }
            }
        })
    }

    /// 恢复读：跳过坏行并计数；严格口 `iter()` 语义不变（§11.4.11）。
    ///
    /// 口径与 `crate::store::diagnostics::scan_run_dir` **同源**（同一份判据，两处对齐）：
    ///
    /// - `scanned` = 数据行数（不含头行、含坏行与空行）；
    /// - `corrupt` = 坏行数（JSON 坏 / 非 JSON 对象 / `Event::validate` 拒收 / eid 回退或重复）；
    /// - `first_bad_byte_offset` = 首个坏行的行首字节偏移；
    /// - 头行 = 首行是 JSON 对象且不是合法数据行（不计 `scanned`）；
    /// - 空流件（零字节）按「缺头行」记一处坏行（偏移 0）。
    ///
    /// 返回的报告面是 L1 的 `crate::schema::model::Report`（跨 crate 契约类型，唯一定义点
    /// 在 L1；见模块头注第 1 条）。坏行同时经降级账本记一条 `Kind::StoreCorruptRow`
    /// （note 串固定 `store.corrupt_row`）。
    pub fn scan_lenient(&self) -> (Vec<Event>, crate::schema::model::Report) {
        let path = self.path();
        let mut events: Vec<Event> = Vec::new();
        let mut scanned: u64 = 0;
        let mut corrupt: u64 = 0;
        let mut first_bad: Option<usize> = None;
        let mut last: Option<i64> = None;
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(_) => {
                // 缺流件 / 不可读都不是坏行口径（无行可扫；诊断面同样不把缺流件算成坏行）。
                return (
                    events,
                    crate::schema::model::Report {
                        scanned,
                        corrupt,
                        first_bad_byte_offset: None,
                    },
                );
            }
        };
        if bytes.is_empty() {
            // 空流件：缺头行（`Why::MissingHeader` 口径；与诊断面同源）。
            corrupt += 1;
            first_bad = Some(0);
            self.degrade_corrupt();
            return (
                events,
                crate::schema::model::Report {
                    scanned,
                    corrupt,
                    first_bad_byte_offset: first_bad,
                },
            );
        }
        for (line, offset, no) in Lines::new(&bytes) {
            if no == 1 && is_header_line(line) {
                continue;
            }
            if line.is_empty() {
                continue;
            }
            scanned += 1;
            match parse_event_row(line) {
                Ok(event) => {
                    // 单调编号（eid）回退或重复 → 坏行（与诊断面同口径）。
                    if let Some(prev) = last
                        && event.eid <= prev
                    {
                        corrupt += 1;
                        if first_bad.is_none() {
                            first_bad = Some(offset);
                        }
                        self.degrade_corrupt();
                    } else {
                        last = Some(event.eid);
                        events.push(event);
                    }
                }
                Err(_) => {
                    corrupt += 1;
                    if first_bad.is_none() {
                        first_bad = Some(offset);
                    }
                    self.degrade_corrupt();
                }
            }
        }
        (
            events,
            crate::schema::model::Report {
                scanned,
                corrupt,
                first_bad_byte_offset: first_bad,
            },
        )
    }

    /// 回放闸开关：置位期间 `append` / `append_durable` 返回
    /// `Err(Error::EventLogReadonly)`（02:487；该变体**可恢复**：捕获后继续回放）。
    pub fn set_readonly(&mut self, readonly: bool) {
        self.readonly = readonly;
    }

    /// 水位只读面：下一个 eid（发号从 1 起）。
    pub fn next_eid(&self) -> i64 {
        self.next_eid
    }

    /// 按 `eid` 集合批量读取事件（按 `eid` 升序返回，零盘 IO）。
    #[must_use]
    pub fn events_by_eids(&self, wanted: &BTreeSet<i64>) -> Vec<Event> {
        wanted
            .iter()
            .filter_map(|eid| self.events.get(eid).cloned())
            .collect()
    }

    /// 按回合号闭区间 `[lo, hi]` 读取事件（按 `eid` 升序返回，零盘 IO）。
    #[must_use]
    pub fn events_by_turn_range(&self, lo: i64, hi: i64) -> Vec<Event> {
        if lo > hi {
            return Vec::new();
        }
        self.events
            .values()
            .filter(|ev| ev.when.turn >= lo && ev.when.turn <= hi)
            .cloned()
            .collect()
    }

    /// 按参与者名读取事件（按 `eid` 升序返回，零盘 IO）。
    #[must_use]
    pub fn events_by_who(&self, who: &str) -> Vec<Event> {
        self.events
            .values()
            .filter(|ev| ev.who.iter().any(|actor| actor == who))
            .cloned()
            .collect()
    }

    /// 按地点名读取事件（按 `eid` 升序返回，零盘 IO）。
    #[must_use]
    pub fn events_by_place(&self, place: &str) -> Vec<Event> {
        self.events
            .values()
            .filter(|ev| ev.r#where == place)
            .cloned()
            .collect()
    }

    /// 追加的内部实现（durable 面只差一次 `sync_data`）。
    fn append_inner(&mut self, ev: &Event, durable: bool) -> Result<i64, Error> {
        // 闸一：回放闸（可恢复：捕获后继续回放）。
        if self.readonly {
            return Err(Error::EventLogReadonly);
        }
        // 闸二：行面自闸（L1 `Event::validate`）。发号取本 log 的水位，入参 eid 不参与发号。
        let eid = self.next_eid;
        let mut row = ev.clone();
        row.eid = eid;
        row.validate().map_err(Error::Schema)?;
        let line = canonical_line(&row)?;
        // 落盘：复用缓存的追加句柄（缺则首次打开并缓存；本件不写头行）。
        let path = self.path();
        let mut handle = crate::store::lock(&self.file);
        if handle.is_none() {
            let opened = OpenOptions::new()
                .append(true)
                .create(true)
                .open(&path)
                .map_err(|source| io_error(&path, source))?;
            *handle = Some(opened);
        }
        let Some(file) = handle.as_mut() else {
            return Err(io_error(
                &path,
                std::io::Error::other("event log file handle unavailable"),
            ));
        };
        file.write_all(line.as_bytes())
            .map_err(|source| io_error(&path, source))?;
        file.write_all(b"\n")
            .map_err(|source| io_error(&path, source))?;
        file.flush().map_err(|source| io_error(&path, source))?;
        if durable {
            file.sync_data().map_err(|source| io_error(&path, source))?;
        }
        drop(handle);
        // 内存面：只增不改。
        self.events.insert(eid, row);
        self.next_eid = eid + 1;
        Ok(eid)
    }

    /// 恢复读的坏行记账：`Kind::StoreCorruptRow`，note 串固定 `store.corrupt_row`。
    fn degrade_corrupt(&self) {
        let mut guard = crate::store::lock(&self.sink);
        guard.degrade(Kind::StoreCorruptRow, self.ctx(), CORRUPT_NOTE);
    }

    /// 降级记账用的 ctx（`port::Ctx` 的 `kind` 面是 LLM 调用面，规格未给文件系统事件
    /// 专用的 kind 变体，故取占位值并登记待定口径；与 `crate::store::atomlog` / `crate::store::fsio`
    /// 的同名记账同口径）。
    fn ctx(&self) -> Ctx<'_> {
        Ctx {
            kind: Model::JudgeClassify,
            domain: Domain::Storygen,
            run_dir: Some(self.dir.as_path()),
        }
    }

    /// 事件流件路径。
    fn path(&self) -> PathBuf {
        self.dir.join(EVENTS_NAME)
    }
}

// ---------------------------------------------------------------------------
// 读侧辅助
// ---------------------------------------------------------------------------

/// 重建内存镜像（事件面）：逐行重建、eid 严格递增；坏行即 `Err`（fail-closed）。
///
/// 缺流件不是失败面（还没有事件时流件不存在）：空账 + 水位 1。
fn rebuild(path: &Path) -> Result<(BTreeMap<i64, Event>, i64), Error> {
    let mut events: BTreeMap<i64, Event> = BTreeMap::new();
    let mut last: Option<i64> = None;
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(source) if source.kind() == std::io::ErrorKind::NotFound => {
            return Ok((events, 1));
        }
        Err(source) => return Err(io_error(path, source)),
    };
    for (line, offset, no) in Lines::new(&bytes) {
        if no == 1 && is_header_line(line) {
            continue;
        }
        if line.is_empty() {
            continue;
        }
        let event = parse_event_row(line).map_err(|why| corrupt(path, no, offset, why))?;
        if let Some(prev) = last
            && event.eid <= prev
        {
            let why = if event.eid == prev {
                Why::EidDuplicated
            } else {
                Why::EidRegressed
            };
            return Err(corrupt(path, no, offset, why));
        }
        last = Some(event.eid);
        events.insert(event.eid, event);
    }
    Ok((events, last.map_or(1, |eid| eid + 1)))
}

/// 解析一行事件：坏行给成因闭集。
fn parse_event_row(line: &[u8]) -> Result<Event, Why> {
    let event: Event = match serde_json::from_slice(line) {
        Ok(event) => event,
        Err(err) => return Err(classify_row_error(line, &err)),
    };
    if event.validate().is_err() {
        return Err(Why::HeaderRejected);
    }
    Ok(event)
}

/// 坏行成因的分类：JSON 坏 / 非 JSON 对象 / 键面被拒。
fn classify_row_error(line: &[u8], err: &serde_json::Error) -> Why {
    if err.is_syntax() {
        return Why::NotJson;
    }
    match line
        .iter()
        .copied()
        .find(|byte| !byte.is_ascii_whitespace())
    {
        Some(b'{') => Why::HeaderRejected,
        Some(_) => Why::NotObject,
        None => Why::NotJson,
    }
}

/// 头行判定：首行是 JSON 对象且不是合法数据行即头行（与 `crate::store::diagnostics` 同口径）。
fn is_header_line(line: &[u8]) -> bool {
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(line) else {
        return false;
    };
    if !value.is_object() {
        return false;
    }
    parse_event_row(line).is_err()
}

/// 流件行切分器：产出 `(行字节, 行起始偏移, 行号)`。
struct Lines<'a> {
    buf: &'a [u8],
    pos: usize,
    no: u64,
}

impl<'a> Lines<'a> {
    /// 新切分器。
    fn new(buf: &'a [u8]) -> Lines<'a> {
        Lines { buf, pos: 0, no: 0 }
    }
}

impl<'a> Iterator for Lines<'a> {
    type Item = (&'a [u8], usize, u64);

    fn next(&mut self) -> Option<Self::Item> {
        if self.pos >= self.buf.len() {
            return None;
        }
        let start = self.pos;
        let end = self.buf[start..]
            .iter()
            .position(|byte| *byte == b'\n')
            .map_or(self.buf.len(), |offset| start + offset);
        let line = &self.buf[start..end];
        self.pos = end + 1;
        self.no += 1;
        Some((line, start, self.no))
    }
}

/// 严格读面：逐行读流件（不整文件进内存），行号与字节偏移自准。
struct Reader {
    path: PathBuf,
    inner: Option<BufReader<File>>,
    open_error: Option<Error>,
    offset: usize,
    no: u64,
    finished: bool,
}

impl Reader {
    /// 开读面（开档失败不当场失败，第一次取行时以 `Err` 出面；流件不存在不是失败面：
    /// 还没有事件时流件尚未建）。
    fn open(path: &Path) -> Reader {
        match File::open(path) {
            Ok(file) => Reader {
                path: path.to_path_buf(),
                inner: Some(BufReader::new(file)),
                open_error: None,
                offset: 0,
                no: 0,
                finished: false,
            },
            Err(source) if source.kind() == std::io::ErrorKind::NotFound => Reader {
                path: path.to_path_buf(),
                inner: None,
                open_error: None,
                offset: 0,
                no: 0,
                finished: false,
            },
            Err(source) => Reader {
                path: path.to_path_buf(),
                inner: None,
                open_error: Some(io_error(path, source)),
                offset: 0,
                no: 0,
                finished: false,
            },
        }
    }

    /// 读下一行：`(行字节, 行起始偏移, 行号)`；EOF 是 `Ok(None)`。
    fn next_line(&mut self) -> Result<Option<(Vec<u8>, usize, u64)>, Error> {
        if self.finished {
            return Ok(None);
        }
        if let Some(err) = self.open_error.take() {
            self.finished = true;
            return Err(err);
        }
        let path = self.path.clone();
        let Some(reader) = self.inner.as_mut() else {
            return Ok(None);
        };
        let mut buf: Vec<u8> = Vec::new();
        let read = match reader.read_until(b'\n', &mut buf) {
            Ok(read) => read,
            Err(source) => {
                self.finished = true;
                return Err(io_error(&path, source));
            }
        };
        if read == 0 {
            self.finished = true;
            return Ok(None);
        }
        let start = self.offset;
        self.offset += read;
        self.no += 1;
        let mut end = buf.len();
        if end > 0 && buf[end - 1] == b'\n' {
            end -= 1;
        }
        if end > 0 && buf[end - 1] == b'\r' {
            end -= 1;
        }
        buf.truncate(end);
        Ok(Some((buf, start, self.no)))
    }
}

// ---------------------------------------------------------------------------
// 写侧辅助
// ---------------------------------------------------------------------------

/// 一行 canonical 字节（唯一序列化器在 L1 `crate::schema::value::canonical_json`）。
fn canonical_line<T: Serialize>(value: &T) -> Result<String, Error> {
    let json = serde_json::to_value(value).map_err(|err| {
        Error::Schema(crate::schema::error::Error(format!(
            "eventlog: 序列化失败：{err}"
        )))
    })?;
    canonical_json(&json).map_err(Error::Schema)
}

/// 坏行面（带 `byte_offset`）。
fn corrupt(path: &Path, line: u64, byte_offset: usize, why: Why) -> Error {
    Error::EventLogCorrupt {
        path: path.to_path_buf(),
        line,
        byte_offset,
        why,
    }
}

/// IO 失败面：走 L1 的 `crate::schema::fsio::Error::Io`，再由 crate 根的 `Error::Fs` 出面。
fn io_error(path: &Path, source: std::io::Error) -> Error {
    Error::Fs(crate::schema::fsio::Error::Io {
        path: path.to_path_buf(),
        source,
    })
}
