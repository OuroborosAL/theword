//! 素材包契约面：`Pack` v1 的 12 键顶层、五张行闭集与 13 条 fail-closed 闸。
//!
//! 命名纪律：本模块自带 `Kind`（五值：素材流）、`Domain`（四值：世界域）、`Report`（六字段：
//! 读面报告）三个类型，与 `crate::schema::model::Kind`（十三类原子闭集）、`crate::schema::consts::Domain`（两值
//! 推理域）、`crate::schema::model::Report`（四字段：扫描面）**同名不同物**：跨处引用一律写限定路径，
//! 本模块内不裸导入它们。
//!
//! 落盘面：`Pack` 与全部行类型带 `#[serde(deny_unknown_fields)]`——多余键在反序列化期即被拒
//! （闸 1），其余十二条闸由 [`Pack::validate`] 承担。

use std::num::NonZeroU32;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::schema::consts::{Axis, SCHEMA_VERSION};
use crate::schema::model::{Atom, Digest, Edge, Event, Snapshot, When};

// 焦虑四值闭集：落盘串是既有的四值中文词面（规格 §3 `material_pack.rs` 的逐变体 `serde(rename)`）。
// 注：闭集由 `wire_closed_set!` 展开，枚举与其变体的文档由宏内 `#[doc]` 生成；宏调用处
// 挂 `///` 会被 rustdoc 判为「宏调用不生成文档」而报 unused_doc_comment，故此处用普通注释。
crate::wire_closed_set!(Anxiety {
    Calm => "无",
    Uneasy => "现实",
    Anxious => "神经症",
    Panic => "道德",
});

// 素材行种类闭集（五值）：角色 / 事件 / 边 / 原子 / 回合槽。
crate::wire_closed_set!(Stream {
    Agent => "Agent",
    Event => "Event",
    Edge => "Edge",
    Atom => "Atom",
    Slot => "Slot",
});

// 读面结局三值闭集。
//
// 待定口径：契约表 `01-契约与错误面.md:366` 写「`Rejected` 必须带非空原因，不静默」，但同表的
// 类型面与规格 §3 的代码块都把 `Outcome` 定为三个**无载荷**变体，且 `Report` 的六键面没有承载
// 原因的位置。本件按规格代码块落无载荷变体；「非空原因」待总纲补齐字段后再落（不擅自加字段）。
crate::wire_closed_set!(Outcome {
    Ok => "Ok",
    Degraded => "Degraded",
    Rejected => "Rejected",
});

// 素材流闭集（五值）：`Report.stream` 与 `Rel::kind` 的取值域。
crate::wire_closed_set!(Kind {
    Atoms => "Atoms",
    Edges => "Edges",
    Events => "Events",
    State => "State",
    Checkpoint => "Checkpoint",
});

// 世界域闭集（四值）：关系 / 经济 / 日程 / 状态。
crate::wire_closed_set!(Domain {
    Relationship => "Relationship",
    Economy => "Economy",
    Schedule => "Schedule",
    State => "State",
});

// 生产方权威闭集（四值）：`Pack.producer` 与角色行的两处权威字段共用同一闭集。
// `Speculative` 是 novel 弧线预演（arc_rehearsal）产出的权威位（参照实现 storygen/arc_rehearsal.py:29 的 "speculative"）。
crate::wire_closed_set!(Authority {
    Simulation => "Simulation",
    Deconstruct => "Deconstruct",
    Speculative => "speculative",
    Absent => "Absent",
});

/// 顶层键面（12 键）：闸 1 的判据与形状指纹（闸 3）的基准。
const TOP_KEYS: [&str; 12] = [
    "version",
    "producer",
    "contract_digest",
    "material_digest",
    "clock",
    "world_state",
    "agents",
    "events",
    "edges",
    "atoms",
    "log_tail",
    "index",
];

/// 角色行键面（16 键）：闸 10 的判据（`Persona` / `Needs` 的子键面另有两张表）。
const ROW_KEYS: [&str; 16] = [
    "name",
    "alive",
    "location",
    "needs",
    "anxiety",
    "aggression",
    "persona",
    "goals",
    "psyche",
    "orders",
    "reflections",
    "trajectory",
    "debts",
    "whispers",
    "state_authority",
    "psyche_authority",
];

/// 驱力键面（4 键）：闸 10 的子判据之一。
/// 角色行必填键（12 键）：缺失即拒收。数值与人格字段不在此列，见 [`ROW_OPTIONAL_KEYS`]。
const ROW_REQUIRED_KEYS: [&str; 12] = [
    "name",
    "alive",
    "location",
    "goals",
    "psyche",
    "orders",
    "reflections",
    "trajectory",
    "debts",
    "whispers",
    "state_authority",
    "psyche_authority",
];

/// 角色行可选键（4 键）：数值与人格由推演过程产生，原文无依据时缺失，不编造。
const ROW_OPTIONAL_KEYS: [&str; 4] = ["needs", "anxiety", "aggression", "persona"];

const NEEDS_KEYS: [&str; 4] = [
    "libido_supply",
    "narcissistic_supply",
    "safety",
    "superego_pressure",
];

/// 人格必填键面（6 键）：闸 10 的子判据之二。
const PERSONA_KEYS: [&str; 6] = [
    "freud.id",
    "freud.core_conflict",
    "freud.defenses",
    "jung.archetype",
    "jung.individuation_stage",
    "consistency_rules",
];

/// 人格可选键面（2 键）：闸 10 的子判据之二（可选键缺省视为 `None`）。
const PERSONA_OPTIONAL_KEYS: [&str; 2] = ["freud.superego", "jung.shadow"];

/// 素材包错误面：十三条闸各一个变体 + 四个非闸变体。
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// 闸 1：多余键。
    #[error("unexpected key(s): {extra:?}")]
    Shape {
        /// 多余键名。
        extra: Vec<String>,
    },
    /// 闸 2：契约版本漂移。
    #[error("version mismatch: got={got}, want={want}")]
    VersionMismatch {
        /// 收到的版本号。
        got: i64,
        /// 期望的版本号。
        want: i64,
    },
    /// 闸 3：形状指纹不符。
    #[error("contract digest mismatch: got={got:?}, want={want:?}")]
    ContractDigestMismatch {
        /// 包内记录的形状指纹。
        got: Digest,
        /// 期望的形状指纹。
        want: Digest,
    },
    /// 闸 4：内容指纹不符。
    #[error("material digest mismatch: got={got:?}, want={want:?}")]
    MaterialDigestMismatch {
        /// 包内记录的内容指纹。
        got: Digest,
        /// 期望的内容指纹。
        want: Digest,
    },
    /// 闸 5：事件行不合法。
    #[error("bad event row: eid={eid}")]
    BadEventRow {
        /// 坏行的事件号。
        eid: i64,
    },
    /// 闸 6：边行不合法。
    #[error("bad edge row: src={src}, dst={dst}")]
    BadEdgeRow {
        /// 坏边的源事件号。
        src: i64,
        /// 坏边的目标事件号。
        dst: i64,
    },
    /// 闸 7：原子行不合法。
    #[error("bad atom row: aid={aid}")]
    BadAtomRow {
        /// 坏行的原子号。
        aid: i64,
    },
    /// 闸 8：状态面不合法。
    #[error("bad world state: field={field}")]
    BadWorldState {
        /// 状态面里越界的字段名。
        field: &'static str,
    },
    /// 闸 9：钟与状态不同步。
    #[error("clock/state mismatch: field={field}")]
    ClockStateMismatch {
        /// 不同步的钟键（`turn` / `hour` / `tick`）。
        field: &'static str,
    },
    /// 闸 10：角色行形状漂移。
    #[error("agent row shape mismatch: name={name}")]
    AgentRowShape {
        /// 形状漂移的角色名。
        name: String,
    },
    /// 闸 11：`log_tail` 与事件投影不等（`log_tail` 不许成为第二真源）。
    #[error("gate mismatch: {why}")]
    GateMismatch {
        /// 失配原因。
        why: String,
    },
    /// 闸 12：索引与内容不自洽。
    #[error("index inconsistent: field={field}")]
    IndexInconsistent {
        /// 不自洽的索引字段名。
        field: &'static str,
    },
    /// 闸 13：读面报告不自洽。
    #[error("read report mismatch: stream={stream:?}")]
    ReadReportMismatch {
        /// 失配的素材流。
        stream: Kind,
    },
    /// 字段缺失（非闸）。
    #[error("missing field: {field}")]
    Missing {
        /// 缺失的字段名。
        field: &'static str,
    },
    /// 缺档（非闸）。
    #[error("missing file: {path}")]
    MissingFile {
        /// 缺失的档路径。
        path: PathBuf,
    },
    /// 坏档（非闸）。
    #[error("bad file: {path}")]
    BadFile {
        /// 损坏的档路径。
        path: PathBuf,
    },
    /// 行越集（非闸）。
    #[error("kind out of set: {kind}")]
    KindOutOfSet {
        /// 越集的串。
        kind: String,
    },
}

/// 角色行（16 键）。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Row {
    /// 角色名。
    pub name: String,
    /// 是否在世。
    pub alive: bool,
    /// 所在场所。
    pub location: String,
    /// 驱力面。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub needs: Option<Needs>,
    /// 焦虑档。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anxiety: Option<Anxiety>,
    /// 攻击性。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aggression: Option<f64>,
    /// 人格面。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub persona: Option<Persona>,
    /// 目标面。
    pub goals: Vec<String>,
    /// 心理面（自由 JSON）。
    pub psyche: Value,
    /// 命令面。
    pub orders: Vec<String>,
    /// 反思面。
    pub reflections: Vec<String>,
    /// 轨迹面。
    pub trajectory: Vec<String>,
    /// 债务面。
    pub debts: Vec<Debt>,
    /// 低语面。
    pub whispers: Vec<String>,
    /// 状态面权威。
    pub state_authority: Authority,
    /// 心理面权威。
    pub psyche_authority: Authority,
}

/// 驱力面（4 键）：键集恰为四值闭集。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Needs {
    /// 力比多供给。
    pub libido_supply: f64,
    /// 自恋供给。
    pub narcissistic_supply: f64,
    /// 安全感。
    pub safety: f64,
    /// 超我压力。
    pub superego_pressure: f64,
}

/// 人格面：6 必填 + 2 可选。
///
/// Rust 字段名取键名的扁平形式（`.` 记作 `_`），序列化键由逐字段 `serde(rename)` 还原为带点的
/// 原键；两个可选字段是 `Option<T>`，缺省视为 `None`。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Persona {
    /// 弗洛伊德轴：个体标识。
    #[serde(rename = "freud.id")]
    pub freud_id: String,
    /// 弗洛伊德轴：核心冲突。
    #[serde(rename = "freud.core_conflict")]
    pub freud_core_conflict: String,
    /// 弗洛伊德轴：防御机制。
    #[serde(rename = "freud.defenses")]
    pub freud_defenses: Vec<String>,
    /// 荣格轴：原型。
    #[serde(rename = "jung.archetype")]
    pub jung_archetype: String,
    /// 荣格轴：个体化阶段。
    #[serde(rename = "jung.individuation_stage")]
    pub jung_individuation_stage: String,
    /// 一致性规则。
    pub consistency_rules: Vec<String>,
    /// 弗洛伊德轴：超我（可选）。
    #[serde(
        rename = "freud.superego",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub freud_superego: Option<String>,
    /// 荣格轴：阴影（可选）。
    #[serde(
        rename = "jung.shadow",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub jung_shadow: Option<String>,
}

/// 债务行（3 键）。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Debt {
    /// 债务人。
    pub who: String,
    /// 债额。
    pub amount: f64,
    /// 缘由。
    pub reason: String,
}

/// 回合槽（6 键）：`turn` / `hour` / `actions` / `dialogue` / `non_dialogue_events` / `applied`。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Slot {
    /// 回合号。
    pub turn: i64,
    /// 该回合的钟点（取该回合最后一个事件的钟点；未知时缺失）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hour: Option<f64>,
    /// 动作面。
    pub actions: Vec<Tick>,
    /// 对话面。
    pub dialogue: Vec<Tick>,
    /// 非对话事件面。
    pub non_dialogue_events: Vec<Tick>,
    /// 角色行应用面（投影只吃事件，故恒空；见 [`project_log_tail`] 的说明）。
    pub applied: Vec<Row>,
}

impl Slot {
    /// 导演视图：按「动作 → 对话 → 非对话事件」的次序给出各行文本。
    pub fn director_view(&self) -> impl Iterator<Item = &str> {
        self.actions
            .iter()
            .chain(self.dialogue.iter())
            .chain(self.non_dialogue_events.iter())
            .map(|tick| tick.text.as_str())
    }
}

/// 槽内事件行（4 键）：`who` / `kind` / `text` / `eid`。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tick {
    /// 主体（多主体事件取首个主体）。
    pub who: String,
    /// 事件类（读侧串）。
    pub kind: String,
    /// 事件句。
    pub text: String,
    /// 事件号。
    pub eid: i64,
}

/// 因果边行（4 键）：`kind` / `from_eid` / `to_eid` / `detail`。
///
/// 规格的键面表把这一行误写成 `Row`（与 16 键角色行同名），代码块（§3 `material_pack.rs`）写的是
/// `Rel`；本件按代码块落 `Rel`。`kind` 取本模块的 [`Kind`]（五值：素材流）——规格 §3 的代码块
/// 在这一行写的就是 `Kind`。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rel {
    /// 边种类。
    pub kind: Kind,
    /// 源事件号。
    pub from_eid: i64,
    /// 目标事件号。
    pub to_eid: i64,
    /// 边细节。
    pub detail: String,
}

/// 索引面（13 键）。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Index {
    /// 角色行数。
    pub n_agents: u32,
    /// 事件行数。
    pub n_events: u32,
    /// 边行数。
    pub n_edges: u32,
    /// 原子行数。
    pub n_atoms: u32,
    /// 回合数（素材里去重的回合数；截断时 `log_tail` 更短）。
    pub n_turns: u32,
    /// 起始回合号。
    pub turn_from: i64,
    /// 结束回合号。
    pub turn_to: i64,
    /// 起始事件号。
    pub eid_from: i64,
    /// 结束事件号。
    pub eid_to: i64,
    /// 每回合槽上限（`None` = 不截断；`Some(0)` 不可构造）。
    pub per_turn: Option<NonZeroU32>,
    /// 尾部是否被截断。
    pub truncated: bool,
    /// 投影丢失面。
    pub unmapped: Vec<Field>,
    /// 读面报告。
    pub read_reports: Vec<Report>,
}

/// 投影丢失明细（3 键）：`row` / `field` / `count`。
///
/// `field` 是 `&'static str`：`&'static str` 没有 serde 的 `Deserialize` 实现，故本类型手写
/// `Deserialize`——落盘串映射回角色行 16 键闭集里的静态名（[`ROW_KEYS`]），未知键名一律拒收。
#[derive(Clone, Debug, Serialize)]
pub struct Field {
    /// 角色行。
    pub row: Row,
    /// 丢失的字段名。
    pub field: &'static str,
    /// 丢失次数。
    pub count: u32,
}

impl<'de> Deserialize<'de> for Field {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        /// 落盘形态：`field` 先收成 `String`，再映射回角色行键面里的静态名。
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Raw {
            /// 角色行。
            row: Row,
            /// 丢失的字段名（落盘串）。
            field: String,
            /// 丢失次数。
            count: u32,
        }

        let raw = Raw::deserialize(deserializer)?;
        let Some(field) = ROW_KEYS
            .iter()
            .copied()
            .find(|key| *key == raw.field.as_str())
        else {
            return Err(<D::Error as serde::de::Error>::custom(format!(
                "unknown row field: {}",
                raw.field
            )));
        };
        Ok(Field {
            row: raw.row,
            field,
            count: raw.count,
        })
    }
}

/// 读面报告（6 键）：`stream` / `path` / `ok` / `degraded` / `rejected` / `outcome`。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Report {
    /// 素材流。
    pub stream: Kind,
    /// 档路径。
    pub path: String,
    /// 正常行数。
    pub ok: u32,
    /// 降级行数。
    pub degraded: u32,
    /// 拒收行数。
    pub rejected: u32,
    /// 读面结局。
    pub outcome: Outcome,
}

/// 素材包（12 键顶层闭集）：字段全私有 + `deny_unknown_fields`。
///
/// 两条构造路径：生产方 `crate::store::pack_export` 用 [`Pack::new`] 逐键装配（字段私有 ⇒ 生产方
/// 拿不到构造入口之外的写路径），消费方用 [`Pack::from_file`] / [`Pack::from_json`] 从落盘档读入；
/// 闸 1 因此在反序列化期即拦下多余键。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pack {
    /// 契约版本（闸 2：必须等于 [`SCHEMA_VERSION`]）。
    version: i64,
    /// 生产方（`Authority` 三值闭集，与角色行的两处权威字段同一闭集）。
    producer: Authority,
    /// 形状指纹（闸 3）。
    contract_digest: Digest,
    /// 内容指纹（闸 4）。
    material_digest: Digest,
    /// 装配时刻（`turn` / `hour` / `tick`）。
    clock: When,
    /// 状态面。
    world_state: Snapshot,
    /// 角色行。
    agents: Vec<Row>,
    /// 事件行。
    events: Vec<Event>,
    /// 边行。
    edges: Vec<Edge>,
    /// 原子行。
    atoms: Vec<Atom>,
    /// 回合槽（闸 11：必须是事件投影的纯函数，不许成为第二真源）。
    log_tail: Vec<Slot>,
    /// 索引面。
    index: Index,
}

impl Pack {
    /// 逐键装配素材包（12 键顶层闭集的唯一 `pub` 构造入口）。
    ///
    /// 两枚指纹由本函数按本模块的唯一口径算出（形状指纹走契约面的键面，内容指纹走四张内容行面）
    /// ——生产方与校验方因此不可能算出不同的值。
    #[expect(
        clippy::too_many_arguments,
        reason = "装配入口按规格固定十参：12 键顶层闭集逐键装配，拆成子结构会引入第二份键表"
    )]
    pub fn new(
        version: i64,
        producer: Authority,
        clock: When,
        world_state: Snapshot,
        agents: Vec<Row>,
        events: Vec<Event>,
        edges: Vec<Edge>,
        atoms: Vec<Atom>,
        log_tail: Vec<Slot>,
        index: Index,
    ) -> Result<Self, Error> {
        let contract_digest = contract_digest()?;
        let material_digest = material_digest(&agents, &events, &edges, &atoms)?;
        Ok(Pack {
            version,
            producer,
            contract_digest,
            material_digest,
            clock,
            world_state,
            agents,
            events,
            edges,
            atoms,
            log_tail,
            index,
        })
    }

    /// 从落盘 JSON 文本读入素材包：多余键（闸 1）、缺键、坏档与越集值都在此收成 [`Error`]。
    pub fn from_json(path: &Path, text: &str) -> Result<Self, Error> {
        let value: Value = serde_json::from_str(text).map_err(|_err| Error::BadFile {
            path: path.to_path_buf(),
        })?;
        // 闸 1：顶层多余键。
        if let Some(object) = value.as_object() {
            let extra: Vec<String> = object
                .keys()
                .filter(|key| !TOP_KEYS.contains(&key.as_str()))
                .cloned()
                .collect();
            if !extra.is_empty() {
                return Err(Error::Shape { extra });
            }
            // 缺键：顶层 12 键闭集。
            for key in TOP_KEYS {
                if !object.contains_key(key) {
                    return Err(Error::Missing { field: key });
                }
            }
        }
        // 闸 10：角色行形状漂移（多余键 / 缺键 / 子键面漂移）。
        if let Some(agents) = value.get("agents").and_then(Value::as_array) {
            for agent in agents {
                check_agent_shape(agent)?;
            }
        }
        serde_json::from_value(value).map_err(|err| classify_deserialize_error(&err, path))
    }

    /// 从落盘档读入素材包：缺档 → [`Error::MissingFile`]，坏档 → [`Error::BadFile`]。
    pub fn from_file(path: &Path) -> Result<Self, Error> {
        if !path.exists() {
            return Err(Error::MissingFile {
                path: path.to_path_buf(),
            });
        }
        let text = std::fs::read_to_string(path).map_err(|_| Error::BadFile {
            path: path.to_path_buf(),
        })?;
        Self::from_json(path, &text)
    }

    /// 契约版本号。
    #[must_use]
    pub fn version(&self) -> i64 {
        self.version
    }

    /// 生产方。
    #[must_use]
    pub fn producer(&self) -> Authority {
        self.producer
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

    /// 装配时刻。
    #[must_use]
    pub fn clock(&self) -> &When {
        &self.clock
    }

    /// 状态面。
    #[must_use]
    pub fn world_state(&self) -> &Snapshot {
        &self.world_state
    }

    /// 角色行。
    #[must_use]
    pub fn agents(&self) -> &[Row] {
        &self.agents
    }

    /// 事件行。
    #[must_use]
    pub fn events(&self) -> &[Event] {
        &self.events
    }

    /// 边行。
    #[must_use]
    pub fn edges(&self) -> &[Edge] {
        &self.edges
    }

    /// 原子行。
    #[must_use]
    pub fn atoms(&self) -> &[Atom] {
        &self.atoms
    }

    /// 回合槽。
    #[must_use]
    pub fn log_tail(&self) -> &[Slot] {
        &self.log_tail
    }

    /// 索引面。
    #[must_use]
    pub fn index(&self) -> &Index {
        &self.index
    }

    /// 十三闸逐条校验：任一条不满足即 `Err`，不返回半截结论。
    ///
    /// 闸序：闸 2 版本 → 闸 3 形状指纹 → 闸 4 内容指纹 → 闸 5/6/7 三流件行 → 闸 8 状态面 →
    /// 闸 9 钟与状态同步 → 闸 10 角色行形状 → 闸 11 `log_tail` 单真源 → 闸 12 索引自洽 →
    /// 闸 13 读面报告自洽。闸 1 由 `deny_unknown_fields` 在反序列化期承担（不占本函数首行）。
    pub fn validate(&self) -> Result<(), Error> {
        // 闸 2：契约版本。
        if self.version != SCHEMA_VERSION {
            return Err(Error::VersionMismatch {
                got: self.version,
                want: SCHEMA_VERSION,
            });
        }

        // 闸 3：形状指纹。
        let want_contract = contract_digest()?;
        if self.contract_digest != want_contract {
            return Err(Error::ContractDigestMismatch {
                got: self.contract_digest,
                want: want_contract,
            });
        }

        // 闸 4：内容指纹。
        let want_material = material_digest(&self.agents, &self.events, &self.edges, &self.atoms)?;
        if self.material_digest != want_material {
            return Err(Error::MaterialDigestMismatch {
                got: self.material_digest,
                want: want_material,
            });
        }

        // 闸 5 / 6 / 7：三流件逐行过各自的 fail-closed 校验器。
        for event in &self.events {
            event
                .validate()
                .map_err(|_| Error::BadEventRow { eid: event.eid })?;
        }
        for edge in &self.edges {
            edge.validate().map_err(|_| Error::BadEdgeRow {
                src: edge.src,
                dst: edge.dst,
            })?;
        }
        for atom in &self.atoms {
            atom.validate()
                .map_err(|_| Error::BadAtomRow { aid: atom.aid })?;
        }

        // 闸 8：状态面。
        self.world_state
            .validate()
            .map_err(|_| Error::BadWorldState {
                field: "world_state",
            })?;

        // 闸 9：钟与状态同步（三个钟键逐键比）。
        check_clock_state(&self.clock, &self.world_state)?;

        // 闸 10：角色行形状。
        for row in &self.agents {
            check_row_shape(row)?;
        }

        // 闸 11：`log_tail` 必须是事件投影的纯函数。
        let projected = project_log_tail(&self.events, self.index.per_turn);
        if canonical_bytes(&self.log_tail)? != canonical_bytes(&projected)? {
            return Err(Error::GateMismatch {
                why: String::from("log_tail != project_log_tail(events, index.per_turn)"),
            });
        }

        // 闸 12：索引与内容自洽。
        check_index(
            &self.index,
            self.agents.len(),
            self.events.len(),
            self.edges.len(),
            self.atoms.len(),
            self.log_tail.len(),
            distinct_turns(&self.events),
        )?;

        // 闸 13：读面报告自洽。
        for report in &self.index.read_reports {
            check_report(report)?;
        }

        Ok(())
    }

    /// 重放世界状态：复核状态面与钟的同步面后回吐状态面。
    pub fn replay_world_state(&self) -> Result<Snapshot, Error> {
        self.world_state
            .validate()
            .map_err(|_| Error::BadWorldState {
                field: "world_state",
            })?;
        check_clock_state(&self.clock, &self.world_state)?;
        Ok(self.world_state.clone())
    }
}

/// 形状指纹（闸 3 的比对基准）：契约面（顶层 12 键 + 各行键面）的 canonical 摘要。
fn contract_digest() -> Result<Digest, Error> {
    let mut shape = Map::new();
    shape.insert(String::from("schema_version"), Value::from(SCHEMA_VERSION));
    shape.insert(String::from("top"), keys_value(&TOP_KEYS));
    shape.insert(String::from("row"), keys_value(&ROW_KEYS));
    shape.insert(String::from("row_required"), keys_value(&ROW_REQUIRED_KEYS));
    shape.insert(String::from("row_optional"), keys_value(&ROW_OPTIONAL_KEYS));
    shape.insert(String::from("needs"), keys_value(&NEEDS_KEYS));
    shape.insert(String::from("persona"), keys_value(&PERSONA_KEYS));
    shape.insert(
        String::from("persona_optional"),
        keys_value(&PERSONA_OPTIONAL_KEYS),
    );
    let text = canonical_text(&Value::Object(shape))?;
    Ok(Digest::of_bytes(text.as_bytes()))
}

/// 内容指纹（闸 4 的比对基准）：素材内容（角色行 / 事件行 / 边行 / 原子行）的 canonical 摘要。
fn material_digest(
    agents: &[Row],
    events: &[Event],
    edges: &[Edge],
    atoms: &[Atom],
) -> Result<Digest, Error> {
    let mut content = Map::new();
    content.insert(String::from("agents"), to_value(agents)?);
    content.insert(String::from("events"), to_value(events)?);
    content.insert(String::from("edges"), to_value(edges)?);
    content.insert(String::from("atoms"), to_value(atoms)?);
    let text = canonical_text(&Value::Object(content))?;
    Ok(Digest::of_bytes(text.as_bytes()))
}

/// 事件投影：把事件流投影成回合槽（`log_tail` 的唯一真源）。
///
/// 按 `when.turn` 分组；三向分流（`Axis::Act` → 动作面 / `Axis::Speech` → 对话面 /
/// 其余 → 非对话事件面）；`per_turn` 表达尾部截断——「不截断」只有 `None` 一个值（`Some(0)` 不可
/// 构造），截断保留最后 `per_turn` 个回合。
#[must_use]
pub fn project_log_tail(events: &[Event], per_turn: Option<NonZeroU32>) -> Vec<Slot> {
    let mut slots: Vec<Slot> = Vec::new();
    for event in events {
        let turn = event.when.turn;
        let index = match slots.iter().position(|slot| slot.turn == turn) {
            Some(index) => index,
            None => {
                slots.push(Slot {
                    turn,
                    hour: event.when.hour,
                    actions: Vec::new(),
                    dialogue: Vec::new(),
                    non_dialogue_events: Vec::new(),
                    applied: Vec::new(),
                });
                slots.len() - 1
            }
        };
        let slot = &mut slots[index];
        slot.hour = event.when.hour;
        let tick = Tick {
            who: event.who.first().cloned().unwrap_or_default(),
            kind: event.kind.clone(),
            text: event.text.clone(),
            eid: event.eid,
        };
        if event.kind == Axis::Act.as_str() {
            slot.actions.push(tick);
        } else if event.kind == Axis::Speech.as_str() {
            slot.dialogue.push(tick);
        } else {
            slot.non_dialogue_events.push(tick);
        }
    }
    slots.sort_by_key(|slot| slot.turn);

    let Some(cap) = per_turn else {
        return slots;
    };
    let cap = usize::try_from(cap.get()).unwrap_or(usize::MAX);
    if slots.len() > cap {
        let keep = slots.len() - cap;
        slots.drain(..keep);
    }
    slots
}

/// 闸 9 的**单一判据**：`clock` 与 `world_state` 的三个钟键逐键相等。
///
/// `validate` 与 `replay_world_state` 共用本判据——一处规则一处实现，不各写一份。
fn check_clock_state(clock: &When, state: &Snapshot) -> Result<(), Error> {
    for (field, differs) in [
        ("turn", clock.turn != state.turn),
        ("hour", clock.hour != state.hour),
        ("tick", clock.tick != state.tick),
    ] {
        if differs {
            return Err(Error::ClockStateMismatch { field });
        }
    }
    Ok(())
}

/// 闸 10：角色行形状（16 键）与两处子键面（`Needs` 4 键、`Persona` 6 必填 ∪ 2 可选）。
fn check_row_shape(row: &Row) -> Result<(), Error> {
    let value = to_value(row)?;
    let Some(object) = value.as_object() else {
        return Err(Error::AgentRowShape {
            name: row.name.clone(),
        });
    };
    check_row_object(object, row.name.as_str())
}

/// 闸 10：落盘 JSON 里的角色行形状（供 [`Pack::from_json`] 在反序列化期用）。
fn check_agent_shape(agent: &Value) -> Result<(), Error> {
    let Some(object) = agent.as_object() else {
        return Err(Error::AgentRowShape {
            name: String::new(),
        });
    };
    let name = object
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default();
    check_row_object(object, name)
}

/// 闸 10 的**单一判据**：角色行对象（落盘 JSON 或序列化后的行）逐层比键面。
///
/// 落盘侧（[`Pack::from_json`]）与运行期侧（[`Pack::validate`]）走同一份判据——一处规则一处
/// 实现，不各写一份（两份写法迟早分叉，分叉即闸失效）。
fn check_row_object(object: &Map<String, Value>, name: &str) -> Result<(), Error> {
    let bad_shape = || Error::AgentRowShape {
        name: name.to_string(),
    };
    if object.keys().any(|key| !ROW_KEYS.contains(&key.as_str()))
        || ROW_REQUIRED_KEYS
            .iter()
            .any(|key| !object.contains_key(*key))
    {
        return Err(bad_shape());
    }
    if let Some(needs) = object.get("needs").and_then(Value::as_object)
        && !same_keys(needs.keys(), &NEEDS_KEYS)
    {
        return Err(Error::AgentRowShape {
            name: name.to_string(),
        });
    }
    if let Some(persona) = object.get("persona").and_then(Value::as_object) {
        for key in PERSONA_KEYS {
            if !persona.contains_key(key) {
                return Err(Error::AgentRowShape {
                    name: name.to_string(),
                });
            }
        }
        for key in persona.keys() {
            if !PERSONA_KEYS.contains(&key.as_str())
                && !PERSONA_OPTIONAL_KEYS.contains(&key.as_str())
            {
                return Err(Error::AgentRowShape {
                    name: name.to_string(),
                });
            }
        }
    }
    Ok(())
}

/// 闸 12：索引与内容自洽（四个计数 + 回合数 + 截断标记）。
fn check_index(
    index: &Index,
    n_agents: usize,
    n_events: usize,
    n_edges: usize,
    n_atoms: usize,
    log_tail_len: usize,
    distinct_turn_count: usize,
) -> Result<(), Error> {
    for (declared, actual, field) in [
        (index.n_agents, n_agents, "n_agents"),
        (index.n_events, n_events, "n_events"),
        (index.n_edges, n_edges, "n_edges"),
        (index.n_atoms, n_atoms, "n_atoms"),
    ] {
        let Ok(actual) = u32::try_from(actual) else {
            return Err(Error::IndexInconsistent { field });
        };
        if declared != actual {
            return Err(Error::IndexInconsistent { field });
        }
    }

    let Ok(turns) = u32::try_from(distinct_turn_count) else {
        return Err(Error::IndexInconsistent { field: "n_turns" });
    };
    if index.n_turns != turns {
        return Err(Error::IndexInconsistent { field: "n_turns" });
    }

    let tail_len = usize::try_from(turns).unwrap_or(usize::MAX);
    if index.truncated != (tail_len > log_tail_len) {
        return Err(Error::IndexInconsistent { field: "truncated" });
    }
    Ok(())
}

/// 闸 13：读面报告的三值计数与结局自洽。
fn check_report(report: &Report) -> Result<(), Error> {
    let consistent = match report.outcome {
        Outcome::Ok => report.degraded == 0 && report.rejected == 0,
        Outcome::Degraded => report.degraded > 0 && report.rejected == 0,
        Outcome::Rejected => report.rejected > 0,
    };
    if !consistent {
        return Err(Error::ReadReportMismatch {
            stream: report.stream,
        });
    }
    Ok(())
}

/// 素材里的去重回合数。
fn distinct_turns(events: &[Event]) -> usize {
    let mut turns: Vec<i64> = events.iter().map(|event| event.when.turn).collect();
    turns.sort_unstable();
    turns.dedup();
    turns.len()
}

/// canonical 字节面：两侧各过一次 `value::canonical_json` 后逐字节可比。
fn canonical_bytes<T>(value: &T) -> Result<Vec<u8>, Error>
where
    T: Serialize,
{
    let value = to_value(value)?;
    let text = canonical_text(&value)?;
    Ok(text.into_bytes())
}

/// canonical 文本面：`value::canonical_json` 的唯一出口（失败即 `Err`，不静默吞）。
///
/// 签名按 `value.rs` 改写片（C3）后的形态取 `(&Value) -> Result<String, error::Error>`——canonical
/// 字节序本身仍只有 `value::canonical_json` 一份实现，本函数只做错误面的转接（浮点值域闸的失败
/// 归到「行越集」变体）。
fn canonical_text(value: &Value) -> Result<String, Error> {
    match crate::schema::value::canonical_json(value) {
        Ok(text) => Ok(text),
        Err(err) => Err(Error::KindOutOfSet {
            kind: format!("canonical_json: {err}"),
        }),
    }
}

/// 键名表 → JSON 数组值。
fn keys_value(keys: &[&str]) -> Value {
    Value::Array(
        keys.iter()
            .map(|key| Value::String((*key).to_string()))
            .collect(),
    )
}

/// 序列化 → JSON 值（失败即 `Err`，不静默吞）。
fn to_value<T>(value: &T) -> Result<Value, Error>
where
    T: Serialize + ?Sized,
{
    serde_json::to_value(value).map_err(|err| Error::GateMismatch {
        why: format!("serialize: {err}"),
    })
}

/// 反序列化失败的归类：多余键 → 形状漂移，缺键 → 字段缺失，越集值 → 越集，其余 → 坏档。
fn classify_deserialize_error(err: &serde_json::Error, path: &Path) -> Error {
    let message = err.to_string();
    if let Some(name) = extract_after(&message, "unknown field") {
        return Error::Shape { extra: vec![name] };
    }
    if let Some(name) = extract_after(&message, "missing field") {
        return Error::Missing {
            field: static_field(&name),
        };
    }
    if let Some(name) = extract_after(&message, "unknown variant") {
        return Error::KindOutOfSet { kind: name };
    }
    Error::BadFile {
        path: path.to_path_buf(),
    }
}

/// 从 serde 诊断文本里取出反引号包着的名字（serde 的 `unknown field \`x\`` 形态）。
fn extract_after(message: &str, marker: &str) -> Option<String> {
    let start = message.find(marker)? + marker.len();
    let rest = message[start..].trim_start();
    let rest = rest.strip_prefix('`')?;
    let end = rest.find('`')?;
    Some(rest[..end].to_string())
}

/// 字段名 → 静态名（`Error::Missing` 的载荷是 `&'static str`，故只能给静态名）。
fn static_field(name: &str) -> &'static str {
    for key in TOP_KEYS {
        if key == name {
            return key;
        }
    }
    for key in ROW_KEYS {
        if key == name {
            return key;
        }
    }
    for key in NEEDS_KEYS {
        if key == name {
            return key;
        }
    }
    for key in ROW_OPTIONAL_KEYS {
        if key == name {
            return key;
        }
    }
    for key in PERSONA_KEYS {
        if key == name {
            return key;
        }
    }
    for key in PERSONA_OPTIONAL_KEYS {
        if key == name {
            return key;
        }
    }
    "pack"
}

/// 键面相等判据：键数相等且每个键都在期望闭集内。
fn same_keys<'a, I>(keys: I, expected: &[&str]) -> bool
where
    I: Iterator<Item = &'a String>,
{
    let mut count = 0usize;
    for key in keys {
        count += 1;
        if !expected.contains(&key.as_str()) {
            return false;
        }
    }
    count == expected.len()
}
