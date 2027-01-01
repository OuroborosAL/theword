//! 只读视图适配层：素材包 → 叙事侧唯一可读的世界视图。
//!
//! 依赖面：`kernel::schema::{material_pack, frame, model, consts}` 与 `serde_json` —— **零 crate 内
//! 同胞依赖**（本件不 `use crate::adapter::…` 任何模块；`00-实施总纲.md:461`）。
//!
//! 只读性三条硬判据（`11-验收判据.md:168`、`:593`）：① 字段全私有、只给 `&self` 访问器；
//! ② 不实现可变容器 trait、无可变访问器；③ 公开签名里没有可变形参（本件任何 `fn` 都没有）。
//!
//! 九条禁止项（`05-涌现叙事与小说构造.md:95-107`）：P-1 只读不写（本件只用 `std::fs::File` 与
//! `std::io::Read`，无任何写 API；mock 世界的写函数在测试夹具里）；P-2 只读 `Event.cause_eid`，
//! 不由叙事侧推断因果；P-3 只读 `is_major`，本件无写口；P-4 帧通道用 `Only<Frame>` newtype 隔离；
//! P-5 债务人与说话人分开（本件的 `who` 只取事件参与者）；P-6 二十二个字段是 struct 字段（缺字段
//! 编译不过，无动态属性兜底）；P-7 截断双写（`Index.truncated` + 读面降级报告，账由持 sink 的调用方
//! 记）；P-8 一律 `when.turn`；P-9 不从解构链 import 五相件（本件零 `narrative_primitives` 依赖）。
//!
//! - **叙事面字段的来源**：素材包的十二键顶层里没有 `setting` / `tension` / `economy` /
//!   `known_places` / `relations` / `relation_edges` / `crowd_flavor` / `af_world` 八个键，故本件从
//!   素材包的状态条目面（`world_state.entries`）按**固定条目键**取：`af_world` / `economy` /
//!   `relations` / `crowd_flavor` / `state_frame`；`setting` 由 `af_world` 派生（`world_class`
//!   的 `type` / `era` + 规则条数 + 链节数），`tension` 由事件面派生（最近一条重大或死亡/发现类
//!   事件），`known_places` 由事件的 `where` 去重派生，`relation_edges` 由边面派生（只收
//!   `about` / `part_of` 两类关系）。条目键名待总纲补齐后对齐（`05-涌现叙事与小说构造.md:81-87`
//!   只固定了二十二个字段名，未固定来源键）。
//! - **`turn` / `tick` 越界**：视图面是 `u32`、落盘行是 `i64`；越出 `u32` 可表示范围时本件返回
//!   [`Error::MissingKey`]（键名给出钟键）——规格的六个变体里没有「数值越界」专属变体，
//!   本件不新立变体（禁 `Other(String)`），取语义最接近者并在此登记。
//! - **`applied` 面**：落盘槽的 `applied` 是角色行面；本件按「因果源事件的参与者」填充（只读
//!   `cause_eid`，无因果时是空面），不推断因果（P-2）。

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::num::NonZeroU32;
use std::path::Path;
use std::sync::Arc;

use kernel::schema::consts::{Axis, Bond, SCHEMA_VERSION};
use kernel::schema::frame::{Frame, Only};
use kernel::schema::material_pack;
use kernel::schema::material_pack::{
    Index, Kind as Stream, Outcome, Pack, Report, Row, Slot as PackSlot,
};
use kernel::schema::model::{Atom, Digest, Edge, Entry, Event, When};
use serde_json::Value;

/// 借用投影形态的回合槽：一拍事件在叙事侧的只读投影。
#[derive(Clone, Debug, PartialEq)]
pub struct Slot<'a> {
    /// 回合号（取自 `when.turn`；永不用 `round` 键 —— P-8）。
    pub turn: i64,
    /// 钟点（取自 `when.hour`）。
    pub hour: Option<f64>,
    /// 说话人：同一说话人共享同一份分配（⇒ `Arc::ptr_eq` 成立）。
    pub who: Arc<str>,
    /// 事件类（读侧串，取自事件面）。
    pub kind: String,
    /// 事件文本：未拼前缀时是借用形态。
    pub text: Cow<'a, str>,
    /// 事件号。
    pub eid: i64,
}

/// 装载输入：四个字段恰如规格。
///
/// `pack` 是素材包档路径；`events_path` 是事件流档路径（JSONL，每行一个十一键事件行），给出时
/// 覆盖素材包内的事件面；`per_turn` 是每回合槽上限（`None` = 不截断，`Some(0)` 不可构造）；
/// `strict` 是严格模式开关（`true` ⇒ 坏行即失败；`false` ⇒ 坏行降级后继续）。
#[derive(Clone, Copy, Debug)]
pub struct Input<'a> {
    /// 素材包档路径（缺省 ⇒ 无素材包）。
    pub pack: Option<&'a Path>,
    /// 事件流档路径（缺省 ⇒ 用素材包内的事件面）。
    pub events_path: Option<&'a Path>,
    /// 每回合槽上限（`None` = 不截断）。
    pub per_turn: Option<NonZeroU32>,
    /// 严格模式：`true` ⇒ 坏行即 `Err`；`false` ⇒ 坏行降级后继续。
    pub strict: bool,
}

impl Default for Input<'_> {
    /// 缺省行为：不截断、不严格、无档路径。
    fn default() -> Self {
        Self {
            pack: None,
            events_path: None,
            per_turn: None,
            strict: false,
        }
    }
}

/// 素材包形状问题：可分类计数，不必解析消息文本。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Defect {
    /// 越集键（档里有、契约里没有）。
    ExtraKey(&'static str),
    /// 缺键（契约里有、档里没有）。
    MissingKey(&'static str),
    /// 越集值（行号 + 越集的串）。
    KindOutOfSet {
        /// 行号（事件行序号）。
        row: usize,
        /// 越集的串。
        value: String,
    },
}

/// 适配层失败面：六个变体，与降级 kind 一一对应
/// （`MissingKey` / `UnknownKey` / `KindOutOfSet` 对应 `Kind::AdapterMissingKey` /
/// `AdapterUnknownKey` / `AdapterKindOutOfSet`）。
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// 坏行：JSON 解析失败（行号从 1 起；`0` 表示读流本身失败，无行号）。
    #[error("bad json at line {line}")]
    BadJson {
        /// 坏行行号。
        line: u64,
    },
    /// 契约版本漂移。
    #[error("version mismatch: found={found}, want={want}")]
    VersionMismatch {
        /// 收到的版本号。
        found: i64,
        /// 期望的版本号。
        want: i64,
    },
    /// 契约面校验失败（L1 素材包闸）。
    #[error(transparent)]
    Schema(#[from] material_pack::Error),
    /// 缺键（契约键缺失或视图字段取不到）。
    #[error("missing key: {key}")]
    MissingKey {
        /// 缺失的键名。
        key: &'static str,
    },
    /// 越集键（档里有、契约里没有）。
    #[error("unknown key: {key}")]
    UnknownKey {
        /// 越集的键名。
        key: String,
    },
    /// 越集值（行值不在闭集里）。
    #[error("kind out of set: {kind}")]
    KindOutOfSet {
        /// 越集的串。
        kind: String,
    },
}

/// 只读世界视图：叙事侧唯一可读的世界事实面（二十二个字段，全部私有）。
///
/// 字段全私有、只给 `&self` 访问器；不提供可变访问器、不实现可变容器 trait。缺字段是编译错误 ——
/// 没有「取不到就兜个常量」的路径（`05-涌现叙事与小说构造.md:81-87`）。
#[derive(Debug)]
pub struct View {
    /// 角色行面。
    agents: Vec<Row>,
    /// 世界设定一句话。
    setting: String,
    /// 当前张力一句话。
    tension: String,
    /// 经济面（自由 JSON）。
    economy: Value,
    /// 已知地点面。
    known_places: Vec<String>,
    /// 关系面（自由 JSON）。
    relations: Value,
    /// 关系边面（自由 JSON 行）。
    relation_edges: Vec<Value>,
    /// 人群气质一句话。
    crowd_flavor: String,
    /// 事件面（十一键闭合）。
    events: Vec<Event>,
    /// 回合槽面（落盘行形态，六键）。
    log_tail: Vec<PackSlot>,
    /// 世界背景面（自由 JSON）。
    af_world: Value,
    /// 原子面。
    atoms: Vec<Atom>,
    /// 边面。
    edges: Vec<Edge>,
    /// 状态条目面。
    state_entries: BTreeMap<String, Entry>,
    /// 装配时刻。
    clock: When,
    /// 画面层帧（只读容器隔离：叙事事实不得取自此面 —— P-4）。
    state_frame: Option<Only<Frame>>,
    /// 钟点。
    hour: Option<f64>,
    /// 回合号（视图面是 `u32`）。
    turn: u32,
    /// 时钟刻（视图面是 `u32`）。
    tick: u32,
    /// 索引面。
    index: Index,
    /// 形状指纹。
    contract_digest: Digest,
    /// 内容指纹。
    material_digest: Digest,
}

impl View {
    /// 角色行面。
    #[must_use]
    pub fn agents(&self) -> &[Row] {
        &self.agents
    }

    /// 世界设定一句话。
    #[must_use]
    pub fn setting(&self) -> &str {
        &self.setting
    }

    /// 当前张力一句话。
    #[must_use]
    pub fn tension(&self) -> &str {
        &self.tension
    }

    /// 经济面。
    #[must_use]
    pub fn economy(&self) -> &Value {
        &self.economy
    }

    /// 已知地点面。
    #[must_use]
    pub fn known_places(&self) -> &[String] {
        &self.known_places
    }

    /// 关系面。
    #[must_use]
    pub fn relations(&self) -> &Value {
        &self.relations
    }

    /// 关系边面。
    #[must_use]
    pub fn relation_edges(&self) -> &[Value] {
        &self.relation_edges
    }

    /// 人群气质一句话。
    #[must_use]
    pub fn crowd_flavor(&self) -> &str {
        &self.crowd_flavor
    }

    /// 事件面。
    #[must_use]
    pub fn events(&self) -> &[Event] {
        &self.events
    }

    /// 回合槽面（落盘行形态）。
    #[must_use]
    pub fn log_tail(&self) -> &[PackSlot] {
        &self.log_tail
    }

    /// 世界背景面。
    #[must_use]
    pub fn af_world(&self) -> &Value {
        &self.af_world
    }

    /// 原子面。
    #[must_use]
    pub fn atoms(&self) -> &[Atom] {
        &self.atoms
    }

    /// 边面。
    #[must_use]
    pub fn edges(&self) -> &[Edge] {
        &self.edges
    }

    /// 状态条目面。
    #[must_use]
    pub fn state_entries(&self) -> &BTreeMap<String, Entry> {
        &self.state_entries
    }

    /// 未兑现的原著伏笔文本（`world_state.entries.foreshadows` 行里 `payoff_ev`
    /// 缺席/为 null 的行，取其 `content`；已兑现的是历史事实不是活线程）。
    ///
    /// 行形坏（缺 `content` 或非对象）即跳过——素材包的行校验在入包十三闸做过，
    /// 本口是只读投影不再判红；空表即「没有活的原著线程」（诚实缺席）。
    #[must_use]
    pub fn unresolved_foreshadows(&self) -> Vec<String> {
        let mut out = Vec::new();
        for (key, entry) in &self.state_entries {
            if !key.ends_with("foreshadows") {
                continue;
            }
            let Some(rows) = entry.value.as_array() else {
                continue;
            };
            for row in rows {
                let resolved = row.get("payoff_ev").is_some_and(|v| !v.is_null());
                if resolved {
                    continue;
                }
                if let Some(content) = row.get("content").and_then(|v| v.as_str())
                    && !content.trim().is_empty()
                {
                    out.push(content.to_string());
                }
            }
        }
        out
    }

    /// 装配时刻。
    #[must_use]
    pub fn clock(&self) -> &When {
        &self.clock
    }

    /// 画面层帧（只读容器；叙事事实不得取自此面 —— P-4）。
    #[must_use]
    pub fn state_frame(&self) -> Option<&Only<Frame>> {
        self.state_frame.as_ref()
    }

    /// 钟点。
    #[must_use]
    pub fn hour(&self) -> Option<f64> {
        self.hour
    }

    /// 回合号。
    #[must_use]
    pub fn turn(&self) -> u32 {
        self.turn
    }

    /// 时钟刻。
    #[must_use]
    pub fn tick(&self) -> u32 {
        self.tick
    }

    /// 索引面（`truncated` 是截断可见化的落点）。
    #[must_use]
    pub fn index(&self) -> &Index {
        &self.index
    }

    /// 形状指纹。
    #[must_use]
    pub fn contract_digest(&self) -> &Digest {
        &self.contract_digest
    }

    /// 内容指纹。
    #[must_use]
    pub fn material_digest(&self) -> &Digest {
        &self.material_digest
    }

    /// 逐角色可见性投影：借出事件切片，不复制事件。
    ///
    /// 可见判据：事件的参与者面含该角色。同一事件对不同角色呈现的信息不同；两个视角的并集
    /// 等于事件全集（`08-能力-底座与叙事侧.md:1909-1922`）。
    #[must_use]
    pub fn project_for(&self, who: &str) -> Vec<&Event> {
        self.events
            .iter()
            .filter(|event| event.who.iter().any(|actor| actor == who))
            .collect()
    }
}

/// 读素材包：空流即缺档（`Ok(None)`），坏档即失败。
///
/// 只收 `Read`：签名里没有路径、没有可变形参 —— 路径由调用方解析后交给 `Read`，降级记账由调用方
/// （持 sink 的一层）做（`05-涌现叙事与小说构造.md:67`）。
pub fn read_material_pack<R: std::io::Read>(r: R) -> Result<Option<Pack>, Error> {
    let mut buf = Vec::new();
    let mut reader = r;
    reader
        .read_to_end(&mut buf)
        .map_err(|_| Error::BadJson { line: 0 })?;
    if buf.is_empty() {
        return Ok(None);
    }
    // 严格解码：字节不是 UTF-8 即失败（有损解码只用于明确接受有损的路径）。
    let text = String::from_utf8(buf).map_err(|_| Error::BadJson { line: 0 })?;
    // 语法面先行：坏行在这里就定位到行号。
    let value: Value = serde_json::from_str(&text).map_err(|err| Error::BadJson {
        // `serde_json::Error::line()` 返回 `usize`，错误面固定 `u64`；`usize → u64` 在
        // 64 位及以下地址空间恒成立（不是截断），越界只可能出现在更宽的平台上，
        // 那时退回 0（行号不可知，仍是坏档失败）。
        line: u64::try_from(err.line()).unwrap_or(0),
    })?;
    // 版本面独立可判：版本漂移不与形状问题混在一起。
    let found = value
        .get("version")
        .and_then(Value::as_i64)
        .ok_or(Error::MissingKey { key: "version" })?;
    if found != SCHEMA_VERSION {
        return Err(Error::VersionMismatch {
            found,
            want: SCHEMA_VERSION,
        });
    }
    // 形状面由 L1 单一入口承担（顶层键面与行形状的判据只在 `material_pack` 一处）。
    let pack = Pack::from_json(Path::new("<stream>"), &text).map_err(map_pack_error)?;
    Ok(Some(pack))
}

/// 读素材包并投影成只读视图。
///
/// 只收 `Read`：降级记账由调用方做（适配层无可变形参、不持 sink）。
pub fn load_material_pack<R: std::io::Read>(r: R) -> Result<View, Error> {
    let Some(pack) = read_material_pack(r)? else {
        return Err(Error::MissingKey {
            key: "material_pack",
        });
    };
    build_story_world_view(&pack)
}

/// 由素材包装配只读视图。
///
/// 契约面先过 L1 的十三条闸（失败即 [`Error::Schema`] 或三个可判别变体之一）。
pub fn build_story_world_view(pack: &Pack) -> Result<View, Error> {
    pack.validate().map_err(map_pack_error)?;
    check_pack_shape(pack)?;
    check_clock_consistency(pack, pack.events())?;
    let index = pack.index().clone();
    let cap = index.per_turn;
    build_view(pack, pack.events().to_vec(), cap, index, Vec::new())
}

/// 按装载输入装载只读视图。
///
/// 缺档（无素材包路径 / 档不存在 / 档为空）即 [`Error::MissingKey`]；坏行在严格模式下是
/// [`Error::BadJson`]，非严格模式下跳过该行并把降级计数写进视图的索引读面报告（账由
/// 调用方据该报告记）。
pub fn load_world(input: Input<'_>) -> Result<View, Error> {
    let Some(pack_path) = input.pack else {
        return Err(Error::MissingKey { key: "pack" });
    };
    let file = std::fs::File::open(pack_path).map_err(|_| Error::MissingKey { key: "pack" })?;
    let Some(pack) = read_material_pack(file)? else {
        return Err(Error::MissingKey { key: "pack" });
    };
    pack.validate().map_err(map_pack_error)?;
    check_pack_shape(&pack)?;
    check_clock_consistency(&pack, pack.events())?;

    let mut reports: Vec<Report> = Vec::new();
    let events = match input.events_path {
        Some(path) => {
            let file =
                std::fs::File::open(path).map_err(|_| Error::MissingKey { key: "events_path" })?;
            let (events, degraded) = read_events_jsonl(file, input.strict)?;
            if degraded > 0 {
                reports.push(Report {
                    stream: Stream::Events,
                    path: path.display().to_string(),
                    ok: u32::try_from(events.len()).unwrap_or(u32::MAX),
                    degraded,
                    rejected: 0,
                    outcome: Outcome::Degraded,
                });
            }
            events
        }
        None => pack.events().to_vec(),
    };
    check_clock_consistency(&pack, &events)?;

    let cap = input.per_turn.or(pack.index().per_turn);
    let index = pack.index().clone();
    build_view(&pack, events, cap, index, reports)
}

/// 事件投影：把事件流投影成借用形态的回合槽（叙事侧消费面）。
///
/// 按 `when.turn` 分组后取尾部若干拍（`per_turn` 表达截断；「不截断」只有 `None` 一个值，
/// `Some(0)` 不可构造）。同一说话人共享同一份 `Arc<str>` 分配；文本未拼前缀时是借用形态。
#[must_use]
pub fn project_log_tail<'a>(events: &'a [Event], per_turn: Option<NonZeroU32>) -> Vec<Slot<'a>> {
    let mut turns: Vec<i64> = events.iter().map(|event| event.when.turn).collect();
    turns.sort_unstable();
    turns.dedup();
    let keep_from = match per_turn {
        Some(cap) => {
            let cap = usize::try_from(cap.get()).unwrap_or(usize::MAX);
            if turns.len() > cap {
                turns.len() - cap
            } else {
                0
            }
        }
        None => 0,
    };
    let Some(first_turn) = turns.get(keep_from).copied() else {
        return Vec::new();
    };
    let mut speakers: HashMap<&'a str, Arc<str>> = HashMap::new();
    let mut slots: Vec<Slot<'a>> = Vec::new();
    for event in events {
        if event.when.turn < first_turn {
            continue;
        }
        let actor: &'a str = match event.who.first() {
            Some(name) => name.as_str(),
            None => "",
        };
        let who = match speakers.get(actor) {
            Some(existing) => Arc::clone(existing),
            None => {
                let created: Arc<str> = Arc::from(actor);
                speakers.insert(actor, Arc::clone(&created));
                created
            }
        };
        slots.push(Slot {
            turn: event.when.turn,
            hour: event.when.hour,
            who,
            kind: event.kind.clone(),
            text: Cow::Borrowed(event.text.as_str()),
            eid: event.eid,
        });
    }
    slots
}

/// 素材包形状复核：事件类越集、索引与内容不自洽、槽面越集三类问题。
///
/// 只在 crate 内可见（`pub(crate)`）：形状问题是装载期的内部判据，对外只以
/// [`Error`] 的三个可判别变体出现。
pub(crate) fn validate_pack_shape(p: &Pack) -> Result<(), Vec<Defect>> {
    let mut problems: Vec<Defect> = Vec::new();
    for (row, event) in p.events().iter().enumerate() {
        if !Axis::WIRE.contains(&event.kind.as_str()) {
            problems.push(Defect::KindOutOfSet {
                row,
                value: event.kind.clone(),
            });
        }
    }
    for (row, slot) in p.log_tail().iter().enumerate() {
        for tick in slot
            .actions
            .iter()
            .chain(slot.dialogue.iter())
            .chain(slot.non_dialogue_events.iter())
        {
            if !Axis::WIRE.contains(&tick.kind.as_str()) {
                problems.push(Defect::KindOutOfSet {
                    row,
                    value: tick.kind.clone(),
                });
            }
        }
    }
    let n_turns = usize::try_from(p.index().n_turns).unwrap_or(usize::MAX);
    let n_events = usize::try_from(p.index().n_events).unwrap_or(usize::MAX);
    if p.log_tail().len() > n_turns {
        problems.push(Defect::ExtraKey("log_tail"));
    }
    if p.events().len() < n_events {
        problems.push(Defect::MissingKey("events"));
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems)
    }
}

/// 形状问题到本域错误面的映射（形状问题不进 `Schema` 面：它们是可分类计数的问题）。
fn shape_problem_to_error(problem: Defect) -> Error {
    match problem {
        Defect::ExtraKey(key) => Error::UnknownKey {
            key: String::from(key),
        },
        Defect::MissingKey(key) => Error::MissingKey { key },
        Defect::KindOutOfSet { value, .. } => Error::KindOutOfSet { kind: value },
    }
}

/// 形状复核的调用面：第一个形状问题即失败（问题本身可分类计数，本件只取首个出口）。
fn check_pack_shape(pack: &Pack) -> Result<(), Error> {
    match validate_pack_shape(pack) {
        Ok(()) => Ok(()),
        Err(problems) => match problems.into_iter().next() {
            Some(problem) => Err(shape_problem_to_error(problem)),
            None => Ok(()),
        },
    }
}

/// L1 契约错误到本域错误面的映射（四个可判别变体优先，其余归 [`Error::Schema`]）。
fn map_pack_error(err: material_pack::Error) -> Error {
    match err {
        material_pack::Error::VersionMismatch { got, want } => {
            Error::VersionMismatch { found: got, want }
        }
        material_pack::Error::Shape { extra } => Error::UnknownKey {
            key: extra.join(","),
        },
        material_pack::Error::Missing { field } => Error::MissingKey { key: field },
        material_pack::Error::KindOutOfSet { kind } => Error::KindOutOfSet { kind },
        other => Error::Schema(other),
    }
}

/// 读事件流（JSONL，每行一个十一键事件行）：坏行按严格模式分流。
///
/// 严格模式：首个坏行即 [`Error::BadJson`]（行号是物理行号，从 1 起）；非严格模式：跳过
/// 坏行并返回降级计数（调用方据此记账）。
fn read_events_jsonl<R: std::io::Read>(r: R, strict: bool) -> Result<(Vec<Event>, u32), Error> {
    let mut buf = Vec::new();
    let mut reader = r;
    reader
        .read_to_end(&mut buf)
        .map_err(|_| Error::BadJson { line: 0 })?;
    let text = String::from_utf8(buf).map_err(|_| Error::BadJson { line: 0 })?;
    let mut events: Vec<Event> = Vec::new();
    let mut degraded: u32 = 0;
    for (index, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        match serde_json::from_str::<Event>(trimmed) {
            Ok(event) => events.push(event),
            Err(_err) => {
                if strict {
                    return Err(Error::BadJson {
                        line: u64::try_from(index + 1).unwrap_or(u64::MAX),
                    });
                }
                degraded = degraded.saturating_add(1);
            }
        }
    }
    Ok((events, degraded))
}

/// 活钟条目：与 `pack.clock()` 对照的唯一持久钟，不另立第三套钟。
#[derive(Debug)]
struct LiveClock {
    /// 回合号。
    turn: i64,
    /// 日内小时；未知即缺席。
    hour: Option<f64>,
    /// 时钟刻。
    tick: i64,
    /// 世界日序；未知即缺席。
    day: Option<u32>,
}

/// 从 `world_state.entries["clock"]` 读活钟；条目缺席即 `None`，形状坏即失败。
fn live_clock_from_entries(pack: &Pack) -> Result<Option<LiveClock>, Error> {
    let Some(entry) = pack.world_state().entries.get("clock") else {
        return Ok(None);
    };
    let Some(map) = entry.value.as_object() else {
        return Err(Error::Schema(material_pack::Error::ClockStateMismatch {
            field: "clock",
        }));
    };
    let Some(turn) = map.get("turn").and_then(Value::as_i64) else {
        return Err(Error::MissingKey { key: "clock.turn" });
    };
    let hour = match map.get("hour") {
        None | Some(Value::Null) => None,
        Some(value) => Some(
            value
                .as_f64()
                .ok_or(Error::MissingKey { key: "clock.hour" })?,
        ),
    };
    let tick = match map.get("tick") {
        None => 0,
        Some(value) => value
            .as_i64()
            .ok_or(Error::MissingKey { key: "clock.tick" })?,
    };
    let day = match map.get("day") {
        None | Some(Value::Null) => None,
        Some(value) => Some(
            value
                .as_u64()
                .and_then(|raw| u32::try_from(raw).ok())
                .ok_or(Error::MissingKey { key: "clock.day" })?,
        ),
    };
    Ok(Some(LiveClock {
        turn,
        hour,
        tick,
        day,
    }))
}

/// 装载 / 校验面：`pack.clock`、活钟条目、事件回合跨度必须同向。
///
/// 事件 `when.turn` 可以落后于提交后的装配钟（提交把回合号 +1），但不得超前。
/// `entries["clock"]` 在场时，其 `turn` / `hour` / `tick` 必须等于 `pack.clock()`；
/// 日序两边都在场时也必须相等。
fn check_clock_consistency(pack: &Pack, events: &[Event]) -> Result<(), Error> {
    let clock = pack.clock();
    if let Some(live) = live_clock_from_entries(pack)? {
        if live.turn != clock.turn {
            return Err(Error::Schema(material_pack::Error::ClockStateMismatch {
                field: "turn",
            }));
        }
        if live.hour != clock.hour {
            return Err(Error::Schema(material_pack::Error::ClockStateMismatch {
                field: "hour",
            }));
        }
        if live.tick != clock.tick {
            return Err(Error::Schema(material_pack::Error::ClockStateMismatch {
                field: "tick",
            }));
        }
        if let (Some(pack_day), Some(live_day)) = (clock.day, live.day)
            && pack_day != live_day
        {
            return Err(Error::Schema(material_pack::Error::ClockStateMismatch {
                field: "day",
            }));
        }
    }
    if let Some(max_turn) = events.iter().map(|event| event.when.turn).max()
        && max_turn > clock.turn
    {
        return Err(Error::Schema(material_pack::Error::ClockStateMismatch {
            field: "turn",
        }));
    }
    Ok(())
}

/// 装配视图（叙事面派生 + 索引面改写 + 读面报告并入）。
fn build_view(
    pack: &Pack,
    events: Vec<Event>,
    cap: Option<NonZeroU32>,
    mut index: Index,
    reports: Vec<Report>,
) -> Result<View, Error> {
    check_clock_consistency(pack, &events)?;
    let mut clock = pack.clock().clone();
    if clock.day.is_none()
        && let Some(live) = live_clock_from_entries(pack)?
    {
        clock.day = live.day;
    }
    let hour = clock.hour;
    let turn = u32::try_from(clock.turn).map_err(|_| Error::MissingKey { key: "clock.turn" })?;
    let tick = u32::try_from(clock.tick).map_err(|_| Error::MissingKey { key: "clock.tick" })?;

    let entries = pack.world_state().entries.clone();
    let af_world = entry_value(&entries, "af_world")
        .cloned()
        .unwrap_or_else(empty_object);
    let economy = entry_value(&entries, "economy")
        .cloned()
        .unwrap_or_else(|| {
            let mut map = serde_json::Map::new();
            map.insert(String::from("obligations"), Value::Array(Vec::new()));
            Value::Object(map)
        });
    let relations = entry_value(&entries, "relations")
        .cloned()
        .unwrap_or_else(empty_object);
    let crowd_flavor = entry_value(&entries, "crowd_flavor")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let state_frame = match entry_value(&entries, "state_frame") {
        Some(value) => match serde_json::from_value::<Frame>(value.clone()) {
            Ok(frame) => Some(Only::new(frame)),
            // 帧在契约面里**存在但不可解析** ⇒ 契约损坏，与「本来就没有帧」不是一回事，
            // 故按错误面上抛（`MissingKey` 是 `state_frame` 键的固定变体），不静默折成
            // `None`——静默会把坏帧伪装成无帧，让调用方看不出档已坏。
            Err(_err) => {
                return Err(Error::MissingKey { key: "state_frame" });
            }
        },
        None => None,
    };

    let setting = setting_from(&af_world);
    let tension = tension_from(&events);
    let known_places = known_places_from(&events);
    let relation_edges = relation_edges_from(pack.edges());

    // 回合槽面：投影的唯一真源在 L1（`material_pack::project_log_tail`），本件不写第二份投影。
    let projected = material_pack::project_log_tail(&events, cap);
    let log_tail: Vec<PackSlot> = {
        let by_eid: BTreeMap<i64, &Event> = events.iter().map(|event| (event.eid, event)).collect();
        projected
            .into_iter()
            .map(|slot| {
                let applied = applied_of(&slot, &by_eid, pack.agents());
                PackSlot {
                    turn: slot.turn,
                    hour: slot.hour,
                    actions: slot.actions,
                    dialogue: slot.dialogue,
                    non_dialogue_events: slot.non_dialogue_events,
                    applied,
                }
            })
            .collect()
    };

    // 索引面：计数与截断标记按素材面自身口径改写（截断可见化：双写之一写在这里）。
    index.n_events = u32::try_from(events.len()).unwrap_or(u32::MAX);
    index.n_turns = u32::try_from(distinct_turns(&events)).unwrap_or(u32::MAX);
    index.per_turn = cap;
    index.truncated = usize::try_from(index.n_turns).unwrap_or(usize::MAX) > log_tail.len();
    index.read_reports.extend(reports);

    Ok(View {
        agents: pack.agents().to_vec(),
        setting,
        tension,
        economy,
        known_places,
        relations,
        relation_edges,
        crowd_flavor,
        events,
        log_tail,
        af_world,
        atoms: pack.atoms().to_vec(),
        edges: pack.edges().to_vec(),
        state_entries: entries,
        clock,
        state_frame,
        hour,
        turn,
        tick,
        index,
        contract_digest: *pack.contract_digest(),
        material_digest: *pack.material_digest(),
    })
}

/// 因果应用面：只读 `cause_eid`，无因果时是空面（let-else 早退，空 `Option` 不 push）。
///
/// 作用面 = 因果源事件参与者对应的角色行（P-2：不由叙事侧推断因果，只按事件面给的 `cause_eid` 读）。
fn applied_of(slot: &PackSlot, by_eid: &BTreeMap<i64, &Event>, agents: &[Row]) -> Vec<Row> {
    let mut applied: Vec<Row> = Vec::new();
    for tick in slot
        .actions
        .iter()
        .chain(slot.dialogue.iter())
        .chain(slot.non_dialogue_events.iter())
    {
        let Some(event) = by_eid.get(&tick.eid) else {
            continue;
        };
        let Some(cause_eid) = event.cause_eid else {
            continue;
        };
        let Some(cause) = by_eid.get(&cause_eid) else {
            continue;
        };
        for actor in &cause.who {
            let Some(row) = agents.iter().find(|row| row.name == *actor) else {
                continue;
            };
            if applied.iter().any(|existing| existing.name == row.name) {
                continue;
            }
            applied.push(row.clone());
        }
    }
    applied
}

/// 状态条目取值（借出，不复制）。
fn entry_value<'a>(entries: &'a BTreeMap<String, Entry>, key: &str) -> Option<&'a Value> {
    entries.get(key).map(|entry| &entry.value)
}

/// 空对象（缺条目时的缺省面；不是「动态属性兜底」——字段仍是固定字段）。
fn empty_object() -> Value {
    Value::Object(serde_json::Map::new())
}

/// 世界设定：由世界背景面派生（类型 / 年代 + 规则条数 + 链节数）。
fn setting_from(af_world: &Value) -> String {
    let mut bits: Vec<String> = Vec::new();
    for key in ["type", "era"] {
        let Some(text) = af_world
            .get("world_class")
            .and_then(|world_class| world_class.get(key))
            .and_then(Value::as_str)
        else {
            continue;
        };
        if !text.is_empty() {
            bits.push(text.to_string());
        }
    }
    let rules = af_world
        .get("world_rules")
        .and_then(Value::as_array)
        .map_or(0, |items| items.len());
    if rules > 0 {
        bits.push(format!("规则{rules}条"));
    }
    let chain = af_world
        .get("world_chain")
        .and_then(Value::as_array)
        .map_or(0, |items| items.len());
    if chain > 0 {
        bits.push(format!("链{chain}节"));
    }
    if bits.is_empty() {
        return String::from("(无 af_world)");
    }
    bits.join(" / ")
}

/// 当前张力：最近一条重大或死亡/发现类事件；再兜底最近事件；再兜底开局串。
fn tension_from(events: &[Event]) -> String {
    for event in events.iter().rev() {
        let is_major = event.is_major == Some(true)
            || event.kind == Axis::Death.as_str()
            || event.kind == Axis::Finding.as_str();
        if is_major {
            return summarize(&event.text);
        }
    }
    match events.last() {
        Some(last) => summarize(&last.text),
        None => String::from("(开局, 无事件)"),
    }
}

/// 文本摘要（至多六十字，空文本给未明串）。
fn summarize(text: &str) -> String {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return String::from("(未明)");
    }
    trimmed.chars().take(60).collect()
}

/// 已知地点：事件面出现过的地点（按首次出现去重，不编）。
fn known_places_from(events: &[Event]) -> Vec<String> {
    let mut places: Vec<String> = Vec::new();
    for event in events {
        let place = event.r#where.trim();
        if place.is_empty() {
            continue;
        }
        if !places.iter().any(|known| known == place) {
            places.push(place.to_string());
        }
    }
    places
}

/// 关系边面：只收 `about` / `part_of` 两类关系（其余关系不进关系桶）。
fn relation_edges_from(edges: &[Edge]) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    for edge in edges {
        if edge.rel != Bond::About.as_str() && edge.rel != Bond::PartOf.as_str() {
            continue;
        }
        let mut row = serde_json::Map::new();
        row.insert(String::from("subject"), Value::String(edge.src.to_string()));
        row.insert(String::from("object"), Value::String(edge.dst.to_string()));
        row.insert(String::from("predicate"), Value::String(edge.rel.clone()));
        row.insert(String::from("invalid_from"), Value::Null);
        out.push(Value::Object(row));
    }
    out
}

/// 去重回合数（与 L1 闸 12 的口径同源）。
fn distinct_turns(events: &[Event]) -> usize {
    let mut turns: Vec<i64> = events.iter().map(|event| event.when.turn).collect();
    turns.sort_unstable();
    turns.dedup();
    turns.len()
}
