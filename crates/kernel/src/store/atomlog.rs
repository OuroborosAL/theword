//! atoms / edges 真源：追加与发号、跨文件事务标记侧车、归档分片、零拷贝读、恢复读、跨文件回退。
//!
//! ## 落盘面（同一目录，同族但分家）
//!
//! - `atoms.jsonl`：原子流件（首行头行 + 数据行）；
//! - `edges.jsonl`：边流件（首行头行 + 数据行）;
//! - `atoms.txn`：跨文件事务标记侧车（一行一事务，**无头行**：行型 [`Row`] 的键面封闭且
//!   `deny_unknown_fields`，头行不可解析）；
//! - `atoms.archive.jsonl` / `edges.archive.jsonl`：归档分片（首行头行 + 归档行）。
//!
//! - [`Row`]：事务标记侧车行（`boundary` + `target_rows`）；
//! - [`Report`]：**回退收敛报告**（`boundary` / `target_rows` / `restored`）；
//! - [`Digest`]：**归档报告**（`archived` / `kept_in_memory`）——同模块第二个 `Report`
//!   按台账取单词名 `Digest`；
//! - [`Stored`]：零拷贝借出的行视图（`&str` 字段借自输入缓冲）。
//!
//! ## 其它口径
//!
//! 失败面只有两条（crate 根）：`Error::AtomLogCorrupt`（坏行面，带 `byte_offset`）、
//! `Error::ArchiveCrossed`（跨归档边界回退）、`Error::Fs`（落盘 IO）、
//! `Error::Schema`（写侧自闸拒收：行形不合 `Atom::validate`、引用的 aid 未在账）。

#![forbid(unsafe_code)]

use core::fmt;
use core::fmt::Write as _;
use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, BufWriter, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};

use crate::schema::consts::{Domain, Model};
use crate::schema::model::{Atom, Edge, When};
use crate::schema::port::{Ctx, Kind, Ledger, Sink};
use crate::schema::tuning::{
    KERNEL_STORE_ATOM_ARCHIVE_DEN, KERNEL_STORE_ATOM_ARCHIVE_NUM, MAX_ATOMS_IN_MEMORY,
};
use crate::schema::value::canonical_json;
use serde::{Deserialize, Serialize};

use crate::store::fsio;
use crate::store::{Error, Why};

// ---------------------------------------------------------------------------
// 局部类型别名
// ---------------------------------------------------------------------------

/// 边的去重键 `(src, dst, rel)`。
type Key = (i64, i64, String);

// ---------------------------------------------------------------------------
// 常量与档名
// ---------------------------------------------------------------------------

/// 归档阈值 = 内存上限 × 3/4 = 150_000。
const ARCHIVE_ATOM_THRESHOLD: usize =
    MAX_ATOMS_IN_MEMORY * KERNEL_STORE_ATOM_ARCHIVE_NUM / KERNEL_STORE_ATOM_ARCHIVE_DEN;

const _: () = assert!(ARCHIVE_ATOM_THRESHOLD < MAX_ATOMS_IN_MEMORY);

/// 原子流件档名。
const ATOMS_NAME: &str = "atoms.jsonl";
/// 边流件档名。
const EDGES_NAME: &str = "edges.jsonl";
/// 跨文件事务标记侧车档名。
const TXN_NAME: &str = "atoms.txn";
/// 原子归档分片档名。
const ATOM_ARCHIVE_NAME: &str = "atoms.archive.jsonl";
/// 边归档分片档名。
const EDGE_ARCHIVE_NAME: &str = "edges.archive.jsonl";
/// 流件头行的生产方标识。
const PRODUCER: &str = "kernel_store.atomlog";
/// 流件头行的 `rec` 值。
const HEADER_REC: &str = "stream";
/// 恢复读坏行记账的 note 串（固定）。
const CORRUPT_NOTE: &str = "store.corrupt_row";
/// 回退标记原子的类型词面（L1 `ATOM_TYPES` 内）。
const MARKER_TYPE: &str = "fact";
/// 回退标记原子的作者词面。
const MARKER_WHO: &str = "system";
/// 回退标记原子的标签。
const MARKER_TAG: &str = "rollback";

// ---------------------------------------------------------------------------
// 类型面
// ---------------------------------------------------------------------------

/// 事务标记侧车行：`atoms.txn` 的 JSONL 一行一事务（§11.4.2）。
///
/// 键面封闭（`deny_unknown_fields`）：多喂一个键即反序列化失败。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Row {
    /// 回退边界：回退后保留到该 aid 为止（0 表示「一条不留」）。
    pub boundary: i64,
    /// 目标行数：事务收敛后原子流件应有的数据行总数（存留行 + 回退标记原子）。
    pub target_rows: u64,
}

/// 回退收敛报告（§11.4.2）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Report {
    /// 回退边界（保留到该 aid 为止）。
    pub boundary: i64,
    /// 目标行数：收敛后原子流件的数据行总数（存留行 + 回退标记原子）。
    pub target_rows: u64,
    /// 实际存留并留在内存面的行数（不含回退标记原子）。
    pub restored: u64,
}

/// 归档报告（§11.4.3）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Digest {
    /// 已移入归档分片的原子数。
    pub archived: u64,
    /// 仍留在内存面的原子数。
    pub kept_in_memory: u64,
}

/// 零拷贝借出的行视图（§11.4.9）：字段是 `&str`，借自输入缓冲。
///
/// 解析面：`serde_json::from_slice::<Stored>(&buf)` —— 字符串字段的指针落在
/// `buf` 的区间内（无转义时 `serde_json` 直接借出，不复制）。
#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Stored<'a> {
    /// 行类（借自输入缓冲）。
    #[serde(borrow)]
    pub ty: &'a str,
    /// 行文本（借自输入缓冲）。
    #[serde(borrow)]
    pub text: &'a str,
}

/// 流件头行（首行）：`rec` / `version` / `producer` / `created` 四键。
///
/// 头行的键面规格未下沉到 L1（`diagnostics` 面按「首行是 JSON 对象且不是合法数据行」
/// 识别头行，不校验键面），故本件按最小实现固定四键并自校验。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Header {
    /// 头行类别（恒为 `stream`）。
    rec: String,
    /// 契约版本（须等于 L1 `SCHEMA_VERSION`）。
    version: i64,
    /// 生产方标识（恒为 `kernel_store.atomlog`）。
    producer: String,
    /// 建档墙钟（ISO-8601 秒级 UTC 串，来自 `crate::store::fsio::now_iso8601`）。
    created: String,
}

impl Header {
    /// 新头行：墙钟取本 crate 唯一墙钟读点。
    fn new(created: String) -> Header {
        Header {
            rec: HEADER_REC.to_string(),
            version: crate::schema::consts::SCHEMA_VERSION,
            producer: PRODUCER.to_string(),
            created,
        }
    }

    /// 头行自校验：四键逐一比对，任一不合即拒收。
    fn validate(&self) -> Result<(), ()> {
        if self.rec != HEADER_REC
            || self.version != crate::schema::consts::SCHEMA_VERSION
            || self.producer != PRODUCER
            || self.created.is_empty()
        {
            return Err(());
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// 共享流件句柄
// ---------------------------------------------------------------------------

/// 共享流件句柄：原子流件的追加句柄 + 唯一发号计数器 + 原子账户 + 降级账本出口。
///
/// `state` 面与 `atomlog::Log` 共享同一个 `Arc<Stream>`，保证「唯一原子写 + 唯一发号
/// 计数器」：状态原子与普通原子同号空间、同计数器、同落盘件。
pub struct Stream {
    /// 落盘目录（`atoms.jsonl` 与同族件同目录）。
    dir: PathBuf,
    /// 原子流件路径。
    path: PathBuf,
    /// 追加串行化闸：保证「取号 → 校验 → 写盘 → 入账 → 推进水位」整体原子。
    append_lock: Mutex<()>,
    /// 追加句柄（原子重写换 inode 后须重开，见 [`Stream::reopen`]；只读模式下为 `None`）。
    file: Mutex<Option<File>>,
    /// 只读模式：置位时拒绝一切写盘与重开。
    readonly: bool,
    /// 发号计数器（下一个 aid，从 1 起）。
    counter: AtomicI64,
    /// 原子账户（`Log` 与 `state` 面共享同一份）。
    account: Arc<Mutex<BTreeMap<i64, Atom>>>,
    /// 降级账本出口（恢复读的坏行记账走这里）。
    ///
    /// 内层 `Box` 不可省：`dyn Sink` 的 `CoerceUnsized` impl 在标准库尚未稳定，直接持
    /// `dyn Sink` 不可构造（与 `crate::store::eventlog` 的出口同一口径）。
    sink: Arc<Mutex<Box<dyn Sink>>>,
}

impl fmt::Debug for Stream {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Stream")
            .field("dir", &self.dir)
            .field("path", &self.path)
            .field("watermark", &self.counter.load(Ordering::SeqCst))
            .field("atoms", &crate::store::lock(&self.account).len())
            .finish_non_exhaustive()
    }
}

impl Stream {
    /// 开共享流件句柄：建目录 → 建原子流件（缺则写头行）→ 打开追加句柄。
    ///
    /// 降级账本出口用 L1 的 [`Ledger`] 本地构造（只收降级事件，不外泄、不外传）；
    /// 需要自备账本的装配面 / 测试面用 [`Stream::open_with_sink`]。
    ///
    /// **水位口径**：本句柄的发号计数器从 1 起，**不**扫流件。若目录里已有原子
    /// 流件，装配面应改用 [`Log::with_stream`]（它按流件内容回填水位）或先经
    /// [`Log::open`] 开册、再用 [`Log::stream`] 取同一个 `Arc<Stream>` 交给 `state` 面
    /// ——否则计数器与流件内容不同源（会有重复 aid，开册时即被 `EidDuplicated` 拦下）。
    ///
    /// 本件**不设目录闸**：闸的作用域是「当前工作目录下的相对片段」；流件目录是
    /// 运行目录（绝对路径，与 `state` 面、`Store::new` 同一口径）。
    pub fn open(dir: &Path) -> Result<Stream, Error> {
        Stream::open_with_sink(dir, Arc::new(Mutex::new(Box::new(Ledger::new()))))
    }

    /// 自带降级账本出口开共享流件句柄。
    pub fn open_with_sink(dir: &Path, sink: Arc<Mutex<Box<dyn Sink>>>) -> Result<Stream, Error> {
        fs::create_dir_all(dir).map_err(|source| io_error(dir, source))?;
        let path = dir.join(ATOMS_NAME);
        if !path.exists() {
            let mut text = canonical_line(&Header::new(fsio::now_iso8601()))?;
            text.push('\n');
            let mut guard = crate::store::lock(&sink);
            fsio::write_text(&path, &text, true, &mut **guard)?;
        }
        let file = OpenOptions::new()
            .append(true)
            .create(true)
            .open(&path)
            .map_err(|source| io_error(&path, source))?;
        Ok(Stream {
            dir: dir.to_path_buf(),
            path,
            append_lock: Mutex::new(()),
            file: Mutex::new(Some(file)),
            readonly: false,
            counter: AtomicI64::new(1),
            account: Arc::new(Mutex::new(BTreeMap::new())),
            sink,
        })
    }

    /// 供只读打开使用：不建目录、不写头行、不打开写句柄。
    pub(crate) fn open_readonly_with_atoms(dir: &Path, atoms: BTreeMap<i64, Atom>) -> Stream {
        let next = atoms
            .keys()
            .next_back()
            .map_or(1, |aid| aid.saturating_add(1));
        Stream {
            dir: dir.to_path_buf(),
            path: dir.join(ATOMS_NAME),
            append_lock: Mutex::new(()),
            file: Mutex::new(None),
            readonly: true,
            counter: AtomicI64::new(next),
            account: Arc::new(Mutex::new(atoms)),
            sink: Arc::new(Mutex::new(Box::new(Ledger::new()))),
        }
    }

    /// 从目录纯只读构造 `Stream`（流件不存在则返回空只读句柄，绝不写盘）。
    pub(crate) fn open_readonly_from_dir(dir: &Path) -> Result<Stream, Error> {
        let atoms_path = dir.join(ATOMS_NAME);
        let atoms = if atoms_path.exists() {
            rebuild_atoms(&atoms_path)?
        } else {
            BTreeMap::new()
        };
        Ok(Stream::open_readonly_with_atoms(dir, atoms))
    }

    /// 追加一个原子：自闸 → canonical_json → 追加写 → 发号推进；返回发到的 aid。
    ///
    /// 入参 `atom.aid` **不参与发号**（发号取本句柄的计数器）；`state` 面的状态原子
    /// 也走这条（发号与落盘唯一）。
    pub fn append(&self, atom: &Atom) -> Result<i64, Error> {
        self.append_inner(atom, false)
    }

    /// durable 面：行写完后 `File::sync_data()`，返回发到的 aid（§11.4.10）。
    pub fn append_durable(&self, atom: &Atom) -> Result<i64, Error> {
        self.append_inner(atom, true)
    }

    /// 追加的内部实现（durable 面只差一次 `sync_data`）；持 `append_lock` 串行化防止重复 `aid`。
    fn append_inner(&self, atom: &Atom, durable: bool) -> Result<i64, Error> {
        if self.readonly {
            return Err(readonly_error("atomlog stream is readonly"));
        }
        let _serial = crate::store::lock(&self.append_lock);
        let aid = self.counter.load(Ordering::SeqCst);
        let Some(next_aid) = aid.checked_add(1) else {
            return Err(Error::Schema(crate::schema::error::Error(
                "atomlog: aid 溢出 i64::MAX".to_string(),
            )));
        };
        let mut row = atom.clone();
        row.aid = aid;
        row.validate().map_err(Error::Schema)?;
        let line = canonical_line(&row)?;
        self.append_line(&line, durable)?;
        crate::store::lock(&self.account).insert(aid, row);
        self.counter.store(next_aid, Ordering::SeqCst);
        Ok(aid)
    }

    /// 追加一行已定序的字节（不含换行；换行由本函数补）。
    ///
    /// `durable` 为真时行写完后 `sync_data()`（内容 durable、不刷元数据）。
    pub fn append_line(&self, line: &str, durable: bool) -> Result<(), Error> {
        if self.readonly {
            return Err(readonly_error("atomlog stream is readonly"));
        }
        let path = self.path.clone();
        let mut handle = crate::store::lock(&self.file);
        let Some(file) = handle.as_mut() else {
            return Err(readonly_error("atomlog stream file handle unavailable"));
        };
        file.write_all(line.as_bytes())
            .map_err(|source| io_error(&path, source))?;
        file.write_all(b"\n")
            .map_err(|source| io_error(&path, source))?;
        file.flush().map_err(|source| io_error(&path, source))?;
        if durable {
            file.sync_data().map_err(|source| io_error(&path, source))?;
        }
        Ok(())
    }

    /// 重开追加句柄：原子重写（`rename` 换 inode）之后必须调用，否则后续追加写进旧件。
    pub fn reopen(&self) -> Result<(), Error> {
        if self.readonly {
            return Err(readonly_error("atomlog stream is readonly"));
        }
        let file = OpenOptions::new()
            .append(true)
            .create(true)
            .open(&self.path)
            .map_err(|source| io_error(&self.path, source))?;
        *crate::store::lock(&self.file) = Some(file);
        Ok(())
    }

    /// 发号水位（下一个 aid）。
    pub fn watermark(&self) -> i64 {
        self.counter.load(Ordering::SeqCst)
    }

    /// 回填发号水位（开册重建镜像后回填；回退收敛后亦回填）。
    pub fn set_watermark(&self, next: i64) {
        self.counter.store(next, Ordering::SeqCst);
    }

    /// 原子账户（与 `Log` 共享同一份）。
    pub fn account(&self) -> Arc<Mutex<BTreeMap<i64, Atom>>> {
        Arc::clone(&self.account)
    }

    /// 降级账本出口（恢复读的坏行记账走这里）。
    pub fn sink(&self) -> Arc<Mutex<Box<dyn Sink>>> {
        Arc::clone(&self.sink)
    }

    /// 落盘目录。
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// 原子流件路径。
    pub fn path(&self) -> &Path {
        &self.path
    }
}

// ---------------------------------------------------------------------------
// atoms / edges 真源
// ---------------------------------------------------------------------------

/// atoms / edges 真源。字段私有：发号与水位只经本件的方法面。
pub struct Log {
    /// 落盘目录（`atoms.jsonl` / `edges.jsonl` / `atoms.txn` 同族）。
    dir: PathBuf,
    /// 内存原子上限；归档阈值由它派生。
    cap: usize,
    /// 发号水位镜像（权威计数在 [`Stream`] 的共享计数器上）。
    next_aid: AtomicI64,
    /// 内存真源镜像（按 aid 升序；与 [`Stream`] 的账户是同一份）。
    atoms: Arc<Mutex<BTreeMap<i64, Atom>>>,
    /// 边表（文件序）。
    edges: Vec<Edge>,
    /// `(src, dst, rel)` 去重键。
    edge_keys: HashSet<Key>,
    /// 共享流件句柄（文件 + 发号计数器 + 账户 + 账本出口）。
    stream: Arc<Stream>,
}

impl fmt::Debug for Log {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Log")
            .field("dir", &self.dir)
            .field("cap", &self.cap)
            .field("next_aid", &self.next_aid.load(Ordering::SeqCst))
            .field("atoms", &crate::store::lock(&self.atoms).len())
            .field("edges", &self.edges.len())
            .finish_non_exhaustive()
    }
}

impl Log {
    /// 开册：建目录 / 写流件头行 / 逐行重建内存镜像与水位；坏行即 `Err`（fail-closed）。
    ///
    /// 重建前先做**事务收敛**：`atoms.txn` 侧车里若留着「起始标记未配收敛标记」的
    /// 事务（写侧中断窗），先把它收敛到目标行数并剔掉悬边，再重建镜像。
    ///
    /// 本件**不设目录闸**（口径见模块头注）：流件目录是运行目录（绝对路径）。
    pub fn open(dir: &Path, cap: usize) -> Result<Log, Error> {
        let stream = Arc::new(Stream::open(dir)?);
        Log::with_stream(cap, stream)
    }

    /// 自带共享流件句柄开册：与 `state` 面共用同一发号计数器与原子账户。
    pub fn with_stream(cap: usize, stream: Arc<Stream>) -> Result<Log, Error> {
        let dir = stream.dir().to_path_buf();
        // 写侧中断窗的收敛点：未配对的事务先收敛。
        converge(stream.as_ref())?;
        // 边流件（缺则建：写头行）。
        let edges_path = dir.join(EDGES_NAME);
        if !edges_path.exists() {
            let mut text = canonical_line(&Header::new(fsio::now_iso8601()))?;
            text.push('\n');
            let sink = stream.sink();
            let mut guard = crate::store::lock(&sink);
            fsio::write_text(&edges_path, &text, true, &mut **guard)?;
        }
        // 重建内存镜像（fail-closed：坏行即 Err）。
        let atoms = rebuild_atoms(stream.path())?;
        let (edges, edge_keys) = rebuild_edges(&edges_path, &atoms)?;
        // 回填共享账户与发号水位。
        {
            // 账户句柄先落成具名绑定：`Arc<Mutex<_>>` 的临时值若在 `lock()` 的那条
            // 语句里直接产生，会随语句结束被析构，借出的守卫即成悬借（E0716）。
            let account_handle = stream.account();
            let mut account = crate::store::lock(&account_handle);
            account.clear();
            for (aid, atom) in &atoms {
                account.insert(*aid, atom.clone());
            }
        }
        let next = atoms.keys().next_back().map_or(1, |aid| aid + 1);
        stream.set_watermark(next);
        Ok(Log {
            dir,
            cap,
            next_aid: AtomicI64::new(next),
            atoms: stream.account(),
            edges,
            edge_keys,
            stream,
        })
    }

    /// 纯只读打开原子与边流件（不 `create_dir_all`、不写头行、不做事务收敛、不打开写句柄）。
    ///
    /// 目录或流件不存在时返回空只读账（`next_aid = 1`），绝不改动磁盘；
    /// 后续任何写操作（`append` / `append_durable` / `archive_old_atoms` / `restore_archive` / `rollback_to_aid`）
    /// 一律返回 `Err(Error::Schema(..))`。
    pub fn open_readonly(dir: &Path) -> Result<Log, Error> {
        let atoms_path = dir.join(ATOMS_NAME);
        let edges_path = dir.join(EDGES_NAME);
        let atoms = if atoms_path.exists() {
            rebuild_atoms(&atoms_path)?
        } else {
            BTreeMap::new()
        };
        let (edges, edge_keys) = if edges_path.exists() {
            rebuild_edges(&edges_path, &atoms)?
        } else {
            (Vec::new(), HashSet::new())
        };
        let next = atoms
            .keys()
            .next_back()
            .map_or(1, |aid| aid.saturating_add(1));
        let stream = Arc::new(Stream::open_readonly_with_atoms(dir, atoms));
        Ok(Log {
            dir: dir.to_path_buf(),
            cap: MAX_ATOMS_IN_MEMORY,
            next_aid: AtomicI64::new(next),
            atoms: stream.account(),
            edges,
            edge_keys,
            stream,
        })
    }

    /// 共享流件句柄（`state` 面经它发号与落盘，保证唯一计数器）。
    pub fn stream(&self) -> Arc<Stream> {
        Arc::clone(&self.stream)
    }

    /// 追加一个原子：自闸 → canonical_json → 追加写 → 发号推进。
    ///
    /// 同步 fn，自己掌握 flush 先后（§4.3：阻塞调用由调用方 `spawn_blocking`）。
    /// 发号取本 log 的共享计数器（入参 `atom.aid` 不参与发号）。
    pub fn append(&mut self, atom: &Atom) -> Result<(), Error> {
        self.append_inner(atom, false).map(|_| ())
    }

    /// 回合边界 durable 面：行写完后 `File::sync_data()`，返回发到的 aid（§11.4.10）。
    pub fn append_durable(&mut self, atom: &Atom) -> Result<u64, Error> {
        self.append_inner(atom, true)
    }

    /// 追加的内部实现（durable 面只差一次 `sync_data`）。
    fn append_inner(&mut self, atom: &Atom, durable: bool) -> Result<u64, Error> {
        let aid = self.stream.watermark();
        // 写侧自闸（规格 §3 `atomlog.rs` 错误面：`Error::Schema` 的拒收理由之一是
        // 「引用的 aid 未在账」）——两条判定缺一不可：
        //
        // ① **数值上界**：引用的 aid 必须小于本次发到的 aid（不能引用未来的号）；
        // ② **在账**：引用的 aid 必须真在这本原子账里（`contains_key`）。只做 ① 会让
        //    悬边（`prev` 指向从未存在的号）与断链（`prev` 指向已不存在的旧号）静默落盘；
        //    归档后这样的行就构成一条「看似合法」的可达路径。
        //
        // `prev` 与每个 `evidence` 逐项同闸。引用已归档的旧原子（不在内存账、但小于内存
        // 面最小 aid 且归档分片存在）按 §11.4.3 的 `crosses_archive` 口径直接
        // `Err(Error::ArchiveCrossed)`——**不**静默 `Ok`（与 `rollback_to_aid` 同口径）。
        if let Some(prev) = atom.prev {
            self.gate_reference(prev, aid, "prev")?;
        }
        for evidence in &atom.evidence {
            self.gate_reference(*evidence, aid, "evidence")?;
        }
        let issued = if durable {
            self.stream.append_durable(atom)?
        } else {
            self.stream.append(atom)?
        };
        self.next_aid.store(issued + 1, Ordering::SeqCst);
        u64::try_from(issued).map_err(|_| {
            Error::Schema(crate::schema::error::Error(format!(
                "atomlog: aid {issued} 越出 u64 范围"
            )))
        })
    }

    /// 引用面的写侧自闸：`atom.prev` 与每个 `atom.evidence` 逐项同闸。
    ///
    /// 判定序（任一不过即 `Err`，零改动）：
    ///
    /// 1. **数值上界**：引用号须小于本次发到的 `aid`（不引用未来的号）→ 不过即
    ///    `Err(Error::Schema)`；
    /// 2. **在账**：引用号须真在本原子账里（`crate::store::lock(&self.atoms).contains_key(..)`，
    ///    与对照面 [`Log::append_edge`] 的端点判定同口径）→ 不过即拒收，不静默落盘；
    /// 3. **跨归档**：不在账但落在已归档的旧原子区间（[`Log::crosses_archive`]）→
    ///    `Err(Error::ArchiveCrossed)`（§11.4.3 口径，与 [`Log::rollback_to_aid`] 同闸）；
    ///    否则是「从未存在的号」→ `Err(Error::Schema)`。
    fn gate_reference(&self, reference: i64, aid: i64, field: &str) -> Result<(), Error> {
        if reference >= aid {
            return Err(Error::Schema(crate::schema::error::Error(format!(
                "atomlog: {field} {reference} 越界（须 < {aid}）"
            ))));
        }
        if crate::store::lock(&self.atoms).contains_key(&reference) {
            return Ok(());
        }
        if reference > 0 && self.crosses_archive(reference) {
            return Err(Error::ArchiveCrossed);
        }
        Err(Error::Schema(crate::schema::error::Error(format!(
            "atomlog: {field} {reference} 不在账（引用的 aid 须已存在）"
        ))))
    }

    /// 追加一条边：两端 aid 须已在账；重复 `(src, dst, rel)` 幂等跳过。
    ///
    /// 幂等跳过**不记账**：`Kind` 闭集（27 变体）里没有「撞键边」变体，按 §1.7 口径注 4
    /// 的精神不新增变体（重复边是写侧幂等，不是降级事件）。
    ///
    /// **可见性（同名降级口径，规格 §3 `lib.rs`）**：本方法名与 crate 根 [`crate::store::Store`] 的
    /// 写口一之边半 `append_edge` 逐字同名，故取 `pub(crate)` —— 外部 crate 写边只经 crate 根
    /// 聚合体的 `append_edge`（同闸：端点须在账、重复边幂等跳过、发号计数器唯一）。
    /// 方法名 / 形参 / 返回类型不变（§4.3「聚合体」行）。
    pub(crate) fn append_edge(&mut self, edge: &Edge) -> Result<(), Error> {
        if self.stream.readonly {
            return Err(readonly_error("atomlog is readonly"));
        }
        edge.validate().map_err(Error::Schema)?;
        {
            let account = crate::store::lock(&self.atoms);
            if !account.contains_key(&edge.src) || !account.contains_key(&edge.dst) {
                return Err(Error::Schema(crate::schema::error::Error(format!(
                    "atomlog: 边端点不在账（src={} dst={}）",
                    edge.src, edge.dst
                ))));
            }
        }
        let key = (edge.src, edge.dst, edge.rel.clone());
        if self.edge_keys.contains(&key) {
            return Ok(());
        }
        let line = canonical_line(edge)?;
        append_line_to(&self.dir.join(EDGES_NAME), &line, false)?;
        self.edges.push(edge.clone());
        self.edge_keys.insert(key);
        Ok(())
    }

    /// 只读边表（文件序；供 `export_material_pack` 等只读导出消费）。
    #[must_use]
    pub fn edges(&self) -> &[Edge] {
        &self.edges
    }

    /// 按 `aid` 读取单个原子（内存只读查询，零盘 IO）。
    #[must_use]
    pub fn get_atom(&self, aid: i64) -> Option<Atom> {
        crate::store::lock(&self.atoms).get(&aid).cloned()
    }

    /// 按起点 `src` 查询全部出边（保持文件序，零盘 IO）。
    #[must_use]
    pub fn edges_from(&self, src: i64) -> Vec<Edge> {
        self.edges
            .iter()
            .filter(|edge| edge.src == src)
            .cloned()
            .collect()
    }

    /// 按终点 `dst` 查询全部入边（保持文件序，零盘 IO）。
    #[must_use]
    pub fn edges_to(&self, dst: i64) -> Vec<Edge> {
        self.edges
            .iter()
            .filter(|edge| edge.dst == dst)
            .cloned()
            .collect()
    }

    /// 零拷贝行迭代：坏行即 `Err`，`byte_offset` 指回原位置（§11.4.9）。
    ///
    /// 严格口 fail-closed：首个坏行即产出 `Err`，迭代随即结束。头行不是数据行（跳过）。
    pub fn iter(&self) -> impl Iterator<Item = Result<Atom, Error>> + '_ {
        let path = self.stream.path().to_path_buf();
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
                        return Some(match parse_atom_row(&line) {
                            Ok(atom) => Ok(atom),
                            Err(why) => {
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
    /// 口径与 `crate::store::diagnostics::scan_run_dir` 同源（同一份判据，两处对齐）：
    ///
    /// - `scanned` = 数据行数（不含头行、含坏行）；
    /// - `corrupt` = 坏行数（JSON 坏 / 非 JSON 对象 / `Atom::validate` 拒收 / aid 回退或重复）；
    /// - `first_bad_byte_offset` = 首个坏行的行首字节偏移；
    /// - 头行 = 首行是 JSON 对象且不是合法数据行（不计 `scanned`）；
    /// - 空流件（零字节）按「缺头行」记一处坏行（偏移 0）。
    ///
    /// 坏行同时经降级账本记一条 `Kind::StoreCorruptRow`（note 串固定
    /// `store.corrupt_row`）。
    pub fn scan_lenient(&self) -> (Vec<Atom>, crate::schema::model::Report) {
        let path = self.stream.path().to_path_buf();
        let mut atoms: Vec<Atom> = Vec::new();
        let mut scanned: u64 = 0;
        let mut corrupt: u64 = 0;
        let mut first_bad: Option<usize> = None;
        let mut last_aid: Option<i64> = None;
        let read_lines = crate::store::stream_lines(&path, |line, offset, no| {
            if no == 1 && is_header_line(line) {
                return true;
            }
            if line.is_empty() {
                return true;
            }
            scanned += 1;
            match parse_atom_row(line) {
                Ok(atom) => {
                    if let Some(prev) = last_aid
                        && atom.aid <= prev
                    {
                        corrupt += 1;
                        if first_bad.is_none() {
                            first_bad = Some(offset);
                        }
                        self.degrade_corrupt();
                    } else {
                        last_aid = Some(atom.aid);
                        atoms.push(atom);
                    }
                }
                // 坏行本身不作为错误出面（宽读口径），只计数 + 记降级账；诊断细节
                // （解析失败原因）不进报告，报告的坏行证据是 `first_bad_byte_offset`。
                Err(_why) => {
                    corrupt += 1;
                    if first_bad.is_none() {
                        first_bad = Some(offset);
                    }
                    self.degrade_corrupt();
                }
            }
            true
        });
        match read_lines {
            Ok(0) => {
                // 空流件：缺头行（`Why::MissingHeader` 口径）。
                corrupt += 1;
                first_bad = Some(0);
                self.degrade_corrupt();
            }
            Ok(_) => {}
            Err(_) => {
                return (
                    atoms,
                    crate::schema::model::Report {
                        scanned: 0,
                        corrupt: 0,
                        first_bad_byte_offset: None,
                    },
                );
            }
        }
        (
            atoms,
            crate::schema::model::Report {
                scanned,
                corrupt,
                first_bad_byte_offset: first_bad,
            },
        )
    }

    /// 回放：自内存真源镜像按 aid 升序产出 aid >= `from_aid` 的行。
    ///
    /// 归档分片里的旧原子按 aid 升序**并入**（§11.4.3「归档后仍能按序读」；验收判据
    /// 「归档后 `replay` 的元素序列与未归档路径逐元素相等」）。这是本件对规格 §3
    /// 「自内存真源镜像」一句的最小扩展，已在模块头注登记口径。
    pub fn replay(&self, from_aid: i64) -> Result<Vec<Atom>, Error> {
        let mut out: Vec<Atom> = crate::store::lock(&self.atoms)
            .values()
            .filter(|atom| atom.aid >= from_aid)
            .cloned()
            .collect();
        let shard = self.dir.join(ATOM_ARCHIVE_NAME);
        if shard.exists() {
            let mut failure: Option<Error> = None;
            crate::store::stream_lines(&shard, |line, offset, no| {
                if no == 1 || line.is_empty() {
                    return true;
                }
                let atom = match parse_atom_row(line) {
                    Ok(atom) => atom,
                    Err(why) => {
                        failure = Some(corrupt(&shard, no, offset, why));
                        return false;
                    }
                };
                if atom.aid >= from_aid {
                    out.push(atom);
                }
                true
            })
            .map_err(|source| io_error(&shard, source))?;
            if let Some(err) = failure {
                return Err(err);
            }
        }
        out.sort_by_key(|atom| atom.aid);
        Ok(out)
    }

    /// 归档：把超出阈值的旧原子移入归档分片，返回归档报告（§11.4.3）。
    ///
    /// 阈值由本 log 的内存上限 `cap` 按 3/4 派生（与模块常量
    /// `ARCHIVE_ATOM_THRESHOLD` 同式）；`keep_last` 是留在内存面的**下限**
    /// （实际留存量不低于阈值）。被归档的原子按 aid 升序写入归档分片；引用了被归档
    /// 原子的边一并归档（避免悬边），恢复时一并并回。
    ///
    /// 主件同步压实（原子重写）：流件里只剩存留行，旧行在归档分片里（重开册时
    /// 内存面仍是存留行，`replay` 则把分片按序并回）。
    pub fn archive_old_atoms(&mut self, keep_last: usize) -> Result<Digest, Error> {
        if self.stream.readonly {
            return Err(readonly_error("atomlog is readonly"));
        }
        let threshold = threshold_of(self.cap);
        let total = crate::store::lock(&self.atoms).len();
        if total <= threshold {
            return Ok(Digest {
                archived: 0,
                kept_in_memory: count_u64(total)?,
            });
        }
        let keep = keep_last.max(threshold);
        let archive_count = total.saturating_sub(keep);
        if archive_count == 0 {
            return Ok(Digest {
                archived: 0,
                kept_in_memory: count_u64(total)?,
            });
        }
        // 最旧的 archive_count 条（aid 升序）。
        let archived_atoms: Vec<Atom> = crate::store::lock(&self.atoms)
            .values()
            .take(archive_count)
            .cloned()
            .collect();
        let archived_ids: HashSet<i64> = archived_atoms.iter().map(|atom| atom.aid).collect();
        // 受影响的边一并归档（保持两端关系不悬空）。
        let mut archived_edges: Vec<Edge> = Vec::new();
        let mut kept_edges: Vec<Edge> = Vec::new();
        for edge in self.edges.drain(..) {
            if archived_ids.contains(&edge.src) || archived_ids.contains(&edge.dst) {
                archived_edges.push(edge);
            } else {
                kept_edges.push(edge);
            }
        }
        // 落盘：归档分片（缺则先写头行）。
        append_shard_rows(&self.dir.join(ATOM_ARCHIVE_NAME), &archived_atoms)?;
        append_shard_rows(&self.dir.join(EDGE_ARCHIVE_NAME), &archived_edges)?;
        // 内存面：剔掉已归档的原子与边。
        {
            let mut account = crate::store::lock(&self.atoms);
            for atom in &archived_atoms {
                account.remove(&atom.aid);
            }
        }
        // 压实主件：流件里只留存留行（归档分片持有旧行；头行原样保留）。
        let survivors: Vec<Atom> = crate::store::lock(&self.atoms).values().cloned().collect();
        self.rewrite_streams(&survivors, &kept_edges)?;
        self.edges = kept_edges;
        self.edge_keys = self
            .edges
            .iter()
            .map(|edge| (edge.src, edge.dst, edge.rel.clone()))
            .collect();
        Ok(Digest {
            archived: count_u64(archived_atoms.len())?,
            kept_in_memory: count_u64(crate::store::lock(&self.atoms).len())?,
        })
    }

    /// 归档后恢复：把归档分片校验并回、持久化重写主流件并更新水位，最后才移除分片（§11.4.3）。
    pub fn restore_archive(&mut self) -> Result<(), Error> {
        if self.stream.readonly {
            return Err(readonly_error("atomlog is readonly"));
        }
        let atom_shard = self.dir.join(ATOM_ARCHIVE_NAME);
        let edge_shard = self.dir.join(EDGE_ARCHIVE_NAME);
        let mut merged_atoms: BTreeMap<i64, Atom> = crate::store::lock(&self.atoms).clone();
        if atom_shard.exists() {
            let mut failure: Option<Error> = None;
            crate::store::stream_lines(&atom_shard, |line, offset, no| {
                if no == 1 || line.is_empty() {
                    return true;
                }
                let atom = match parse_atom_row(line) {
                    Ok(atom) => atom,
                    Err(why) => {
                        failure = Some(corrupt(&atom_shard, no, offset, why));
                        return false;
                    }
                };
                merged_atoms.entry(atom.aid).or_insert(atom);
                true
            })
            .map_err(|source| io_error(&atom_shard, source))?;
            if let Some(err) = failure {
                return Err(err);
            }
        }
        let mut merged_edges: Vec<Edge> = self.edges.clone();
        let mut merged_keys: HashSet<Key> = self.edge_keys.clone();
        if edge_shard.exists() {
            let mut failure: Option<Error> = None;
            crate::store::stream_lines(&edge_shard, |line, offset, no| {
                if no == 1 || line.is_empty() {
                    return true;
                }
                let edge = match parse_edge_row(line) {
                    Ok(edge) => edge,
                    Err(why) => {
                        failure = Some(corrupt(&edge_shard, no, offset, why));
                        return false;
                    }
                };
                if !merged_atoms.contains_key(&edge.src) || !merged_atoms.contains_key(&edge.dst) {
                    failure = Some(corrupt(&edge_shard, no, offset, Why::DanglingEdge));
                    return false;
                }
                let key = (edge.src, edge.dst, edge.rel.clone());
                if merged_keys.insert(key) {
                    merged_edges.push(edge);
                }
                true
            })
            .map_err(|source| io_error(&edge_shard, source))?;
            if let Some(err) = failure {
                return Err(err);
            }
        }
        if atom_shard.exists() || edge_shard.exists() {
            let all_atoms: Vec<Atom> = merged_atoms.values().cloned().collect();
            // 先把合并结果持久化重写回主流件，再删分片（防崩溃/重开丢数据）。
            self.rewrite_streams(&all_atoms, &merged_edges)?;
            let next_aid = merged_atoms
                .keys()
                .next_back()
                .map_or(1, |aid| aid.saturating_add(1));
            {
                let mut account = crate::store::lock(&self.atoms);
                *account = merged_atoms;
            }
            self.edges = merged_edges;
            self.edge_keys = merged_keys;
            self.stream.set_watermark(next_aid);
            self.next_aid.store(next_aid, Ordering::SeqCst);
            if atom_shard.exists() {
                fs::remove_file(&atom_shard).map_err(|source| io_error(&atom_shard, source))?;
            }
            if edge_shard.exists() {
                fs::remove_file(&edge_shard).map_err(|source| io_error(&edge_shard, source))?;
            }
        }
        Ok(())
    }

    /// 跨文件回退：写事务标记 → 原子重写存留行 → 追加回退标记原子 → 收敛标记。
    ///
    /// 四步固定序（§11.4.2）：
    ///
    /// 1. 侧车 `atoms.txn` 追加**起始标记**（`boundary` + `target_rows`）；
    /// 2. 原子重写两件流件（存留行 / 存留边；头行原样保留）；
    /// 3. 追加**回退标记原子**（`type="fact"`、`who="system"`、`tags=["rollback"]`、
    ///    `content="rollback_to_aid(<boundary>)"`、`prev` = 边界）；
    /// 4. 侧车追加**收敛标记**（与起始标记成对：一事务两行）。
    ///
    /// 边界须是现存 aid 或 0；跨归档边界（边界落在已归档的旧原子上）即
    /// `Err(Error::ArchiveCrossed)`，不静默降级。
    ///
    /// 报告口径：`target_rows` = 收敛后原子流件的数据行总数（存留行 + 回退标记原子），
    /// `restored` = 实际存留并留在内存面的行数（不含回退标记原子）。
    pub fn rollback_to_aid(&mut self, aid: i64) -> Result<Report, Error> {
        if self.stream.readonly {
            return Err(readonly_error("atomlog is readonly"));
        }
        // 闸一：跨归档边界（边界落在已归档的旧原子上）即 Err(ArchiveCrossed)，不静默降级。
        // 闸序在「边界是否存在」之前：跨归档边界时边界本就不在内存面（已被归档），
        // 若先查存在性会把它误报成「非现存 aid」。
        if self.crosses_archive(aid) {
            return Err(Error::ArchiveCrossed);
        }
        {
            let account = crate::store::lock(&self.atoms);
            if aid != 0 && !account.contains_key(&aid) {
                return Err(Error::Schema(crate::schema::error::Error(format!(
                    "atomlog: 回退边界 {aid} 非现存 aid 亦非 0"
                ))));
            }
        }
        // 存留行与存留边。
        let survivors: Vec<Atom> = crate::store::lock(&self.atoms)
            .values()
            .filter(|atom| atom.aid <= aid)
            .cloned()
            .collect();
        let keep: HashSet<i64> = survivors.iter().map(|atom| atom.aid).collect();
        let kept_edges: Vec<Edge> = self
            .edges
            .iter()
            .filter(|edge| keep.contains(&edge.src) && keep.contains(&edge.dst))
            .cloned()
            .collect();
        let target_rows = count_u64(survivors.len() + 1)?;
        // 步骤一：写事务标记（侧车）。
        self.append_txn(&Row {
            boundary: aid,
            target_rows,
        })?;
        // 步骤二：原子重写存留行。
        self.rewrite_streams(&survivors, &kept_edges)?;
        // 内存面：剔掉边界之上的原子（回退标记原子随后追加）。
        {
            let mut account = crate::store::lock(&self.atoms);
            account.retain(|aid_of, _| *aid_of <= aid);
        }
        // 步骤三：追加回退标记原子（aid = 边界 + 1）。
        self.stream.set_watermark(aid + 1);
        let marker = rollback_marker(aid);
        self.stream.append(&marker)?;
        self.next_aid.store(aid + 2, Ordering::SeqCst);
        // 步骤四：收敛标记（侧车，与起始标记成对）。
        self.append_txn(&Row {
            boundary: aid,
            target_rows,
        })?;
        // 边面收敛。
        self.edges = kept_edges;
        self.edge_keys = self
            .edges
            .iter()
            .map(|edge| (edge.src, edge.dst, edge.rel.clone()))
            .collect();
        Ok(Report {
            boundary: aid,
            target_rows,
            restored: count_u64(survivors.len())?,
        })
    }

    /// 水位只读面（发号与边数），供聚合体回执 aid。
    pub fn next_aid(&self) -> i64 {
        let live = self.stream.watermark();
        self.next_aid.store(live, Ordering::SeqCst);
        live
    }

    /// 截断到 `keep_through`（含）：只保留 `aid <= keep_through` 的原子与两端都在存留集内的边。
    ///
    /// `keep_through < 1` 表示一条不留。跨归档边界即 `Err(Error::ArchiveCrossed)`。
    /// 与 [`Log::rollback_to_aid`] 不同：本口不追加回退标记原子，供检查点回滚与回合中止把
    /// 流件恢复到截断点当时的字节面。
    pub fn truncate_through_aid(&mut self, keep_through: i64) -> Result<(), Error> {
        if self.stream.readonly {
            return Err(readonly_error("atomlog is readonly"));
        }
        if keep_through >= 1 && self.crosses_archive(keep_through) {
            return Err(Error::ArchiveCrossed);
        }
        let survivors: Vec<Atom> = crate::store::lock(&self.atoms)
            .values()
            .filter(|atom| atom.aid <= keep_through)
            .cloned()
            .collect();
        let keep: HashSet<i64> = survivors.iter().map(|atom| atom.aid).collect();
        let kept_edges: Vec<Edge> = self
            .edges
            .iter()
            .filter(|edge| keep.contains(&edge.src) && keep.contains(&edge.dst))
            .cloned()
            .collect();
        self.rewrite_streams(&survivors, &kept_edges)?;
        {
            let mut account = crate::store::lock(&self.atoms);
            account.retain(|aid, _| *aid <= keep_through);
        }
        let next = keep_through.max(0).saturating_add(1);
        self.stream.set_watermark(next);
        self.next_aid.store(next, Ordering::SeqCst);
        self.edges = kept_edges;
        self.edge_keys = self
            .edges
            .iter()
            .map(|edge| (edge.src, edge.dst, edge.rel.clone()))
            .collect();
        Ok(())
    }

    /// 跨归档边界判定：边界落在已归档的旧原子上即跨界（不静默降级）。
    fn crosses_archive(&self, aid: i64) -> bool {
        if !self.dir.join(ATOM_ARCHIVE_NAME).exists() {
            return false;
        }
        let account = crate::store::lock(&self.atoms);
        match account.keys().next() {
            Some(&min) => aid < min,
            None => true,
        }
    }

    /// 侧车追加一行事务标记（`atoms.txn`：一行一事务，无头行，强制 durable `sync_data`）。
    fn append_txn(&self, row: &Row) -> Result<(), Error> {
        let line = canonical_line(row)?;
        append_line_to(&self.dir.join(TXN_NAME), &line, true)
    }

    /// 原子重写两件流件（头行原样保留；写完须重开追加句柄）。
    fn rewrite_streams(&self, atoms: &[Atom], edges: &[Edge]) -> Result<(), Error> {
        let atoms_path = self.dir.join(ATOMS_NAME);
        let edges_path = self.dir.join(EDGES_NAME);
        let header = read_header_line(&atoms_path)?;
        let edges_header = match read_header_line(&edges_path) {
            Ok(header) => header,
            Err(Error::Fs(crate::schema::fsio::Error::Io { source, .. }))
                if source.kind() == std::io::ErrorKind::NotFound =>
            {
                canonical_line(&Header::new(fsio::now_iso8601()))?
            }
            Err(err) => return Err(err),
        };
        let mut atom_rows: Vec<String> = Vec::with_capacity(atoms.len());
        for atom in atoms {
            atom_rows.push(canonical_line(atom)?);
        }
        let mut edge_rows: Vec<String> = Vec::with_capacity(edges.len());
        for edge in edges {
            edge_rows.push(canonical_line(edge)?);
        }
        let sink = self.stream.sink();
        {
            let mut guard = crate::store::lock(&sink);
            fsio::write_text(
                &atoms_path,
                &render_stream(&header, &atom_rows),
                true,
                &mut **guard,
            )?;
            fsio::write_text(
                &edges_path,
                &render_stream(&edges_header, &edge_rows),
                true,
                &mut **guard,
            )?;
        }
        // 原子重写换了 inode：重开追加句柄。
        self.stream.reopen()
    }

    /// 恢复读的坏行记账：`Kind::StoreCorruptRow`，note 串固定 `store.corrupt_row`。
    fn degrade_corrupt(&self) {
        let sink = self.stream.sink();
        let mut guard = crate::store::lock(&sink);
        guard.degrade(Kind::StoreCorruptRow, self.ctx(), CORRUPT_NOTE);
    }

    /// 降级记账用的 ctx（`port::Ctx` 的 `kind` 面是 LLM 调用面，规格未给文件系统事件
    /// 专用的 kind 变体，故取占位值并登记待定口径；与 `crate::store::fsio` 的残 tmp 记账同口径）。
    fn ctx(&self) -> Ctx<'_> {
        Ctx {
            kind: Model::JudgeClassify,
            domain: Domain::Storygen,
            run_dir: Some(self.dir.as_path()),
        }
    }
}

// ---------------------------------------------------------------------------
// 侧车收敛（写侧中断窗）
// ---------------------------------------------------------------------------

/// 事务标记侧车的收敛：未配对的事务（起始标记已写、收敛标记未写）即写侧中断窗。
///
/// 侧车「一行一事务」按**成对**口径记：起始标记 + 收敛标记两行一个事务；
/// 行数为奇数 ⇒ 最后一个事务未收敛 ⇒ 立即收敛（重写存留行 + 剔悬边 + 补收敛标记）。
fn converge(stream: &Stream) -> Result<(), Error> {
    let txn_path = stream.dir().join(TXN_NAME);
    let mut row_count: usize = 0;
    let mut last_row: Option<Row> = None;
    let mut failure: Option<Error> = None;
    let read_lines = crate::store::stream_lines(&txn_path, |line, offset, no| {
        if line.is_empty() {
            return true;
        }
        let row: Row = match serde_json::from_slice(line) {
            Ok(row) => row,
            Err(err) => {
                failure = Some(corrupt(
                    &txn_path,
                    no,
                    offset,
                    classify_row_error(line, &err),
                ));
                return false;
            }
        };
        row_count += 1;
        last_row = Some(row);
        true
    });
    if read_lines.is_err() {
        // 缺侧车不是失败面（没有未收敛的事务）。
        return Ok(());
    }
    if let Some(err) = failure {
        return Err(err);
    }
    if row_count.is_multiple_of(2) {
        return Ok(());
    }
    let Some(marker) = last_row else {
        return Ok(());
    };
    converge_transaction(stream, &marker)
}

/// 收敛一个未完成的事务：重写存留行 + 剔悬边 + 补回退标记原子 + 补收敛标记。
fn converge_transaction(stream: &Stream, marker: &Row) -> Result<(), Error> {
    let atoms_path = stream.dir().join(ATOMS_NAME);
    let edges_path = stream.dir().join(EDGES_NAME);
    let txn_path = stream.dir().join(TXN_NAME);
    let mut header_opt: Option<String> = None;
    // 存留行：aid <= boundary 的行（文件序即 aid 升序）。
    let mut survivors: Vec<Atom> = Vec::new();
    let mut failure: Option<Error> = None;
    crate::store::stream_lines(&atoms_path, |line, offset, no| {
        if no == 1 {
            match String::from_utf8(line.to_vec()) {
                Ok(text) => header_opt = Some(text),
                Err(_) => {
                    failure = Some(corrupt(&atoms_path, 1, 0, Why::NotJson));
                    return false;
                }
            }
            return true;
        }
        if line.is_empty() {
            return true;
        }
        let atom = match parse_atom_row(line) {
            Ok(atom) => atom,
            Err(why) => {
                failure = Some(corrupt(&atoms_path, no, offset, why));
                return false;
            }
        };
        if atom.aid <= marker.boundary {
            survivors.push(atom);
        }
        true
    })
    .map_err(|source| io_error(&atoms_path, source))?;
    if let Some(err) = failure {
        return Err(err);
    }
    let Some(header) = header_opt else {
        return Err(corrupt(&atoms_path, 1, 0, Why::MissingHeader));
    };
    // 存留边：两端都在存留集合里（悬边即剔，不留悬边）。
    let keep: HashSet<i64> = survivors.iter().map(|atom| atom.aid).collect();
    let mut kept_edges: Vec<Edge> = Vec::new();
    let mut edge_header_opt: Option<String> = None;
    let mut edge_failure: Option<Error> = None;
    let edges_result = crate::store::stream_lines(&edges_path, |line, offset, no| {
        if no == 1 {
            match String::from_utf8(line.to_vec()) {
                Ok(text) => edge_header_opt = Some(text),
                Err(_) => {
                    edge_failure = Some(corrupt(&edges_path, 1, 0, Why::NotJson));
                    return false;
                }
            }
            return true;
        }
        if line.is_empty() {
            return true;
        }
        let edge: Edge = match serde_json::from_slice(line) {
            Ok(edge) => edge,
            Err(err) => {
                edge_failure = Some(corrupt(
                    &edges_path,
                    no,
                    offset,
                    classify_row_error(line, &err),
                ));
                return false;
            }
        };
        if keep.contains(&edge.src) && keep.contains(&edge.dst) {
            kept_edges.push(edge);
        }
        true
    });
    let edges_header = match edges_result {
        Ok(_) => {
            if let Some(err) = edge_failure {
                return Err(err);
            }
            let Some(h) = edge_header_opt else {
                return Err(corrupt(&edges_path, 1, 0, Why::MissingHeader));
            };
            h
        }
        Err(_) => canonical_line(&Header::new(fsio::now_iso8601()))?,
    };
    // 写流件：头行 + 存留行 + 回退标记原子（aid = 边界 + 1）。
    let mut atom_rows: Vec<String> = Vec::with_capacity(survivors.len() + 1);
    for atom in &survivors {
        atom_rows.push(canonical_line(atom)?);
    }
    atom_rows.push(canonical_line(&rollback_marker(marker.boundary))?);
    let mut edge_rows: Vec<String> = Vec::with_capacity(kept_edges.len());
    for edge in &kept_edges {
        edge_rows.push(canonical_line(edge)?);
    }
    {
        let sink = stream.sink();
        let mut guard = crate::store::lock(&sink);
        fsio::write_text(
            &atoms_path,
            &render_stream(&header, &atom_rows),
            true,
            &mut **guard,
        )?;
        fsio::write_text(
            &edges_path,
            &render_stream(&edges_header, &edge_rows),
            true,
            &mut **guard,
        )?;
    }
    stream.reopen()?;
    // 侧车补收敛标记（起始标记 + 收敛标记成对，强制 durable `sync_data`）。
    let line = canonical_line(marker)?;
    append_line_to(&txn_path, &line, true)?;
    // 发号水位：回退标记原子的 aid = 边界 + 1。
    stream.set_watermark(marker.boundary + 2);
    Ok(())
}

// ---------------------------------------------------------------------------
// 读侧辅助
// ---------------------------------------------------------------------------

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
    /// 开读面（开档失败不当场失败，第一次取行时以 `Err` 出面）。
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

/// 解析一行原子：坏行给成因闭集。
fn parse_atom_row(line: &[u8]) -> Result<Atom, Why> {
    let atom: Atom = match serde_json::from_slice(line) {
        Ok(atom) => atom,
        Err(err) => return Err(classify_row_error(line, &err)),
    };
    if atom.validate().is_err() {
        return Err(Why::HeaderRejected);
    }
    Ok(atom)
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
    parse_atom_row(line).is_err()
}

/// 解析并校验一行边（归档恢复与流件重建共用）。
fn parse_edge_row(line: &[u8]) -> Result<Edge, Why> {
    let edge: Edge = match serde_json::from_slice(line) {
        Ok(edge) => edge,
        Err(err) => return Err(classify_row_error(line, &err)),
    };
    if edge.validate().is_err() {
        return Err(Why::HeaderRejected);
    }
    Ok(edge)
}

/// 读流件首行头行文本（只读第一行，不载入整文件；严格 UTF-8 解码）。
fn read_header_line(path: &Path) -> Result<String, Error> {
    let file = File::open(path).map_err(|source| io_error(path, source))?;
    let mut reader = BufReader::new(file);
    let mut buf: Vec<u8> = Vec::new();
    let read = reader
        .read_until(b'\n', &mut buf)
        .map_err(|source| io_error(path, source))?;
    if read == 0 {
        return Err(corrupt(path, 1, 0, Why::MissingHeader));
    }
    let line = buf.strip_suffix(b"\n").unwrap_or(&buf);
    let line = line.strip_suffix(b"\r").unwrap_or(line);
    String::from_utf8(line.to_vec()).map_err(|_| corrupt(path, 1, 0, Why::NotJson))
}

/// 重建内存镜像（原子面）：流式逐行重建、aid 严格递增；坏行即 `Err`（fail-closed）。
fn rebuild_atoms(path: &Path) -> Result<BTreeMap<i64, Atom>, Error> {
    let mut out: BTreeMap<i64, Atom> = BTreeMap::new();
    let mut last: i64 = 0;
    let mut seen_header = false;
    let mut failure: Option<Error> = None;
    crate::store::stream_lines(path, |line, offset, no| {
        if !seen_header {
            seen_header = true;
            if let Err(why) = parse_header(line) {
                failure = Some(corrupt(path, no, offset, why));
                return false;
            }
            return true;
        }
        if line.is_empty() {
            return true;
        }
        let atom = match parse_atom_row(line) {
            Ok(atom) => atom,
            Err(why) => {
                failure = Some(corrupt(path, no, offset, why));
                return false;
            }
        };
        if atom.aid <= last {
            let why = if atom.aid == last && last > 0 {
                Why::EidDuplicated
            } else {
                Why::EidRegressed
            };
            failure = Some(corrupt(path, no, offset, why));
            return false;
        }
        last = atom.aid;
        out.insert(atom.aid, atom);
        true
    })
    .map_err(|source| io_error(path, source))?;
    if let Some(err) = failure {
        return Err(err);
    }
    if !seen_header {
        return Err(corrupt(path, 1, 0, Why::MissingHeader));
    }
    Ok(out)
}

/// 重建边面：流式逐行重建、两端须已在账（悬边即坏行）；边撞键即坏行。
fn rebuild_edges(
    path: &Path,
    atoms: &BTreeMap<i64, Atom>,
) -> Result<(Vec<Edge>, HashSet<Key>), Error> {
    let mut edges: Vec<Edge> = Vec::new();
    let mut keys: HashSet<Key> = HashSet::new();
    let mut seen_header = false;
    let mut failure: Option<Error> = None;
    crate::store::stream_lines(path, |line, offset, no| {
        if !seen_header {
            seen_header = true;
            if let Err(why) = parse_header(line) {
                failure = Some(corrupt(path, no, offset, why));
                return false;
            }
            return true;
        }
        if line.is_empty() {
            return true;
        }
        let edge = match parse_edge_row(line) {
            Ok(edge) => edge,
            Err(why) => {
                failure = Some(corrupt(path, no, offset, why));
                return false;
            }
        };
        if !atoms.contains_key(&edge.src) || !atoms.contains_key(&edge.dst) {
            failure = Some(corrupt(path, no, offset, Why::DanglingEdge));
            return false;
        }
        let key = (edge.src, edge.dst, edge.rel.clone());
        if !keys.insert(key) {
            failure = Some(corrupt(path, no, offset, Why::EidDuplicated));
            return false;
        }
        edges.push(edge);
        true
    })
    .map_err(|source| io_error(path, source))?;
    if let Some(err) = failure {
        return Err(err);
    }
    if !seen_header {
        return Err(corrupt(path, 1, 0, Why::MissingHeader));
    }
    Ok((edges, keys))
}

/// 解析并校验头行。
fn parse_header(line: &[u8]) -> Result<Header, Why> {
    let value: serde_json::Value = serde_json::from_slice(line).map_err(|_| Why::NotJson)?;
    if !value.is_object() {
        return Err(Why::NotObject);
    }
    let header: Header = serde_json::from_value(value).map_err(|_| Why::HeaderRejected)?;
    header.validate().map_err(|_| Why::HeaderRejected)?;
    Ok(header)
}

// ---------------------------------------------------------------------------
// 写侧辅助
// ---------------------------------------------------------------------------

/// 一行 canonical 字节（唯一序列化器在 L1 `crate::schema::value::canonical_json`）。
fn canonical_line<T: Serialize>(value: &T) -> Result<String, Error> {
    let json = serde_json::to_value(value).map_err(|err| {
        Error::Schema(crate::schema::error::Error(format!(
            "atomlog: 序列化失败：{err}"
        )))
    })?;
    canonical_json(&json).map_err(Error::Schema)
}

/// 渲染流件文本：头行 + 数据行（逐行一行）。
fn render_stream(header: &str, rows: &[String]) -> String {
    let mut out = String::with_capacity(64);
    out.push_str(header);
    out.push('\n');
    for row in rows {
        out.push_str(row);
        out.push('\n');
    }
    out
}

/// 追加一行到某个档（缺则建；不写头行——调用方按需先写头行）。
fn append_line_to(path: &Path, line: &str, durable: bool) -> Result<(), Error> {
    let mut file = OpenOptions::new()
        .append(true)
        .create(true)
        .open(path)
        .map_err(|source| io_error(path, source))?;
    file.write_all(line.as_bytes())
        .map_err(|source| io_error(path, source))?;
    file.write_all(b"\n")
        .map_err(|source| io_error(path, source))?;
    file.flush().map_err(|source| io_error(path, source))?;
    if durable {
        file.sync_data().map_err(|source| io_error(path, source))?;
    }
    Ok(())
}

/// 归档分片追加（缺则先写头行；单句柄 `BufWriter` 批量写入并 `sync_data` 一次）。
fn append_shard_rows<T: Serialize>(path: &Path, rows: &[T]) -> Result<(), Error> {
    if !path.exists() {
        let mut text = canonical_line(&Header::new(fsio::now_iso8601()))?;
        text.push('\n');
        let mut sink = Ledger::new();
        fsio::write_text(path, &text, true, &mut sink)?;
    }
    if rows.is_empty() {
        return Ok(());
    }
    let file = OpenOptions::new()
        .append(true)
        .create(true)
        .open(path)
        .map_err(|source| io_error(path, source))?;
    let mut writer = BufWriter::new(file);
    for row in rows {
        let line = canonical_line(row)?;
        writer
            .write_all(line.as_bytes())
            .map_err(|source| io_error(path, source))?;
        writer
            .write_all(b"\n")
            .map_err(|source| io_error(path, source))?;
    }
    writer.flush().map_err(|source| io_error(path, source))?;
    let file = writer
        .into_inner()
        .map_err(|err| io_error(path, err.into_error()))?;
    file.sync_data().map_err(|source| io_error(path, source))?;
    Ok(())
}

/// 回退标记原子：`type="fact"`、`who="system"`、`tags=["rollback"]`、
/// `content="rollback_to_aid(<boundary>)"`、`prev` = 边界（边界为 0 时无 prev）。
///
/// 它的 aid 恒为 `boundary + 1`（回退后发号从边界 + 1 起），故收敛后流件的行数
/// 恒为「存留行数 + 1」。
fn rollback_marker(boundary: i64) -> Atom {
    let mut content = String::with_capacity(24);
    let _ = write!(content, "rollback_to_aid({boundary})");
    Atom {
        aid: boundary + 1,
        kind: MARKER_TYPE.to_string(),
        who: MARKER_WHO.to_string(),
        when: When {
            turn: 0,
            hour: None,
            tick: 0,
            day: None,
        },
        r#where: String::new(),
        content,
        prev: if boundary > 0 { Some(boundary) } else { None },
        evidence: Vec::new(),
        tags: vec![MARKER_TAG.to_string()],
    }
}

/// 实例归档阈值：与模块常量 [`ARCHIVE_ATOM_THRESHOLD`] 同式（内存上限 × 3/4）。
fn threshold_of(cap: usize) -> usize {
    cap * KERNEL_STORE_ATOM_ARCHIVE_NUM / KERNEL_STORE_ATOM_ARCHIVE_DEN
}

/// 行数转 `u64`（禁 `as` 截断）。
fn count_u64(count: usize) -> Result<u64, Error> {
    u64::try_from(count).map_err(|_| {
        Error::Schema(crate::schema::error::Error(
            "atomlog: 行数越出 u64 范围".to_string(),
        ))
    })
}

/// 坏行面（带 `byte_offset`）。
fn corrupt(path: &Path, line: u64, byte_offset: usize, why: Why) -> Error {
    Error::AtomLogCorrupt {
        path: path.to_path_buf(),
        line,
        byte_offset,
        why,
    }
}

/// 只读模式拒写错误。
fn readonly_error(msg: &str) -> Error {
    Error::Schema(crate::schema::error::Error(msg.to_string()))
}

/// IO 失败面：走 L1 的 `crate::schema::fsio::Error::Io`，再由 crate 根的 `Error::Fs` 出面。
fn io_error(path: &Path, source: std::io::Error) -> Error {
    Error::Fs(crate::schema::fsio::Error::Io {
        path: path.to_path_buf(),
        source,
    })
}
