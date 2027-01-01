//! `crate::mech::llmcache` —— LLM 答案缓存：键单源、坏行降级、失败行必重调。
//!
//! 纪律：
//!
//! - **键单源**：键由 `kernel::schema::cache::cache_key(&Parts)` 产出，本模块不自算摘要、
//!   不另写键格式串；`CACHE_VERSION` 只是落盘版本面（键派生式在 L1，改键即改 L1）。
//! - **失败行永不作为 hit 值返回**：命中 `failed` 行必重调；命中 `ok` 行时 `call`
//!   不被调用（0 次出站）。
//! - **坏行走降级、不走硬失败**：`sink.degrade(Kind::LlmCacheCorruptLine, ..)` 并跳过该行，
//!   其余行照常（缓存非真源，宁停语义归流件）。
//! - **本模块不持账本**：`sink` 是显式形参（§1.4 第 3 条），坏行降级经注入的出口。
//! - `open` 期没有 `sink` 形参（签名逐字固定），故坏行先记在待降级表里，**首次
//!   `get_or_call` 时兑现降级**；首行头记录不合形则是**构造期** `Err`。

use std::collections::BTreeMap;
use std::fs::OpenOptions;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use kernel::schema::cache::{Parts, cache_key};
use kernel::schema::consts::{Domain, Model};
use kernel::schema::port::{Ctx, Kind, Loud, Sink};
use kernel::schema::tuning::FAILED_VALUE_CAP;
use serde::{Deserialize, Serialize};

use crate::mech::{Config, Error};

/// 缓存版本号（落盘版本面；键派生式在 L1 `kernel::schema::cache`）。
pub use kernel::schema::tuning::CACHE_VERSION;

/// 落盘生产者名（首行头记录的生产者字段）。
const PRODUCER: &str = "world_mech.llmcache";

// 失败行的值截长（参照实现 `worldsim/llmcache.py:58` 的 `_EXC_VALUE_CAP`）：定义点已迁入

/// 缓存结果面：命中标志 / 值 / 失败标志。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Result {
    /// 值来自缓存（命中 ⇒ `call` 未被调用，0 次出站）。
    pub hit: bool,
    /// 缓存值或重调后的新值。
    pub value: String,
    /// 失败标记（见本类型的待定口径）。
    pub failed: bool,
}

/// 内存索引的一条缓存项（私有）。
#[derive(Clone, Debug)]
struct Entry {
    /// 该行是不是失败行（失败行必重调）。
    failed: bool,
    /// 行值。
    value: String,
}

/// 首行头记录（落盘形制：JSONL 的第一行）。
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Header {
    /// 记录类别（恒为 `header`）。
    rec: String,
    /// 缓存版本号（须等于 [`CACHE_VERSION`]）。
    version: u8,
    /// 生产者名。
    producer: String,
}

/// 数据行（六键闭合；参照实现 `worldsim/llmcache.py:56` 的 `_ROW_KEYS`）。
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Row {
    /// 记录类别（恒为 `entry`）。
    rec: String,
    /// 缓存键（`cache_key` 的 64 位小写 hex）。
    key: String,
    /// 位点标识。
    kind: String,
    /// 行态（`ok` / `failed`）。
    state: String,
    /// 行值。
    value: String,
    /// 落盘时刻（epoch 秒文本）。
    ts: String,
}

/// LLM 答案缓存：磁盘 JSONL（首行头记录 + 数据行）+ 内存 last-wins 索引。
#[derive(Debug)]
pub struct Cache {
    /// 落盘路径。
    path: PathBuf,
    /// 内存索引：键 → 末次条目（last-wins）。
    entries: BTreeMap<String, Entry>,
    /// 待降级的坏行号（`open` 期没有 `sink` 出口，降级在首次 `get_or_call` 兑现）。
    corrupt: Vec<u32>,
}

impl Cache {
    /// 打开（或新建）缓存文件。
    ///
    /// 落盘形制：JSONL，首行头记录 + 数据行；数据行装进内存 last-wins 索引。
    /// 文件不存在或为空 ⇒ 写出首行头记录（缓存非真源，坏行只降级不硬失败）。
    ///
    /// **构造期硬失败**（唯一一条）：首行非 JSON / 头记录不合形 ⇒
    /// `Err(Error::Config { origin, line, why: Config::Syntax { .. } })`
    /// （对照参照实现 `worldsim/llmcache.py:106-112`）。
    pub fn open(path: &Path) -> core::result::Result<Cache, Error> {
        let raw = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(err) => return Err(syntax_error(path, 0, &format!("读缓存失败：{err}"))),
        };
        let mut lines: Vec<&[u8]> = raw.split(|byte| *byte == b'\n').collect();
        // 文件以换行结尾时最后一个元素是空串：不是数据行，去掉。
        if lines.last().is_some_and(|line| line.is_empty()) {
            lines.pop();
        }
        let mut cache = Cache {
            path: path.to_path_buf(),
            entries: BTreeMap::new(),
            corrupt: Vec::new(),
        };
        if lines.is_empty() {
            cache.write_header()?;
            return Ok(cache);
        }
        let head = String::from_utf8_lossy_owned(lines[0].to_vec());
        if !header_is_valid(&head) {
            return Err(syntax_error(path, 1, "首行头记录不合形"));
        }
        for (index, line) in lines.iter().enumerate().skip(1) {
            let line_no = u32::try_from(index + 1).unwrap_or(u32::MAX);
            let text = String::from_utf8_lossy_owned(line.to_vec());
            match parse_row(&text) {
                Some((key, failed, value)) => {
                    cache.entries.insert(key, Entry { failed, value });
                }
                // 坏行：跳过并记账（降级在首次 `get_or_call` 兑现，因为 `open` 没有 sink）。
                None => cache.corrupt.push(line_no),
            }
        }
        Ok(cache)
    }

    /// 取缓存值：命中 `ok` 行直接返回（`call` 不被调用，0 次出站）；未命中或命中 `failed`
    /// 行则调用 `call`。
    ///
    /// 失败语义：
    ///
    /// - `call` 的硬失败经 `Loud` **原样上抛**；同时把该键写成一行 `failed`（失败行
    ///   永不作为 hit 值返回 ⇒ 下次必重调）。
    /// - 坏行走降级出口：`sink.degrade(Kind::LlmCacheCorruptLine, ..)`，跳过该行，其余
    ///   行照常。
    pub fn get_or_call<F>(
        &mut self,
        sink: &mut dyn Sink,
        kind: &str,
        parts: &Parts,
        call: F,
    ) -> core::result::Result<Result, Loud>
    where
        F: FnOnce() -> core::result::Result<String, Loud>,
    {
        self.flush_corrupt(sink);
        // 键单源：L1 的 `cache_key`（占位符闭集，含 reasoning_effort / seed）。
        let key = cache_key(parts).to_hex();
        // let-chains：命中且该行不是失败行 ⇒ 直接返回（`call` 不被调用）。
        if let Some(value) = self.lookup_by_key(&key) {
            return Ok(Result {
                hit: true,
                value,
                failed: false,
            });
        }
        match call() {
            Ok(value) => {
                if let Err(err) = self.record_ok_key(kind, key, &value) {
                    return Err(sink.fail(
                        Kind::LlmCacheCorruptLine,
                        ctx_of(self.path.as_path()),
                        &format!("缓存写入失败：{err}"),
                    ));
                }
                Ok(Result {
                    hit: false,
                    value,
                    failed: false,
                })
            }
            Err(loud) => {
                // 失败行照样落盘（下次必重调）；写失败不掩盖原始硬失败。
                if self.record_failed_key(kind, key, &loud.note).is_err() {
                    sink.degrade(
                        Kind::LlmCacheCorruptLine,
                        ctx_of(self.path.as_path()),
                        "失败行写入失败（缓存不瞒账）",
                    );
                }
                Err(loud)
            }
        }
    }

    /// 只读查询缓存（异步调用前可短锁调用，避免跨 `.await` 持锁）。
    #[must_use]
    pub fn lookup(&self, parts: &Parts) -> Option<String> {
        let key = cache_key(parts).to_hex();
        self.lookup_by_key(&key)
    }

    /// 写入成功行并更新内存索引（与 `get_or_call` 共用同一写路径）。
    pub fn record_ok(
        &mut self,
        kind: &str,
        parts: &Parts,
        value: &str,
    ) -> core::result::Result<(), Error> {
        let key = cache_key(parts).to_hex();
        self.record_ok_key(kind, key, value)
    }

    /// 写入失败行并更新内存索引（失败行永不作为命中值返回，下次必重调）。
    pub fn record_failed(
        &mut self,
        kind: &str,
        parts: &Parts,
        note: &str,
    ) -> core::result::Result<(), Error> {
        let key = cache_key(parts).to_hex();
        self.record_failed_key(kind, key, note)
    }

    /// 取出 `open` 期记录的坏行号（供无 `Sink` 上下文记录日志）。
    pub fn drain_corrupt(&mut self) -> Vec<u32> {
        std::mem::take(&mut self.corrupt)
    }

    /// 按键查询有效命中（排除失败行）。
    fn lookup_by_key(&self, key: &str) -> Option<String> {
        let entry = self.entries.get(key)?;
        if entry.failed {
            None
        } else {
            Some(entry.value.clone())
        }
    }

    /// 落盘成功行的唯一实现。
    fn record_ok_key(
        &mut self,
        kind: &str,
        key: String,
        value: &str,
    ) -> core::result::Result<(), Error> {
        let row = Row {
            rec: String::from("entry"),
            key: key.clone(),
            kind: kind.to_string(),
            state: String::from("ok"),
            value: value.to_string(),
            ts: now_ts(),
        };
        self.append(&row)?;
        self.entries.insert(
            key,
            Entry {
                failed: false,
                value: row.value,
            },
        );
        Ok(())
    }

    /// 落盘失败行的唯一实现。
    fn record_failed_key(
        &mut self,
        kind: &str,
        key: String,
        note: &str,
    ) -> core::result::Result<(), Error> {
        let row = Row {
            rec: String::from("entry"),
            key: key.clone(),
            kind: kind.to_string(),
            state: String::from("failed"),
            value: truncate(note),
            ts: now_ts(),
        };
        self.append(&row)?;
        self.entries.insert(
            key,
            Entry {
                failed: true,
                value: row.value,
            },
        );
        Ok(())
    }

    /// 把待降级的坏行兑现成降级记录（首次 `get_or_call` 时一次兑现）。
    fn flush_corrupt(&mut self, sink: &mut dyn Sink) {
        if self.corrupt.is_empty() {
            return;
        }
        // 路径取本地副本：`self.corrupt.drain(..)` 期间不持有 `self` 的借用。
        let path = self.path.clone();
        for line_no in self.corrupt.drain(..) {
            let note = format!("缓存坏行跳过（第 {line_no} 行）");
            sink.degrade(Kind::LlmCacheCorruptLine, ctx_of(&path), &note);
        }
    }

    /// 写出首行头记录（文件为空或新建时）。
    fn write_header(&self) -> core::result::Result<(), Error> {
        let header = Header {
            rec: String::from("header"),
            version: CACHE_VERSION,
            producer: String::from(PRODUCER),
        };
        let text = serde_json::to_string(&header)
            .map_err(|err| syntax_error(&self.path, 0, &format!("头记录序列化失败：{err}")))?;
        let mut file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&self.path)
            .map_err(|err| syntax_error(&self.path, 0, &format!("开缓存失败：{err}")))?;
        file.write_all(text.as_bytes())
            .map_err(|err| syntax_error(&self.path, 0, &format!("写头记录失败：{err}")))?;
        file.write_all(b"\n")
            .map_err(|err| syntax_error(&self.path, 0, &format!("写头记录失败：{err}")))?;
        file.flush()
            .map_err(|err| syntax_error(&self.path, 0, &format!("刷头记录失败：{err}")))?;
        Ok(())
    }

    /// 追加一行（先写后返回）。
    fn append(&self, row: &Row) -> core::result::Result<(), Error> {
        let text = serde_json::to_string(row)
            .map_err(|err| syntax_error(&self.path, 0, &format!("数据行序列化失败：{err}")))?;
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .map_err(|err| syntax_error(&self.path, 0, &format!("开缓存失败：{err}")))?;
        file.write_all(text.as_bytes())
            .map_err(|err| syntax_error(&self.path, 0, &format!("写数据行失败：{err}")))?;
        file.write_all(b"\n")
            .map_err(|err| syntax_error(&self.path, 0, &format!("写数据行失败：{err}")))?;
        file.flush()
            .map_err(|err| syntax_error(&self.path, 0, &format!("刷数据行失败：{err}")))?;
        Ok(())
    }
}

/// 降级 ctx：位点类别 + 推理域 + 运行目录（缓存文件所在路径）。
///
/// 取自由函数而非方法：`flush_corrupt` 要在 `self.corrupt.drain(..)` 期间构造 ctx，
/// 自由函数只借用路径（局部副本），不与 `self` 的可变借用冲突。
fn ctx_of(path: &Path) -> Ctx<'_> {
    Ctx {
        kind: Model::JudgeClassify,
        domain: Domain::Storygen,
        run_dir: Some(path),
    }
}

/// 首行头记录是否合形（`rec` / `version` / `producer` 三项）。
fn header_is_valid(text: &str) -> bool {
    let Ok(header) = serde_json::from_str::<Header>(text) else {
        return false;
    };
    header.rec == "header" && header.version == CACHE_VERSION && !header.producer.is_empty()
}

/// 解析一行数据行；不合形即 `None`（= 坏行，由调用方降级 + 跳过）。
///
/// 键面判据（参照实现 `worldsim/llmcache.py:72-86`）：六键闭合、`rec == "entry"`、
/// `state` 表内、四个文本字段皆 `str`、键非空。
fn parse_row(text: &str) -> Option<(String, bool, String)> {
    let row: Row = serde_json::from_str(text).ok()?;
    if row.rec != "entry" {
        return None;
    }
    if row.state != "ok" && row.state != "failed" {
        return None;
    }
    if row.key.is_empty() || row.kind.is_empty() || row.ts.is_empty() {
        return None;
    }
    let failed = row.state == "failed";
    Some((row.key, failed, row.value))
}

/// 截断到给定字符数（失败行的值截长）。
fn truncate(text: &str) -> String {
    text.chars().take(FAILED_VALUE_CAP).collect()
}

/// 落盘时刻（epoch 秒文本；不引第三方时间库）。
fn now_ts() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|delta| delta.as_secs())
        .unwrap_or(0);
    secs.to_string()
}

/// 构造期配置面错误（首行不合形 / IO 面）。
///
/// 诊断短语不进错误面：§1.2 的 `Error::Config` 载荷只有 `origin` / `line` / `why` 三项，
/// 没有承载短语的字段，故短语只留在调用点的可读性里（参数名带下划线表示不消费）。
fn syntax_error(path: &Path, line: u32, _note: &str) -> Error {
    Error::Config {
        origin: path.to_path_buf(),
        line,
        why: Config::Syntax { line },
    }
}
