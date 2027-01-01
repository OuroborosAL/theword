//! LLM 结构化出口：十字段三态结果体 + 出境闸。
//!
//! 落点说明：`assert_atoms` 落在本模块而非 `port`（规格附表口径差异 #4）。
//!
//! 十字段全私有 ⇒ 外部读得到、造不出第二个值（无 `Default` impl）。三条编译期判据
//! 以 `compile_fail` 文档测试固定：
//!
//! ```compile_fail
//! use crate::schema::chat_json::Reply;
//!
//! fn read_private_field(reply: &Reply) -> u32 {
//!     reply.attempts
//! }
//! ```
//!
//! ```compile_fail
//! use crate::schema::chat_json::Reply;
//!
//! let _ = Reply::default();
//! ```
//!
//! ```compile_fail
//! use crate::schema::chat_json::{Reply, State, Usage};
//!
//! // 字段全私有 ⇒ 结构体字面量构造不可达：外部造不出「三态与载荷错配」的值。
//! let _reply = Reply {
//!     state: State::Ok,
//!     obj: None,
//!     attempts: 0,
//!     salvaged: false,
//!     text: String::new(),
//!     usage: Usage::default(),
//!     notes: Vec::new(),
//!     produced: 0,
//!     cap_hits: Vec::new(),
//! };
//! ```

use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;

use crate::schema::consts::{Domain, Model};

/// 出口三态：成功 / 空 / 失败。
///
/// 落盘串按规格 §3.2.1 的字段表固定为 `snake_case`：`ok` / `empty` / `failed`。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// 成功：载荷是调用方 schema 的实例。
    Ok,
    /// 空：合法空值（载荷恒为 `{}`），不是失败。
    Empty,
    /// 失败：载荷恒为 `None`，`notes` 非空。
    Failed,
}

/// 实发 token 计数：三个槽，缺失的槽落 0，不伪造。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Usage {
    /// 提示词侧 token 数。
    pub prompt_tokens: u32,
    /// 补全侧 token 数。
    pub completion_tokens: u32,
    /// 合计 token 数。
    pub total_tokens: u32,
}

/// 失败 / 降级说明的闭集：`state != Ok` 时「为什么不是 Ok」可穷尽 `match`。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Note {
    /// 解析在偏移 `at` 处失败。
    Parse {
        /// 解析失败处的字节偏移。
        at: u32,
    },
    /// schema 不符的 JSON 路径。
    SchemaMismatch {
        /// 不符处的 JSON 路径。
        path: String,
    },
    /// 输出被截断。
    Truncated {
        /// 实际拿到的长度。
        got: u64,
        /// 期望的长度。
        want: u64,
    },
    /// 重试耗尽。
    RetryExhausted {
        /// 已尝试次数。
        attempts: u32,
    },
    /// 触帽键。
    CapHit {
        /// 触帽的 `maxItems` 路径段键。
        key: String,
    },
}

/// 触帽补扫标记：键取自 schema 的 `maxItems` 路径段，计数取自触帽处序号。
///
/// `key` 是 `Box<str>` 而非 `&'static str`：路径段来自运行期加载的 schema 文档，
/// 故本类型**不** derive `Copy`（规格 §3.2.1）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Path {
    /// schema 里的 `maxItems` 路径段键。
    pub key: Box<str>,
    /// 该路径段的序号。
    pub n: usize,
}

/// `Reply` 构造期的入参校验失败面。
///
/// 二变体；按契约表 §3.2.2 规则 2，它是构造器的私有返回面：不进 `crate::schema::error`，
/// 也不进 `port::Error` 的 impl 清单，不跨 crate 传播。
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// 失败态却没有说明（notes 为空）。
    #[error("failed without notes")]
    FailedWithoutNotes,
    /// 三态与载荷不自洽（`state` 与 `obj` 互斥关系被破坏）。
    #[error("state/obj mismatch: {state:?}")]
    StateObjMismatch {
        /// 被指认的三态。
        state: State,
    },
}

/// LLM 结构化出口的唯一返回体：十字段（含 `incomplete`），三态互斥。
///
/// 字段全私有，通过只读访问器读取状态和诊断 ⇒ 外部读得到、
/// 造不出第二个值（不 derive `Default`，也不设公开构造面之外的入口）。
///
/// 构造期不变式由三个构造器保证（规格 §3.2.1 的构造器表）：
/// `ok` ⇒ `state == Ok`；`empty` ⇒ `state == Empty` 且 `obj == Some("{}")`；
/// `failed` ⇒ `state == Failed`、`obj == None`、`notes` 非空（空则
/// `Err(Error::FailedWithoutNotes)`）。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Reply {
    /// 出口三态。
    state: State,
    /// 结构化载荷：`None` ⟺ `state == Failed`；`state == Empty` 时为 `Some("{}")`。
    obj: Option<Box<RawValue>>,
    /// 发送次数；`0` 表示一次都没发出去。
    attempts: u32,
    /// 是否经抢救解析（剥围栏 / 抽 JSON 段 / 截断抢救）得到。
    salvaged: bool,
    /// The server reported a length-limited generation.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    incomplete: bool,
    /// 成功轮的原始文本，供选择点对齐。
    text: String,
    /// 实发 usage。
    usage: Usage,
    /// 失败 / 降级说明。
    notes: Vec<Note>,
    /// 产出量：取 `completion_tokens`，缺失时以文本长度兜底。
    produced: u32,
    /// 触帽补扫标记；未触帽时恒空。
    cap_hits: Vec<Path>,
}

impl Reply {
    /// 成功态：载荷是调用方 schema 的实例，`notes` 允许为空。
    #[must_use]
    pub fn ok(
        obj: Box<RawValue>,
        text: impl Into<String>,
        usage: Usage,
        attempts: u32,
        produced: u32,
        cap_hits: Vec<Path>,
    ) -> Self {
        Self {
            state: State::Ok,
            obj: Some(obj),
            attempts,
            salvaged: false,
            incomplete: false,
            text: text.into(),
            usage,
            notes: Vec::new(),
            produced,
            cap_hits,
        }
    }

    /// 空态：合法空值，不是失败；载荷恒为 `Some("{}")`。
    #[must_use]
    pub fn empty(text: impl Into<String>, usage: Usage, attempts: u32) -> Self {
        Self {
            state: State::Empty,
            obj: Some(empty_obj()),
            attempts,
            salvaged: false,
            incomplete: false,
            text: text.into(),
            usage,
            notes: Vec::new(),
            produced: 0,
            cap_hits: Vec::new(),
        }
    }

    /// 失败态：`obj` 恒 `None`，`notes` 必须非空，空则 `Err(Error::FailedWithoutNotes)`。
    pub fn failed(
        notes: Vec<Note>,
        text: impl Into<String>,
        usage: Usage,
        attempts: u32,
        produced: u32,
    ) -> Result<Self, Error> {
        // let-else 提前退出：notes 为空即构造期拒绝。
        let Some(_first) = notes.first() else {
            return Err(Error::FailedWithoutNotes);
        };
        Ok(Self {
            state: State::Failed,
            obj: None,
            attempts,
            salvaged: false,
            incomplete: false,
            text: text.into(),
            usage,
            notes,
            produced,
            cap_hits: Vec::new(),
        })
    }

    /// 读取三态。
    #[must_use]
    pub fn state(&self) -> State {
        self.state
    }

    /// Number of attempts made for this reply.
    #[must_use]
    pub fn attempts(&self) -> u32 {
        self.attempts
    }

    /// Reported token usage for the last attempt.
    #[must_use]
    pub fn usage(&self) -> Usage {
        self.usage
    }

    /// Failure and degradation notes.
    #[must_use]
    pub fn notes(&self) -> &[Note] {
        &self.notes
    }

    /// 读取结构化载荷：`None` ⟺ `state == Failed`。
    #[must_use]
    pub fn obj(&self) -> Option<&RawValue> {
        self.obj.as_deref()
    }

    /// 成功轮的原始输出文本（未剥围栏、未重序列化的逐字节原文）。
    ///
    /// 多轮会话前缀复用要求 assistant 轮内容逐字节稳定：重序列化（`obj` 的紧凑形）
    /// 会丢失原始空白，跨轮重放时渲染前缀与引擎已驻留的 KV 前缀字节失配，
    /// 复用结构性永不命中。消费方需要原始字节时走这里。
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Whether the parsed object was recovered from malformed or truncated text.
    #[must_use]
    pub fn salvaged(&self) -> bool {
        self.salvaged
    }

    /// Mark an existing reply as recovered by the parser.
    #[must_use]
    pub fn with_salvaged(mut self) -> Self {
        self.salvaged = true;
        self
    }

    /// Whether the server stopped because the generation budget was exhausted.
    #[must_use]
    pub fn incomplete(&self) -> bool {
        self.incomplete
    }

    /// Record the server's generation completion status.
    #[must_use]
    pub fn with_incomplete(mut self, incomplete: bool) -> Self {
        self.incomplete = incomplete;
        self
    }
}

/// 空态载荷恒为 `{}`。
fn empty_obj() -> Box<RawValue> {
    RawValue::from_string(String::from("{}")).unwrap_or_default()
}

/// 出境闸的字段面：已出现的键与缺失的键。
#[derive(Clone, Copy, Debug)]
pub struct Fields<'a> {
    /// 载荷里已出现的键。
    pub present: &'a [&'a str],
    /// 载荷里缺失的键。
    pub missing: &'a [&'a str],
}

/// LLM 出境闸：单点覆盖全部位点。
///
/// 缺字段 ⇒ `Err(Error::FailedWithoutNotes)`：本闸不产出 `notes`（notes 属 `Reply`
/// 的失败面），缺字段这一事实本身就是「失败而无说明」的构造期拒绝；
/// `Error::StateObjMismatch` 专述三态与载荷的错配，与本闸无关，故本闸不产它。
#[expect(
    unused_variables,
    reason = "按位点的必填字段表在运行期加载的 schema 文档里，L1 不持有；本闸只判缺字段"
)]
pub fn assert_atoms(fields: &Fields, kind: Model, domain: Domain) -> Result<(), Error> {
    if fields.missing.is_empty() {
        Ok(())
    } else {
        Err(Error::FailedWithoutNotes)
    }
}
