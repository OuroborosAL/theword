//! 值类型单源：十三类原子闭集、类型化载荷、位集、流件行、回合契约与指纹。
//!
//! id 口径：`Atom.aid` / `Edge.src` / `Edge.dst` / `Event.eid` 一律 `i64`，同一 id 空间；
//! 需要 newtype 时用 [`Id`]（`Id::new` / `Id::get`），不另立第二套编号。

use core::fmt::{self, Write as _};
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use crate::schema::consts::{ATOM_TYPES, EDGE_RELS, ENTRY_TYPES, EVENT_KINDS, PARTITIONS, SCHEMA_VERSION};
use crate::schema::error::Error;
// 本模块只 `use`，不就地定义。
use crate::schema::tuning::HOURS_PER_DAY;

// ---------------------------------------------------------------------------
// 十三类原子闭集（decon 语义）
// ---------------------------------------------------------------------------

crate::wire_closed_set!(Kind {
    Scene => "scene",
    Event => "event",
    Pres => "pres",
    Fact => "fact",
    State => "state",
    Speech => "speech",
    Intent => "intent",
    Causal => "causal",
    Foreshadow => "foreshadow",
    Face => "face",
    Line => "line",
    Place => "place",
    Item => "item",
});

impl Kind {
    /// 逐类指纹字段面的唯一实现；`decon::core::quality` 只 `use`。
    #[must_use]
    pub const fn fp_fields(self) -> Option<&'static [&'static str]> {
        match self {
            Self::Event | Self::Fact => Some(&["s", "p", "o"]),
            Self::Intent => Some(&["who", "p", "content"]),
            Self::Causal => Some(&["cause", "p", "effect"]),
            Self::Foreshadow => Some(&["p", "content"]),
            Self::Face => Some(&["s"]),
            Self::Line | Self::Place | Self::Item => Some(&["span"]),
            Self::Scene | Self::Pres | Self::State | Self::Speech => None,
        }
    }

    /// 记录载荷键面（除去壳层九键后的字段名）。
    ///
    /// 取值按 `refactor-spec-v2/01-契约与错误面.md` §3.2.8 的载荷字段面表；
    /// 与指纹字段面 `fp_fields` 不是同一口径。
    #[must_use]
    pub const fn field_names(self) -> &'static [&'static str] {
        match self {
            Self::Scene | Self::Pres | Self::State | Self::Place | Self::Item => &[],
            Self::Event => &[
                "eid",
                "text",
                "cause_eid",
                "successors",
                "dependencies",
                "is_major",
                "death",
            ],
            Self::Fact => &["s", "p", "o"],
            Self::Speech => &["spk", "spk_conf", "spk_method"],
            Self::Intent | Self::Foreshadow => &["p"],
            Self::Causal => &["cause", "p", "effect"],
            Self::Face => &["s"],
            Self::Line => &["who_hint"],
        }
    }

    /// 位号：由变体序导出（与 [`Kind::ALL`] 的序逐位一致），供 [`Mask`] 的位运算使用。
    ///
    /// 位号不手写第二份表——`Mask::FULL` 的位宽由 [`Kind::ALL`] 的长度推导，两者同源。
    const fn bit(self) -> u16 {
        match self {
            Self::Scene => 0,
            Self::Event => 1,
            Self::Pres => 2,
            Self::Fact => 3,
            Self::State => 4,
            Self::Speech => 5,
            Self::Intent => 6,
            Self::Causal => 7,
            Self::Foreshadow => 8,
            Self::Face => 9,
            Self::Line => 10,
            Self::Place => 11,
            Self::Item => 12,
        }
    }
}

/// 场景载荷。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scene {}

/// 事件载荷：十一键（`eid` + 十键），键面见总纲 §3.2.6。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Occurrence {
    /// 事件自身引用（与 `Edge.src` / `Edge.dst` 同一 id 空间）。
    pub eid: i64,
    /// 事件类（读侧 `String`；写侧闭集在 `Axis`）。
    pub kind: String,
    /// 施事。
    pub who: String,
    /// 时间词（三键 `turn` / `hour` / `tick`）。
    pub when: When,
    /// 场所（serde 名 `where`，`where` 是 Rust 关键字故字段名用 `at`）。
    #[serde(rename = "where")]
    pub at: String,
    /// 事件句。
    pub text: String,
    /// 因果前件。
    pub cause_eid: Option<i64>,
    /// 后继事件。
    pub successors: Vec<i64>,
    /// 依赖事件。
    pub dependencies: Vec<i64>,
    /// 是否主线；原文无依据时缺失。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_major: Option<bool>,
    /// 是否死亡事件；原文与类别均无依据时缺失。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub death: Option<bool>,
}

/// 在场载荷。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Presence {}

/// 事实载荷：主谓宾三元组。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fact {
    /// 主语。
    pub s: String,
    /// 谓词。
    pub p: String,
    /// 宾语。
    pub o: String,
}

/// 状态载荷。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Status {}

/// 台词载荷：恰三字段。
/// `spk_conf` 是 `f64`，浮点不满足 `Eq`，故本载荷只 derive `PartialEq`
/// （规格 §3 `model.rs` 只固定 `Speech` 的三字段面，未固定派生集）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Speech {
    /// 说话人。
    pub spk: String,
    /// 置信。
    pub spk_conf: f64,
    /// 归属方法。
    pub spk_method: String,
}

/// 意图载荷。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Intent {
    /// 施事。
    pub who: String,
    /// 谓词。
    pub p: String,
    /// 意图内容。
    pub content: String,
}

/// 因果载荷。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Causal {
    /// 前件事件。
    pub cause: i64,
    /// 谓词。
    pub p: String,
    /// 后件事件。
    pub effect: i64,
}

/// 伏笔载荷。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Foreshadow {
    /// 谓词。
    pub p: String,
    /// 内容。
    pub content: String,
}

/// face 载荷。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Face {
    /// 主体。
    pub s: String,
}

/// 台词条目载荷：锚区间在原子信封的 `span` 上；`who_hint` 是原文归因线索的转录（可选），
/// 供相 3 说话人终判收窄到歧义行。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Line {
    /// 原文归因线索的转录；无线索为 `None`。
    pub who_hint: Option<String>,
}

/// 地点提及载荷。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Place {}

/// 物件提及载荷。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Item {}

/// 载荷闭集：与 [`Kind`] 一一对应；serde 内部标记 `kind` + 内容 `body`。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "body", rename_all = "lowercase")]
pub enum Body {
    /// 场景。
    Scene(Scene),
    /// 事件。
    Event(Occurrence),
    /// 在场。
    Pres(Presence),
    /// 事实。
    Fact(Fact),
    /// 状态。
    State(Status),
    /// 台词。
    Speech(Speech),
    /// 意图。
    Intent(Intent),
    /// 因果。
    Causal(Causal),
    /// 伏笔。
    Foreshadow(Foreshadow),
    /// 对话面。
    Face(Face),
    /// 台词条目。
    Line(Line),
    /// 地点提及。
    Place(Place),
    /// 物件提及。
    Item(Item),
}

impl Body {
    /// 该载荷对应的原子类；由 serde 标记保证与 `kind` 键同源，不存在错配态。
    #[must_use]
    pub const fn kind(&self) -> Kind {
        match self {
            Self::Scene(_) => Kind::Scene,
            Self::Event(_) => Kind::Event,
            Self::Pres(_) => Kind::Pres,
            Self::Fact(_) => Kind::Fact,
            Self::State(_) => Kind::State,
            Self::Speech(_) => Kind::Speech,
            Self::Intent(_) => Kind::Intent,
            Self::Causal(_) => Kind::Causal,
            Self::Foreshadow(_) => Kind::Foreshadow,
            Self::Face(_) => Kind::Face,
            Self::Line(_) => Kind::Line,
            Self::Place(_) => Kind::Place,
            Self::Item(_) => Kind::Item,
        }
    }
}

/// 位集：`u16` 承载「涉及哪几类」，容量由 [`Kind::ALL`] 长度推导。
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
pub struct Mask(u16);

impl Mask {
    /// 闭集基数。
    pub const KIND_COUNT: usize = Kind::ALL.len();

    /// 全类位图，由长度推导而非手写字面。
    pub const FULL: Mask = Mask((1u16 << Kind::ALL.len()) - 1);

    /// 是否涉及该类。
    #[must_use]
    pub const fn contains(self, k: Kind) -> bool {
        self.0 & (1u16 << k.bit()) != 0
    }

    /// 置上该类位。
    #[must_use]
    pub const fn with(self, k: Kind) -> Self {
        Self(self.0 | (1u16 << k.bit()))
    }

    /// 置位数。
    #[must_use]
    pub const fn count(self) -> u32 {
        self.0.count_ones()
    }
}

impl FromIterator<Kind> for Mask {
    fn from_iter<I: IntoIterator<Item = Kind>>(iter: I) -> Self {
        let mut m = Mask::default();
        for k in iter {
            m = m.with(k);
        }
        m
    }
}

/// `u16` 的位宽（等价 `u16::BITS`）。
const fn u16_bits() -> usize {
    let mut rest = u16::MAX;
    let mut bits = 0usize;
    while rest > 0 {
        bits += 1;
        rest >>= 1;
    }
    bits
}

const _: () = assert!(Mask::KIND_COUNT <= u16_bits());

// ---------------------------------------------------------------------------
// ---------------------------------------------------------------------------

/// 全项目指纹的唯一 newtype：sha256 摘要，32 字节。
///
/// 落盘面是 `"sha256:"` + 64 位小写 hex；值相等即指纹相等（**不做字符串比较**）。
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Digest(
    /// 摘要字节（sha256 原文，32 字节）。
    [u8; 32],
);

impl Digest {
    /// 字节摘要。
    #[must_use]
    pub fn of_bytes(bytes: &[u8]) -> Digest {
        let digest = Sha256::digest(bytes);
        let summary: &[u8] = &digest;
        let mut out = [0u8; 32];
        out.copy_from_slice(summary);
        Digest(out)
    }

    /// 文本摘要：与 `of_bytes(text.as_bytes())` 逐字节相等。
    #[must_use]
    pub fn of_text(text: &str) -> Digest {
        Digest::of_bytes(text.as_bytes())
    }

    /// 摘要字节。
    #[must_use]
    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// 64 位小写 hex，**无** `sha256:` 前缀。
    #[must_use]
    pub fn to_hex(&self) -> String {
        let mut out = String::with_capacity(64);
        for byte in self.0 {
            // `String` 的 `fmt::Write` 实现不会失败，故显式丢弃 `Result`；不造中间 `format!` 串。
            let _ = write!(out, "{:x}{:x}", byte >> 4, byte & 0x0f);
        }
        out
    }
}

impl fmt::Display for Digest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("sha256:")?;
        for byte in self.0 {
            write!(f, "{:x}{:x}", byte >> 4, byte & 0x0f)?;
        }
        Ok(())
    }
}

impl TryFrom<String> for Digest {
    type Error = Error;

    /// 解析 `"sha256:"` + 64 位 hex；前缀可省（裸 64 位 hex 亦收），长度或字面不合即 `Err`。
    fn try_from(s: String) -> Result<Self, Self::Error> {
        let body = s.strip_prefix("sha256:").unwrap_or(s.as_str());
        if body.len() != 64 {
            return Err(Error(format!(
                "digest hex length must be 64, got {}",
                body.len()
            )));
        }
        let mut out = [0u8; 32];
        for (i, pair) in body.as_bytes().chunks(2).enumerate() {
            let Some(&hi) = pair.first() else {
                return Err(Error("digest hex truncated".to_string()));
            };
            let Some(&lo) = pair.get(1) else {
                return Err(Error("digest hex truncated".to_string()));
            };
            let Some(h) = hex_value(hi) else {
                return Err(Error(format!("digest hex invalid: {body}")));
            };
            let Some(l) = hex_value(lo) else {
                return Err(Error(format!("digest hex invalid: {body}")));
            };
            out[i] = (h << 4) | l;
        }
        Ok(Digest(out))
    }
}

impl From<Digest> for String {
    fn from(d: Digest) -> Self {
        d.to_string()
    }
}

/// hex 字符取值；表外字面即 `None`（fail-closed，不静默吞）。
fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// ---------------------------------------------------------------------------

/// 回合**记录态**：三态互斥；中止原因随 `Aborted` 载荷走，不另设 `abort_reason` 字段。
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum State {
    /// 回合已开未提交。
    Open,
    /// 回合已提交。
    Committed,
    /// 回合已中止，原因在载荷里。
    Aborted {
        /// 中止原因。
        reason: Abort,
    },
}

/// 回合类：五档闭集。
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum Class {
    /// 常规回合。
    Regular,
    /// 反应回合。
    Reaction,
    /// 增益回合。
    Boost,
    /// 导演回合。
    Director,
    /// 旁观回合。
    Attendee,
}

/// 回合**状态机**闭集：与 [`State`] 是两个不同的闭集，混用编译不过。
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum Stage {
    /// 无活动回合。
    Idle,
    /// 回合进行中。
    Open {
        /// 本回合的类。
        class: Class,
    },
    /// 回合已中止。
    Aborted {
        /// 中止原因。
        reason: Abort,
    },
}

/// 中止原因闭集：`State::Aborted` 与 `Stage::Aborted` 载荷的共同类型。
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum Abort {
    /// 预算闸拒收。
    Budget,
    /// 上游拒绝。
    Rejected,
    /// 被取消令牌打断。
    Interrupted,
}

/// 五组件序闭集：与总纲 §7.4 的五组件序同名，是唯一一份组件词面。
///
/// 组件序由 `crate::engine::schedule::component_order` 给出（L2 → L1 方向合法）。
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum Part {
    /// 感知组件。
    Perceive,
    /// 判定组件（唯一 LLM 位点）。
    Judge,
    /// 行动组件。
    Act,
    /// 结算组件。
    Settle,
    /// 反思组件。
    Reflect,
}

/// 组件跳过原因闭集。
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum Why {
    /// 预算闸拒收。
    Budget,
    /// 该组件被配置关闭。
    Disabled,
    /// 本回合不适用。
    NotApplicable,
}

/// 跳过明细行：哪个组件因何跳过。
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Skipped {
    /// 被跳过的组件。
    pub id: Part,
    /// 跳过原因。
    pub why: Why,
}

/// 回合记录：14 字段（总纲 §7.3）。
///
/// 字段面全 `pub`：生产方 `world::asm::turn` 写，消费方 `app` 读。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Turn {
    /// 回合记录态。
    pub state: State,
    /// 回合类。
    pub turn_class: Class,
    /// 回合号（只由 `commit_turn` 推进）。
    pub turn: i64,
    /// 本回合推进的小时数。
    pub hours_advanced: f64,
    /// 本回合产生的 eid 列表（中止时即已产出的 eid）。
    pub eids: Vec<i64>,
    /// 诊断字段，不参与章节切分。
    pub is_tension: bool,
    /// 计划事件的形状指纹；回合已开但未生成计划时为 `None`。
    pub plan_digest: Option<Digest>,
    /// 跑过的组件。
    pub components_ran: Vec<Part>,
    /// 跳过的组件明细。
    pub components_skipped: Vec<Skipped>,
    /// 本回合可用判定槽总数。
    pub llm_slots: u32,
    /// 被预算闸拒掉的次数。
    pub llm_slots_denied: u32,
    /// 回合推进前的世界小时（审计用）；未知时缺失。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hour_before: Option<f64>,
    /// 推进后的世界小时；未知时缺失。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hour_after: Option<f64>,
    /// ISO-8601 秒精度墙钟，仅审计，不参与任何判据。
    pub wall_iso: String,
}

/// 回合记录的唯一不变式校验器：`hour_after == hour_before + hours_advanced`
/// （含跨午夜 24 小时取模推进）。
///
/// 浮点口径：用 `1e-9` 的绝对容差比对（小时尺度上的浮点加法误差远小于此；`NaN` 一律拒收）。
/// 「中止原因与状态不匹配」由类型排除——原因在 [`State::Aborted`] 的载荷里。
pub fn validate_turn_record(r: &Turn) -> Result<(), Error> {
    use crate::schema::tuning::EPS;
    match (r.hour_before, r.hour_after) {
        (None, None) => Ok(()),
        (Some(before), Some(after)) => {
            let direct = (after - (before + r.hours_advanced)).abs();
            let wrapped_ok = r.hours_advanced >= 0.0
                && (0.0..24.0).contains(&before)
                && (0.0..24.0).contains(&after)
                && ((before + r.hours_advanced).rem_euclid(24.0) - after).abs() <= EPS;
            if direct <= EPS || wrapped_ok {
                Ok(())
            } else {
                Err(Error(format!(
                    "turn hour mismatch: hour_before={before} hours_advanced={} hour_after={after}",
                    r.hours_advanced
                )))
            }
        }
        _ => Err(Error(
            "turn hour pair must be both known or both unknown".into(),
        )),
    }
}

// ---------------------------------------------------------------------------
// ---------------------------------------------------------------------------

/// 时间词：`turn` / `hour` / `tick` 三键 + 可选 `day`（2026-12-15 扩键）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct When {
    /// 回合号。
    pub turn: i64,
    /// 日内小时数；未知时缺失（不用 0 代替）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hour: Option<f64>,
    /// 时钟刻。
    pub tick: i64,
    /// 世界日序（0 起）；未知时缺失（不用 0 代替——本轮之前的旧档与无日证据的
    /// 抽取产物皆不写此键，缺席是诚实信号）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub day: Option<u32>,
}

impl When {
    /// fail-closed 校验：`turn >= 0`、`tick >= 0`、`hour ∈ [0.0, 24.0]`。
    pub fn validate(&self) -> Result<(), Error> {
        if self.turn < 0 {
            return Err(Error(format!("when.turn must be >= 0, got {}", self.turn)));
        }
        if self.tick < 0 {
            return Err(Error(format!("when.tick must be >= 0, got {}", self.tick)));
        }
        if let Some(hour) = self.hour
            && !(0.0..=HOURS_PER_DAY).contains(&hour)
        {
            return Err(Error(format!(
                "when.hour must be within [0.0, 24.0], got {hour}"
            )));
        }
        // `day` 的 u32 类型即其全部校验（非负由类型强制），无需另闸。
        Ok(())
    }
}

/// 原子行：恰九键。
///
/// `type` 是读侧 `String`（写侧闭集在 `consts::Type`），表外值由 [`Atom::validate`] 报 `Err`。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Atom {
    /// 原子编号（与 `Edge.src` / `Edge.dst` 同一 id 空间）。
    pub aid: i64,
    /// 原子类（serde 名 `type`；`type` 是 Rust 关键字，故字段名取 `kind`）。
    #[serde(rename = "type")]
    pub kind: String,
    /// 主体。
    pub who: String,
    /// 时间词。
    pub when: When,
    /// 地点（serde 名 `where`；Rust 侧用原始标识符 `r#where`）。
    pub r#where: String,
    /// 内容。
    pub content: String,
    /// 前序原子。
    pub prev: Option<i64>,
    /// 证据原子。
    pub evidence: Vec<i64>,
    /// 标签。
    pub tags: Vec<String>,
}

impl Atom {
    /// fail-closed 校验：`type` ∈ `ATOM_TYPES` 闭集；嵌套的时间词同样过 [`When::validate`]。
    pub fn validate(&self) -> Result<(), Error> {
        if !ATOM_TYPES.contains(&self.kind.as_str()) {
            return Err(Error(format!("atom type out of set: {}", self.kind)));
        }
        self.when.validate()
    }
}

/// 边行：恰四键。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Edge {
    /// 起点（与 `Atom.aid` 同一 id 空间）。
    pub src: i64,
    /// 终点。
    pub dst: i64,
    /// 边关系（读侧 `String`；写侧闭集在 `consts::Bond`）。
    pub rel: String,
    /// 置信度。
    pub conf: f64,
}

impl Edge {
    /// fail-closed 校验：`src != dst`；`conf ∈ [0.0, 1.0]`；`rel` ∈ 边关系闭集。
    pub fn validate(&self) -> Result<(), Error> {
        if self.src == self.dst {
            return Err(Error(format!(
                "edge src must differ from dst, both are {}",
                self.src
            )));
        }
        if !(0.0..=1.0).contains(&self.conf) {
            return Err(Error(format!(
                "edge conf must be within [0.0, 1.0], got {}",
                self.conf
            )));
        }
        if !EDGE_RELS.contains(&self.rel.as_str()) {
            return Err(Error(format!("edge rel out of set: {}", self.rel)));
        }
        Ok(())
    }
}

/// 事件行：恰十一键。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Event {
    /// 事件序号，流件只增。
    pub eid: i64,
    /// 事件种类（读侧 `String`；写侧闭集在 `consts::Axis`，六值）。
    pub kind: String,
    /// 参与者，非空。
    pub who: Vec<String>,
    /// 发生时刻。
    pub when: When,
    /// 地点（serde 名 `where`；Rust 侧用原始标识符 `r#where`）。
    pub r#where: String,
    /// 描述，非空。
    pub text: String,
    /// 因果源事件。
    pub cause_eid: Option<i64>,
    /// 后继事件；落盘恒空。
    pub successors: Vec<i64>,
    /// 依赖事件。
    pub dependencies: Vec<i64>,
    /// 是否重大；原文无依据时缺失，不默认为 false。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_major: Option<bool>,
    /// 是否死亡；存在时必须与 `kind` 的推论一致，缺失时不判。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub death: Option<bool>,
}

impl Event {
    /// fail-closed 校验：`kind` ∈ 六值闭集；`who` / `text` 非空；`death` 与 `kind` 推论一致；
    /// `successors` 落盘恒空；嵌套的时间词同样过 [`When::validate`]。
    pub fn validate(&self) -> Result<(), Error> {
        if !EVENT_KINDS.contains(&self.kind.as_str()) {
            return Err(Error(format!("event kind out of set: {}", self.kind)));
        }
        if self.who.is_empty() || self.who.iter().any(|who| who.trim().is_empty()) {
            return Err(Error(format!("event {} has empty who", self.eid)));
        }
        if self.text.is_empty() {
            return Err(Error(format!("event {} has empty text", self.eid)));
        }
        if !self.successors.is_empty() {
            return Err(Error(format!(
                "event {} successors must be empty on disk",
                self.eid
            )));
        }
        let death_implied = self.kind == "death" || self.kind == "remove";
        if self.death.is_some_and(|death| death != death_implied) {
            return Err(Error(format!(
                "event {} death flag inconsistent with kind {}",
                self.eid, self.kind
            )));
        }
        self.when.validate()
    }
}

/// 状态条目行：恰四键。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    /// 条目值。
    pub value: serde_json::Value,
    /// 条目类型（四值闭集：`scalar` / `list` / `bool` / `map`）。
    pub etype: String,
    /// 修订号。
    pub rev: i64,
    /// 最后写入该条目的原子。
    pub last_aid: Option<i64>,
}

impl Entry {
    /// fail-closed 校验：`etype` ∈ 四值闭集；`etype` 与 `value` 的实际形状一致。
    pub fn validate(&self) -> Result<(), Error> {
        if !ENTRY_TYPES.contains(&self.etype.as_str()) {
            return Err(Error(format!("entry etype out of set: {}", self.etype)));
        }
        let shape_ok = match self.etype.as_str() {
            "scalar" => self.value.is_number() || self.value.is_string(),
            "list" => self.value.is_array(),
            "bool" => self.value.is_boolean(),
            "map" => self.value.is_object(),
            _ => false,
        };
        if shape_ok {
            Ok(())
        } else {
            Err(Error(format!(
                "entry value shape mismatch for etype {}",
                self.etype
            )))
        }
    }
}

/// 世界状态快照：恰五键。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Snapshot {
    /// 契约版本（须等于 `SCHEMA_VERSION`）。
    pub version: i64,
    /// 回合号。
    pub turn: i64,
    /// 日内小时数；未知时缺失。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hour: Option<f64>,
    /// 时钟刻。
    pub tick: i64,
    /// 状态条目表（键为条目名）。
    pub entries: BTreeMap<String, Entry>,
}

impl Snapshot {
    /// fail-closed 校验：`version == SCHEMA_VERSION`；时间面与 [`When`] 同口径
    /// （`turn >= 0`、`tick >= 0`、`hour ∈ [0.0, 24.0]`）；`entries` 是对象（serde 面上即 `Map`）。
    pub fn validate(&self) -> Result<(), Error> {
        if self.version != SCHEMA_VERSION {
            return Err(Error(format!(
                "snapshot version mismatch: got={}, want={SCHEMA_VERSION}",
                self.version
            )));
        }
        if self.turn < 0 {
            return Err(Error(format!(
                "snapshot.turn must be >= 0, got {}",
                self.turn
            )));
        }
        if self.tick < 0 {
            return Err(Error(format!(
                "snapshot.tick must be >= 0, got {}",
                self.tick
            )));
        }
        if let Some(hour) = self.hour
            && !(0.0..=HOURS_PER_DAY).contains(&hour)
        {
            return Err(Error(format!(
                "snapshot.hour must be within [0.0, 24.0], got {hour}"
            )));
        }
        Ok(())
    }
}

/// 断点档：恰八键。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Checkpoint {
    /// 契约版本（须等于 `SCHEMA_VERSION`）。
    pub version: i64,
    /// 生产者标识。
    pub producer: String,
    /// 世代号。
    pub generation: i64,
    /// 轮次号。
    pub round_no: i64,
    /// 建档墙钟（ISO-8601）。
    pub created_wall: String,
    /// 分区内容（键 ⊆ `PARTITIONS`）。
    pub partitions: BTreeMap<String, serde_json::Value>,
    /// 本档头指纹。
    pub head_fingerprint: Digest,
    /// 上一档头指纹（接上一快照的 `head_fingerprint`）。
    pub prev_fingerprint: Digest,
}

impl Checkpoint {
    /// fail-closed 校验：`version == SCHEMA_VERSION`；`partitions` 的键 ⊆ `PARTITIONS`（12 值）。
    ///
    /// 两枚指纹的**成链**关系（`prev_fingerprint` 接上一快照的 `head_fingerprint`）是跨对象关系，
    /// 单个 `Checkpoint` 自证不了，由生产方（`crate::store::checkpoint::save`）写档时比对，
    /// 判据落在 `kernel_store` 的 `tests/checkpoint_chain.rs`；本校验器只校版本与分区键。
    pub fn validate(&self) -> Result<(), Error> {
        if self.version != SCHEMA_VERSION {
            return Err(Error(format!(
                "checkpoint version mismatch: got={}, want={SCHEMA_VERSION}",
                self.version
            )));
        }
        for key in self.partitions.keys() {
            if !PARTITIONS.contains(&key.as_str()) {
                return Err(Error(format!("checkpoint partition out of set: {key}")));
            }
        }
        Ok(())
    }
}

/// id newtype：与 `Edge.src` / `Edge.dst` / `Atom.aid` 同一 id 空间，不是另起一套编号。
///
/// 转换面只有两个方法：[`Id::new`] 与 [`Id::get`]。
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize)]
pub struct Id(
    /// id 值。
    pub i64,
);

impl Id {
    /// 构造 id。
    #[must_use]
    pub fn new(id: i64) -> Id {
        Id(id)
    }

    /// 取回 id。
    #[must_use]
    pub fn get(self) -> i64 {
        self.0
    }
}

/// 一次流件扫描的结果面（总纲 §11.4.11）。
///
/// 字段全 `pub`：生产方 `kernel_store` 与消费方 `app` 都要读。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Report {
    /// 扫到的行数。
    pub scanned: u64,
    /// 坏行数。
    pub corrupt: u64,
    /// 首个坏字节偏移（无坏行时为 `None`）。
    pub first_bad_byte_offset: Option<usize>,
}
