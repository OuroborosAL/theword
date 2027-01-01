//! 状态唯一写入口（写口三之一）。
//!
//! 写口五步固定序（规格 §3 `state.rs` 的 `write_entry` 签名块逐字实现）：
//! ① 由 value 形状派生 etype（四值闭集；形状不在闭集内 → `Err(Error::Schema(..))`）；
//! ② 构造状态原子（`type="state"`、携带写入者 `who`、`content` =
//!    `canonical_json({"k":key,"v":value})`、`prev` = 上一条状态原子的 aid、
//!    `tags` / `evidence` 空），过 L1 的 `Atom::validate` 自闸；
//! ③ 经共享流件句柄写原子并取回 aid（发号与落盘唯一）；
//! ④ `rev` = 同键旧 `rev` + 1（新键为 1），写入 `entries`，回执 `Entry.last_aid` = 该 aid；
//! ⑤ 状态面 canonical 原子写回 `state.json`（durable）。
//!
//! 收口两条：`who` 只进状态原子的 `who` 字段，**不进** `Entry`（`Entry` 四键面封闭）；
//! 状态面**不实现删除口**（规格 §1.7 口径注 8：源树 `Store.delete` 的墓碑原子不在
//! 总纲的封闭三口内，禁补）。

#![forbid(unsafe_code)]

use core::fmt;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::schema::consts::{SCHEMA_VERSION, Sort, Type};
use crate::schema::model::{Atom, Entry, Snapshot, When};
use crate::schema::port::Ledger;
use crate::schema::tuning::HOURS_PER_DAY;
// 本模块只 `use`，不就地定义。
use crate::schema::value::canonical_json;
use serde_json::{Map, Value};

use crate::store::Error;
use crate::store::atomlog::Stream;

/// 状态面档名：状态仓的唯一落盘件（规格 §1.5 表的 `state.json` 落点）。
const STATE_FILE: &str = "state.json";

/// 引擎提交后写入的活钟条目键。快照顶层 `turn` / `hour` / `tick` 必须跟这条目走，
/// 否则导出与状态原子会一直停在开仓时的冻结钟。
const CLOCK_KEY: &str = "clock";

/// 批量写事务暂存区：所有 `write_entry` 先暂存，待 `commit_batch` 一次性落盘。
struct BatchState {
    /// 暂存的条目视图（键 → 最新条目；`last_aid` 在提交前为 `None`）。
    pending_entries: BTreeMap<String, Entry>,
    /// 暂存的状态原子（保持写入先后序，供提交时按序发号并串接 `prev`）。
    pending_atoms: Vec<(String, Atom)>,
}

/// 状态仓：状态面的唯一持有者与唯一写入口（写口三之一）。
///
/// 字段私有；状态面是 L1 的 [`Snapshot`]（五键：`version` / `turn` / `hour` / `tick` /
/// `entries`），条目是 L1 的 [`Entry`]（四键：`value` / `etype` / `rev` / `last_aid`）。
pub struct Store {
    /// `state.json` 所在目录。
    dir: PathBuf,
    /// 状态面（L1 的 `Snapshot`）。
    state: Snapshot,
    /// 最近一次状态原子的 aid（下一条的 `prev`）。
    last_aid: Option<i64>,
    /// 与 `atomlog::Log` 共享的流件句柄（单文件、单发号计数器）。
    stream: Arc<Stream>,
    /// 可选批量写事务暂存区（`None` 时保持单写即落盘的原有语义）。
    batch: Option<BatchState>,
    /// 只读模式：置位时拒绝 `write_entry` / `commit_batch`（绝不写盘）。
    readonly: bool,
}

/// 状态仓的调试视图：只暴露状态面与上一条 aid，不要求流件句柄实现 `Debug`。
impl fmt::Debug for Store {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Store")
            .field("dir", &self.dir)
            .field("state", &self.state)
            .field("last_aid", &self.last_aid)
            .finish_non_exhaustive()
    }
}

impl Store {
    /// 开状态仓：读回 `state.json`（缺则按 L1 的 [`Snapshot`] 初值新建），原子写回。
    ///
    /// `stream` 与 `atomlog::Log` 是同一个 `Arc`，保证「唯一原子写 + 唯一发号计数器」：
    /// 状态原子经它发号落盘，与流件里的其它原子同号空间、同计数器。
    ///
    /// 规格 §3 `state.rs` 的字段面把共享句柄写作 `Arc<AtomStream>`；按命名纪律
    /// （类型名单词化）与台账回填（`AtomStream` → `Stream`）取单词名 `Stream`，
    /// 落点在 `crate::store::atomlog`（下层模块），本件只 `use` 不另立第二份句柄。
    ///
    /// 读回面是 fail-closed：档存在但解析失败或契约校验不过即
    /// `Err(Error::Schema(..))`（不静默按初值重建，避免吃掉损坏的真相）。
    ///
    /// **`last_aid` 回填（规格 §3 `state.rs` 的字段语义「最近一次状态原子的 aid（下一条的
    /// `prev`）」）**：由本模块的 `resume_last_aid` 从两处取证取大值——① 原子账里
    /// `type="state"` 原子的最大 aid（`Log` 已按流件重建好账户时权威）；② 读回的
    /// `state.json` 里各 `Entry.last_aid` 的最大值（账户为空时——例如本仓测试用裸
    /// `Stream` 开仓——唯一可用来源）。两处都取不到（全新目录）才落 `None`。
    ///
    /// 后果对照：若不回填（恒 `None`），每次 reopen / resume 后的首条状态原子
    /// `prev=None`，状态原子 `prev` 链每经一次重开就断一次——那正是本条要修的缺陷。
    pub fn open(dir: &Path, stream: Arc<Stream>) -> Result<Store, Error> {
        ensure_dir(dir)?;
        let (mut state, created) = read_snapshot(&dir.join(STATE_FILE))?;
        apply_live_clock(&mut state);
        let last_aid = resume_last_aid(&stream, &state);
        let store = Store {
            dir: dir.to_path_buf(),
            state,
            last_aid,
            stream,
            batch: None,
            readonly: false,
        };
        if created {
            store.persist()?;
        }
        Ok(store)
    }

    /// 纯只读打开状态仓（不建目录、不写 `state.json`、不打开写句柄）。
    ///
    /// `state.json` 或目录不存在时返回空初始快照，绝不改动磁盘；
    /// 后续调用 `write_entry` / `commit_batch` 一律返回 `Err(Error::Schema(..))`。
    pub fn open_readonly(dir: &Path) -> Result<Store, Error> {
        let (mut state, _created) = read_snapshot(&dir.join(STATE_FILE))?;
        apply_live_clock(&mut state);
        let stream = Arc::new(Stream::open_readonly_from_dir(dir)?);
        let last_aid = resume_last_aid(&stream, &state);
        Ok(Store {
            dir: dir.to_path_buf(),
            state,
            last_aid,
            stream,
            batch: None,
            readonly: true,
        })
    }

    /// 状态唯一写入口（写口三之一）。
    ///
    /// 五步固定序见模块头注；任何一步失败即 `Err`，失败点之前的改动全部不落
    /// （先验后写：etype 派生与状态原子自闸都在写流件之前）。
    ///
    /// 回执是 [`Entry`]：`value` = 入参值、`etype` = 派生出的四值闭集词面、
    /// `rev` = 同键旧 `rev` + 1（新键为 1）、`last_aid` = 刚落的那条状态原子的 aid
    /// （若当前处于 `begin_batch` 事务内，则暂存且 `last_aid` 为 `None`，待 `commit_batch` 统一落盘回填）。
    pub fn write_entry(&mut self, key: &str, value: &Value, who: &str) -> Result<Entry, Error> {
        if self.readonly {
            return Err(Error::Schema(crate::schema::error::Error(
                "state: store is readonly".to_string(),
            )));
        }
        // ① 由 value 形状派生 etype（四值闭集；形状不在闭集内即 Err）。
        let Some(etype) = etype_of(value) else {
            return Err(Error::Schema(crate::schema::error::Error(
                "state: 值形状不在四值闭集内（scalar / list / bool / map）".to_string(),
            )));
        };
        // ② 构造状态原子并过 L1 的 `Atom::validate` 自闸（fail-closed：不过则零改动零原子）。
        let atom = Atom {
            // 发号由共享流件句柄给：入参 aid 不参与发号（与 `atomlog::Log::append` 同口径）。
            aid: 0,
            kind: Type::State.as_str().to_string(),
            who: who.to_string(),
            when: self.when(),
            r#where: String::new(),
            content: content_of(key, value)?,
            prev: self.last_aid,
            evidence: Vec::new(),
            tags: Vec::new(),
        };
        atom.validate().map_err(Error::Schema)?;
        // 若处于批量写事务内：仅校验并暂存，待 `commit_batch` 一次落盘与 fsync。
        if let Some(batch) = self.batch.as_mut() {
            let rev = batch
                .pending_entries
                .get(key)
                .or_else(|| self.state.entries.get(key))
                .map_or(1, |old| old.rev + 1);
            let entry = Entry {
                value: value.clone(),
                etype: etype.as_str().to_string(),
                rev,
                last_aid: None,
            };
            entry.validate().map_err(Error::Schema)?;
            batch.pending_entries.insert(key.to_string(), entry.clone());
            batch.pending_atoms.push((key.to_string(), atom));
            return Ok(entry);
        }
        // ③ 经共享流件句柄写原子并取回 aid（发号与落盘唯一）。
        let aid = self.stream.append(&atom)?;
        // ④ rev = 同键旧 `rev` + 1（新键为 1）；写入 entries；回执 last_aid = 该 aid。
        let rev = self.state.entries.get(key).map_or(1, |old| old.rev + 1);
        let entry = Entry {
            value: value.clone(),
            etype: etype.as_str().to_string(),
            rev,
            last_aid: Some(aid),
        };
        entry.validate().map_err(Error::Schema)?;
        self.state.entries.insert(key.to_string(), entry.clone());
        self.last_aid = Some(aid);
        if key == CLOCK_KEY {
            apply_live_clock(&mut self.state);
        }
        // ⑤ 状态面 canonical 原子写回 state.json（durable）。
        self.persist()?;
        Ok(entry)
    }

    /// 开启批量写事务（幂等：若已在批次内则保持当前暂存区）。
    pub fn begin_batch(&mut self) {
        if self.batch.is_none() {
            self.batch = Some(BatchState {
                pending_entries: BTreeMap::new(),
                pending_atoms: Vec::new(),
            });
        }
    }

    /// 提交当前批量写事务：按写入序追加所有暂存原子，仅执行 **1 次** `state.json` 原子落盘与 fsync。
    ///
    /// 返回本次提交的写入条数；若未开启批次或暂存为空，返回 `Ok(0)` 且零落盘。
    pub fn commit_batch(&mut self) -> Result<usize, Error> {
        if self.readonly {
            return Err(Error::Schema(crate::schema::error::Error(
                "state: store is readonly".to_string(),
            )));
        }
        let Some(mut batch) = self.batch.take() else {
            return Ok(0);
        };
        let count = batch.pending_atoms.len();
        if count == 0 {
            return Ok(0);
        }
        let mut cur_last = self.last_aid;
        let mut last_aid_by_key: BTreeMap<String, i64> = BTreeMap::new();
        for (key, mut atom) in batch.pending_atoms {
            atom.prev = cur_last;
            let aid = self.stream.append(&atom)?;
            cur_last = Some(aid);
            last_aid_by_key.insert(key, aid);
        }
        for (key, mut entry) in std::mem::take(&mut batch.pending_entries) {
            entry.last_aid = last_aid_by_key.get(&key).copied();
            self.state.entries.insert(key, entry);
        }
        apply_live_clock(&mut self.state);
        self.last_aid = cur_last;
        self.persist()?;
        Ok(count)
    }

    /// 放弃当前批量写事务：丢弃所有未提交暂存（零盘写、零原子追加）。
    pub fn abort_batch(&mut self) {
        self.batch = None;
    }

    /// 从磁盘重读 `state.json` 并回填 `last_aid`（回滚 / 中止把状态面恢复到截断点之后调用）。
    ///
    /// 只读仓拒收。档损坏即 fail-closed，不按初值重建。
    pub fn reload(&mut self) -> Result<(), Error> {
        if self.readonly {
            return Err(Error::Schema(crate::schema::error::Error(
                "state: store is readonly".to_string(),
            )));
        }
        self.batch = None;
        let (mut state, _created) = read_snapshot(&self.dir.join(STATE_FILE))?;
        apply_live_clock(&mut state);
        self.last_aid = resume_last_aid(&self.stream, &state);
        self.state = state;
        Ok(())
    }

    /// 读面（支持批内 read-your-own-writes）：缺键返回 `None`。
    pub fn read(&self, key: &str) -> Option<&Entry> {
        if let Some(batch) = &self.batch
            && let Some(entry) = batch.pending_entries.get(key)
        {
            return Some(entry);
        }
        self.state.entries.get(key)
    }

    /// 按前缀返回所有匹配键（字典序，包含当前批内未提交键）。
    #[must_use]
    pub fn keys_with_prefix(&self, prefix: &str) -> Vec<String> {
        let mut keys: BTreeSet<String> = self
            .state
            .entries
            .keys()
            .filter(|k| k.starts_with(prefix))
            .cloned()
            .collect();
        if let Some(batch) = &self.batch {
            for key in batch.pending_entries.keys() {
                if key.starts_with(prefix) {
                    keys.insert(key.clone());
                }
            }
        }
        keys.into_iter().collect()
    }

    /// 按前缀返回所有匹配 `(key, Entry)`（字典序，包含当前批内未提交覆写）。
    #[must_use]
    pub fn entries_with_prefix(&self, prefix: &str) -> Vec<(String, Entry)> {
        let mut merged: BTreeMap<String, Entry> = self
            .state
            .entries
            .iter()
            .filter(|(k, _)| k.starts_with(prefix))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        if let Some(batch) = &self.batch {
            for (k, v) in &batch.pending_entries {
                if k.starts_with(prefix) {
                    merged.insert(k.clone(), v.clone());
                }
            }
        }
        merged.into_iter().collect()
    }

    /// 状态面只读视图。
    pub fn state(&self) -> &Snapshot {
        &self.state
    }

    /// 钟面只读（`turn` / `hour` / `tick`），供状态原子的 `when` 字段取值。
    ///
    /// 开仓与写入 `entries["clock"]` 后，这三个字段跟活钟条目对齐，不再停在开仓初值。
    pub fn clock(&self) -> (i64, Option<f64>, i64) {
        (self.state.turn, self.state.hour, self.state.tick)
    }

    /// 状态原子的 `when` 面：取状态面的钟；日序若活钟条目给出则一并带上。
    fn when(&self) -> When {
        When {
            turn: self.state.turn,
            hour: self.state.hour,
            tick: self.state.tick,
            day: clock_day_from_entries(&self.state),
        }
    }

    /// 状态面 canonical 原子写回 `state.json`（durable）。
    ///
    /// 字节序只经 L1 的 `canonical_json`（单源，不在本件自写第二份序列化器）；
    /// 写盘只经 `crate::store::fsio::write_text`（世界域唯一落盘薄壳）。
    ///
    /// 本件的公开签名不带 `sink`（规格 §3 `state.rs` 的签名块如此），故簿记面用
    /// L1 的 `Ledger` 本地构造：它只收降级事件（如残 tmp 记账），不外泄、不外传。
    fn persist(&self) -> Result<(), Error> {
        let value = serde_json::to_value(&self.state).map_err(|e| {
            Error::Schema(crate::schema::error::Error(format!(
                "state: 状态面序列化失败：{e}"
            )))
        })?;
        let text = canonical_json(&value).map_err(Error::Schema)?;
        let path = self.dir.join(STATE_FILE);
        let mut sink = Ledger::new();
        // 落盘失败面由 `crate::store::fsio` 薄壳直接出 crate 根的 `Error`（IO 面走 `Error::Fs`），
        // 本件不另立转换。
        crate::store::fsio::write_text(&path, &text, true, &mut sink)?;
        Ok(())
    }
}

/// 回填 `last_aid`（重开 / 恢复后状态原子 `prev` 链的续点）。
///
/// 取两处证据的最大值，任一缺失即跳过：
///
/// 1. **原子账**里最后一条 `type="state"` 原子的 aid——权威来源：`Log` 开册时已按
///    `atoms.jsonl` 重建了共享账户，状态原子与普通原子同账；
/// 2. 读回的 `state.json` 里各 `Entry.last_aid` 的最大值——兜底来源：账户未经
///    `atomlog::Log` 回填时（装配面直接 `Stream::open` 后交给本仓），账是空的。
///
/// 两处都取不到（全新目录、无状态原子、无条目）才返回 `None`：那之后的首条状态原子
/// `prev=None` 是正确语义（链起点）。
fn resume_last_aid(stream: &Arc<Stream>, state: &Snapshot) -> Option<i64> {
    // 账户句柄先落成具名绑定（`Arc<Mutex<_>>` 的临时值若直接进 `lock()`，借用会悬空）。
    let account_handle = stream.account();
    let from_atoms = crate::store::lock(&account_handle)
        .values()
        .filter(|atom| atom.kind == Type::State.as_str())
        .map(|atom| atom.aid)
        .next_back();
    let from_entries = state
        .entries
        .values()
        .filter_map(|entry| entry.last_aid)
        .max();
    match (from_atoms, from_entries) {
        (Some(left), Some(right)) => Some(left.max(right)),
        (Some(only), None) | (None, Some(only)) => Some(only),
        (None, None) => None,
    }
}

/// 由值形状派生条目类型（四值闭集 `scalar` / `list` / `bool` / `map`）。
///
/// 形状判定与 L1 的 `Entry::validate` 同口径（只看顶层形状）；`bool` 最先判
/// （`bool ⊂ number`，先判 number 会把 `true` 误派成 `scalar`）。
///
/// 闭集表不在本件另立：落盘词面取 L1 的 `crate::schema::consts::Sort`
/// （`Sort::as_str()` 与 L1 的 `ENTRY_TYPES` 同源）。
fn etype_of(value: &Value) -> Option<Sort> {
    if value.is_boolean() {
        Some(Sort::Bool)
    } else if value.is_number() || value.is_string() {
        Some(Sort::Scalar)
    } else if value.is_array() {
        Some(Sort::List)
    } else if value.is_object() {
        Some(Sort::Map)
    } else {
        None
    }
}

/// 状态原子的 `content` 面：`canonical_json({"k":key,"v":value})`（键序由 canonical 单源定）。
fn content_of(key: &str, value: &Value) -> Result<String, Error> {
    let mut map = Map::new();
    map.insert("k".to_string(), Value::String(key.to_string()));
    map.insert("v".to_string(), value.clone());
    canonical_json(&Value::Object(map)).map_err(Error::Schema)
}

/// 读回 `state.json`：缺档按 L1 的 [`Snapshot`] 初值新建（返回 `created = true`）；坏档即 `Err`。
fn read_snapshot(path: &Path) -> Result<(Snapshot, bool), Error> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(source) if source.kind() == std::io::ErrorKind::NotFound => {
            return Ok((initial_snapshot(), true));
        }
        Err(source) => return Err(io_error(path, source)),
    };
    let snapshot: Snapshot = serde_json::from_str(&text).map_err(|e| {
        Error::Schema(crate::schema::error::Error(format!(
            "state: state.json 反序列化失败：{e}"
        )))
    })?;
    snapshot.validate().map_err(Error::Schema)?;
    Ok((snapshot, false))
}

/// 若 `entries["clock"]` 给出合法活钟，把快照顶层 `turn` / `hour` / `tick` 对齐过去。
///
/// 形状不合法时保持原快照（开仓与普通写入不因一条坏钟条目整仓失败）；导出面另作
/// fail-closed。日序只留在条目里，快照五键面没有 `day`。
fn apply_live_clock(state: &mut Snapshot) {
    let Some((turn, hour, tick)) = parse_clock_fields(state) else {
        return;
    };
    state.turn = turn;
    state.hour = hour;
    state.tick = tick;
}

/// 从活钟条目读日序；缺席或形状不对即 `None`（不编造 `0`）。
fn clock_day_from_entries(state: &Snapshot) -> Option<u32> {
    let entry = state.entries.get(CLOCK_KEY)?;
    let day = entry.value.get("day")?;
    if day.is_null() {
        return None;
    }
    u32::try_from(day.as_u64()?).ok()
}

/// 解析 `entries["clock"]` 的 `turn` / `hour` / `tick`；缺键或越界即 `None`。
fn parse_clock_fields(state: &Snapshot) -> Option<(i64, Option<f64>, i64)> {
    let entry = state.entries.get(CLOCK_KEY)?;
    let map = entry.value.as_object()?;
    let turn = map.get("turn")?.as_i64()?;
    if turn < 0 {
        return None;
    }
    let hour = match map.get("hour") {
        None | Some(Value::Null) => None,
        Some(value) => {
            let hour = value.as_f64()?;
            if !(0.0..=HOURS_PER_DAY).contains(&hour) {
                return None;
            }
            Some(hour)
        }
    };
    let tick = match map.get("tick") {
        None => 0,
        Some(value) => {
            let tick = value.as_i64()?;
            if tick < 0 {
                return None;
            }
            tick
        }
    };
    Some((turn, hour, tick))
}

/// L1 的 [`Snapshot`] 初值（缺档时新建）：`version` = `SCHEMA_VERSION`、`turn` = 0、
/// `hour` 未知（缺失，不编造 8.0）、`tick` = 0、`entries` 空。
fn initial_snapshot() -> Snapshot {
    Snapshot {
        version: SCHEMA_VERSION,
        turn: 0,
        hour: None,
        tick: 0,
        entries: BTreeMap::new(),
    }
}

/// 建目录（缺则建）：状态面落盘的前置。
fn ensure_dir(dir: &Path) -> Result<(), Error> {
    match std::fs::create_dir_all(dir) {
        Ok(()) => Ok(()),
        Err(source) => Err(io_error(dir, source)),
    }
}

/// IO 失败面：走 L1 的 `crate::schema::fsio::Error::Io`，再由 crate 根的 `Error::Fs` 出面。
fn io_error(path: &Path, source: std::io::Error) -> Error {
    Error::Fs(crate::schema::fsio::Error::Io {
        path: path.to_path_buf(),
        source,
    })
}
