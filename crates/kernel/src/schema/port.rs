//! 判定 / 推理端口、降级端口与账本、错误根。
//!
//! 本模块零工作区依赖、第三方依赖只有 `serde`（闭集宏的 derive）与 `thiserror`（`Loud`）。

use std::collections::{BTreeMap, VecDeque};
use std::fmt;
use std::fmt::Write as _;
use std::future::Future;
use std::io::Write;
use std::path::Path;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::schema::consts::{Domain, Model};

/// 推理请求面：LLM 出境请求的八字段闭集（总纲 §11.2.12）。
#[derive(Clone, Debug)]
pub struct Request {
    /// 模型名。
    pub model: String,
    /// 位点类别（`Model` 闭集，决定 schema 与记账口径）。
    pub kind: Model,
    /// system 段文本。
    pub system: String,
    /// user 段文本。
    pub user: String,
    /// 结构化输出的 schema 文本；`None` 表示不请求结构化输出。
    pub schema_json: Option<String>,
    /// 采样温度。
    pub temperature: f64,
    /// 本次请求的超时；`None` 表示由调用点自定。
    pub timeout: Option<Duration>,
}

/// 推理端口的上下文（三项：类别 / 域 / 运行目录；总纲 §11.2.12）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ctx<'a> {
    /// 位点类别。
    pub kind: Model,
    /// 推理域。
    pub domain: Domain,
    /// 本次运行目录；`None` 表示无落盘上下文。
    pub run_dir: Option<&'a Path>,
}

impl Ctx<'_> {
    /// 解构域判定：重试 / 撞帽规则的选择依据。
    ///
    /// 「哪些域套用解构侧重试语义」是词表层知识——与 `consts` 的
    /// `OWNED_BY_AGENT` 等归属表同类——故判断式单点在本层，客户crate只问语义，
    /// 不逐字引用域变体（依赖方向门禁口径）。
    #[must_use]
    pub fn deconstruction_domain(&self) -> bool {
        self.domain == Domain::Decon
    }

    /// 解构域建构批量位点判定：抽取预算执行的选择依据。
    #[must_use]
    pub fn extraction_identity_batch(&self) -> bool {
        self.domain == Domain::Decon && self.kind == Model::ConstructionIdentityBatch
    }
}

/// 判定载荷面：一次判定的载荷（总纲 §11.2.12 的第二个 `Request`，按台账改名 `Query`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Query {
    /// 判定载荷（提问文本）。
    pub payload: String,
}

/// 判定返回面：一次判定的返回（总纲 §11.2.12 的 `Reply`，台账 `AskReply` → `Reply`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reply {
    /// 判定返回的原始载荷文本。
    pub text: String,
}

/// Trait object 返回型别：`Ask` 必须对象安全，因为 `World::new` 收 `&dyn Ask`。
pub type Pending<'a> = Pin<Box<dyn Future<Output = Result<Reply, Loud>> + Send + 'a>>;

/// 判定端口（对象安全）：判定侧只经本 trait 提问，不依赖 `llm_client` 的具体类型。
pub trait Ask: Send + Sync {
    /// 一次判定；返回本模块的判定返回面 [`Reply`]。
    fn ask<'a>(&'a self, req: &'a Request) -> Pending<'a>;
}

/// 推理端口（RPITIT）：声明侧写 `-> impl Future<..> + Send`，impl 侧写 `async fn`。
pub trait Port: Send + Sync {
    /// 结构化出口：返回型是全路径 `crate::schema::chat_json::Reply`（九字段闭集，总纲 §11.2.10）。
    ///
    /// 唯一实现点在 `llm::client`；其签名与本声明逐字一致，故此处不得写裸 `Reply`
    /// （那会指向本模块的判定返回面，签名对不上、编译不过）。
    fn chat_json(
        &self,
        req: &Request,
        ctx: &Ctx<'_>,
    ) -> impl Future<Output = Result<crate::schema::chat_json::Reply, Loud>> + Send;

    /// 文本出口。
    fn chat_text(
        &self,
        req: &Request,
        ctx: &Ctx<'_>,
    ) -> impl Future<Output = Result<String, Loud>> + Send;

    /// 选择出口：`None` 表「无命中」，与 `Some(0)` 不混淆。
    fn chat_select(
        &self,
        req: &Request,
        ctx: &Ctx<'_>,
    ) -> impl Future<Output = Result<Option<usize>, Loud>> + Send;
}

/// 可克隆取消令牌：`app` 的 ctrl_c 处理器持一份、各消费方持一份。
#[derive(Clone, Debug)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    /// 新令牌：未置位。
    #[must_use]
    pub fn new() -> Self {
        Cancel(Arc::new(AtomicBool::new(false)))
    }

    /// 置位取消（`Abort::Interrupted` 的唯一生产者机制，总纲 §11.6.5）。
    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    /// 是否已置位。
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

impl Default for Cancel {
    /// 与 [`Cancel::new`] 同义。
    fn default() -> Self {
        Self::new()
    }
}

//
// 变体按域分组：world 6 / decon 5 / 传输 3 / 叙事 11 / 画面 2。
// `as_str` 给落盘串名，**只**用于日志面与落盘字节，不得用于内部判别。
// 变体文档由闭集宏统一生成（宏的匹配模式不容纳手写属性）。
crate::wire_closed_set!(Kind {
    // world 域（6）
    LlmCacheCorruptLine => "llm_cache_corrupt_line",
    AtomicWriteTmpLeft => "atomic_write_tmp_left",
    JudgeVoteFailed => "judge_vote_failed",
    WorldviewAfReject => "worldview_af_reject",
    WorldviewAfWorldProducerMissing => "worldview_af_world_producer_missing",
    StoreCorruptRow => "store_corrupt_row",
    // decon 域（5）
    JsonCallError => "json_call_error",
    SchemaCapHit => "schema_cap_hit",
    CapHitNeedsRescan => "cap_hit_needs_rescan",
    JsonProducedEstimated => "json_produced_estimated",
    JsonRetryDoubled => "json_retry_doubled",
    // 传输域（3）
    LlmTimeout => "llm_timeout",
    LlmUnauthorized => "llm_unauthorized",
    LlmUnknownModel => "llm_unknown_model",
    // 叙事域（11）
    NarratorBudgetDropped => "narrator_budget_dropped",
    DirectorNoEvents => "director_no_events",
    NarratorChannelAbsent => "narrator_channel_absent",
    MaterialPackPsycheUnavailable => "material_pack_psyche_unavailable",
    MaterialPackTailTruncated => "material_pack_tail_truncated",
    AdapterBadJson => "adapter_bad_json",
    AdapterMissingKey => "adapter_missing_key",
    AdapterUnknownKey => "adapter_unknown_key",
    AdapterKindOutOfSet => "adapter_kind_out_of_set",
    CycleTicketReused => "cycle_ticket_reused",
    CycleOutputRestamped => "cycle_output_restamped",
    // 画面域（2）
    FrameMissing => "frame_missing",
    FrameDigestMismatch => "frame_digest_mismatch",
});

// 账本命名空间（三个值：降级 / 丢弃 / 计数）。
//
// 变体文档由闭集宏统一生成（宏的匹配模式不容纳手写属性）。
crate::wire_closed_set!(Ns {
    Degrade => "degrade",
    Drop => "drop",
    Tick => "tick",
});

/// 降级明细的环境面（借用枚举，避免分配；总纲 §11.2.13 的 `Ctx` 枚举，按台账改名 `Env`）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Env<'a> {
    /// 无环境。
    None,
    /// 单一文本。
    Str(&'a str),
    /// 单一路径。
    Path(&'a Path),
    /// 键值对列表。
    Fields(&'a [(&'a str, Val<'a>)]),
}

/// 降级明细的取值面（总纲 §11.2.13）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Val<'a> {
    /// 有符号整数。
    Int(i64),
    /// 无符号整数。
    UInt(u64),
    /// 浮点数。
    Float(f64),
    /// 文本。
    Str(&'a str),
    /// 布尔。
    Bool(bool),
}

/// 账本明细行：账本明细的唯一类型（总纲 §11.2.13）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// 降级 kind。
    pub kind: Kind,
    /// 记账命名空间。
    pub ns: Ns,
    /// 截断后的 ctx 文本（owned）。
    pub ctx: String,
    /// 备注文本（owned）。
    pub note: String,
}

/// `Exit` 三变体的共同载荷：一条降级记录（总纲 §3.2.3）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Note<'a> {
    /// 降级 kind。
    pub kind: Kind,
    /// 上下文。
    pub ctx: Ctx<'a>,
    /// 备注文本。
    pub note: &'a str,
}

/// 调用点「这一回选了哪一态」的内部判定值（总纲 §3.2.3）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exit<'a> {
    /// 丢弃：该条目不产出。
    Drop(Note<'a>),
    /// 降级：产出降级后的正常值。
    Degrade(Note<'a>),
    /// 硬失败：最终形态是 `Err`。
    Fail(Note<'a>),
}

impl<'a> Exit<'a> {
    /// 把三态映射到账本出口：`Drop` → `drop_item`、`Degrade` → `degrade`、
    /// `Fail` → `fail` 并以 `Err` 收尾。
    pub fn apply(self, sink: &mut dyn Sink) -> Result<(), Loud> {
        match self {
            Self::Drop(note) => {
                sink.drop_item(note.kind, note.ctx, note.note);
                Ok(())
            }
            Self::Degrade(note) => {
                sink.degrade(note.kind, note.ctx, note.note);
                Ok(())
            }
            Self::Fail(note) => Err(sink.fail(note.kind, note.ctx, note.note)),
        }
    }
}

/// 降级账本接口：三出口 + 计数出口（总纲 §11.2.13）。
pub trait Sink: Send {
    /// 降级：计数 + 有界明细 + 镜像；永不失败。
    fn degrade(&mut self, kind: Kind, ctx: Ctx<'_>, note: &str);
    /// 丢弃：同一本账，kind 记在 drop 命名空间。
    fn drop_item(&mut self, kind: Kind, ctx: Ctx<'_>, note: &str);
    /// 纯计数：不出明细、不镜像。
    fn tick(&mut self, kind: Kind, n: u64);
    /// 硬失败：先记账，再返回可 `Err` 的 [`Loud`]；返回错误值，不 `panic!`。
    fn fail(&mut self, kind: Kind, ctx: Ctx<'_>, note: &str) -> Loud;
}

/// 错误根的标注 trait：各 crate 的错误类型都实现它（总纲 §3.2.2）。
pub trait Error: std::error::Error + Send + Sync + 'static {
    /// 错误分类：只服务于边界处的一处转换（CLI 退出码、对拍归类）。
    fn class(&self) -> Class;
}

//
// 变体文档由闭集宏统一生成（宏的匹配模式不容纳手写属性）。
crate::wire_closed_set!(Class {
    Value => "value",
    Type => "type",
    Runtime => "runtime",
    Other => "other",
});

/// 硬失败型错误：唯一必须冒到进程边界的错误（总纲 §3.2.2）。
#[derive(Clone, Debug, thiserror::Error)]
#[error("{kind}: {note}", kind = self.kind.as_str())]
pub struct Loud {
    /// 降级 kind（闭集，不是自由字符串）。
    pub kind: Kind,
    /// 诊断备注。
    pub note: String,
}

impl Error for Loud {
    /// 恒为 [`Class::Runtime`]。
    fn class(&self) -> Class {
        Class::Runtime
    }
}

/// 契约错误根也实现错误根 trait：契约校验失败是「值级」失败面（可恢复，不冒到进程边界）。
impl Error for crate::schema::error::Error {
    /// 恒为 [`Class::Value`]。
    fn class(&self) -> Class {
        Class::Value
    }
}

/// 账本明细尾部上限与降级 ctx 的字符上限：定义点已迁入 `crate::schema::tuning`
/// （总纲 §4.0「数值可调项单源」）。
///
/// 本处只做**路径再导出**：既有引用路径 `crate::schema::port::LEDGER_TAIL_CAP` /
/// `crate::schema::port::MAX_CTX` 不变，定义点与文档正文见 [`crate::schema::tuning`]。
pub use crate::schema::tuning::{LEDGER_TAIL_CAP, MAX_CTX};

/// 截断标记：`…<T>`（4 字符 / 6 字节；总纲 §3.2.3 约束 3）。
pub const TRUNC_MARK: &str = "…<T>";

/// 降级账本本体：全仓唯一一份（总纲 §3.2.3 / §11.2.13）。
///
/// 字段私有：`counts` 按 `(命名空间串, kind)` 计数，`tail` 是有界明细，`cap` 是明细上限，
/// `mirror` 是可选镜像出口。`decon::core::reporting` 与 `world::mech::degrade` 各持一个实例，
/// `face_bevy` 持同一 L1 类型的一个实例——不另写第二份账本实现。
pub struct Ledger {
    counts: BTreeMap<(&'static str, Kind), u64>,
    tail: VecDeque<Entry>,
    cap: usize,
    mirror: Option<Box<dyn Write + Send>>,
}

impl fmt::Debug for Ledger {
    /// 手写实现：镜像出口是 `dyn Write`，不带 `Debug`。
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Ledger")
            .field("counts", &self.counts)
            .field("tail_len", &self.tail.len())
            .field("cap", &self.cap)
            .field("mirror", &self.mirror.is_some())
            .finish()
    }
}

impl Ledger {
    /// 新账本：明细上限缺省 [`LEDGER_TAIL_CAP`]。
    #[must_use]
    pub fn new() -> Self {
        Self::with_cap(LEDGER_TAIL_CAP)
    }

    /// 新账本：明细上限自定义（测试夹具另起具名常量，不复用 [`LEDGER_TAIL_CAP`]）。
    #[must_use]
    pub fn with_cap(cap: usize) -> Self {
        Ledger {
            counts: BTreeMap::new(),
            tail: VecDeque::new(),
            cap,
            mirror: None,
        }
    }

    /// 装入镜像出口：明细行同时写到该 `Write`（镜像失败不影响记账，永不失败）。
    pub fn set_mirror(&mut self, mirror: Box<dyn Write + Send>) {
        self.mirror = Some(mirror);
    }

    /// 计数视图：键是 `(命名空间串, kind)`。
    #[must_use]
    pub fn counts(&self) -> &BTreeMap<(&'static str, Kind), u64> {
        &self.counts
    }

    /// 明细视图：按写入顺序（最旧在前）。
    pub fn tail(&self) -> impl Iterator<Item = &Entry> {
        self.tail.iter()
    }

    /// 降级：计数 + 有界明细 + 镜像；永不失败。
    pub fn degrade(&mut self, kind: Kind, ctx: Ctx<'_>, note: &str) {
        self.record(Ns::Degrade, kind, ctx, note);
    }

    /// 丢弃：同一本账，kind 记在 drop 命名空间。
    pub fn drop_item(&mut self, kind: Kind, ctx: Ctx<'_>, note: &str) {
        self.record(Ns::Drop, kind, ctx, note);
    }

    /// 纯计数：不出明细、不镜像。
    pub fn tick(&mut self, kind: Kind, n: u64) {
        let counter = self.counts.entry((Ns::Tick.as_str(), kind)).or_insert(0);
        *counter = counter.saturating_add(n);
    }

    /// 硬失败：先记账，再返回可 `Err` 的 [`Loud`]；不 `panic!`。
    pub fn fail(&mut self, kind: Kind, ctx: Ctx<'_>, note: &str) -> Loud {
        self.record(Ns::Degrade, kind, ctx, note);
        Loud {
            kind,
            note: note.to_string(),
        }
    }

    /// 记一笔：计数 + 有界明细 + 镜像。
    fn record(&mut self, ns: Ns, kind: Kind, ctx: Ctx<'_>, note: &str) {
        let counter = self.counts.entry((ns.as_str(), kind)).or_insert(0);
        *counter = counter.saturating_add(1);

        let entry = Entry {
            kind,
            ns,
            ctx: truncate_ctx(&render_ctx(&ctx)),
            note: note.to_string(),
        };
        self.mirror_line(ns, kind, &entry);
        self.tail.push_back(entry);
        while self.tail.len() > self.cap {
            self.tail.pop_front();
        }
    }

    /// 镜像一行明细；镜像失败不记账失败（本面永不失败）。
    fn mirror_line(&mut self, ns: Ns, kind: Kind, entry: &Entry) {
        let Some(mirror) = self.mirror.as_mut() else {
            return;
        };
        let mut line = String::with_capacity(entry.ctx.len() + entry.note.len() + 32);
        let _ = writeln!(
            line,
            "{}|{}|{}|{}",
            ns.as_str(),
            kind.as_str(),
            entry.ctx,
            entry.note
        );
        let _ = mirror.write_all(line.as_bytes()); // 已申报 §11.16.9 #3
    }
}

impl Default for Ledger {
    /// 与 [`Ledger::new`] 同义。
    fn default() -> Self {
        Self::new()
    }
}

impl Sink for Ledger {
    fn degrade(&mut self, kind: Kind, ctx: Ctx<'_>, note: &str) {
        Ledger::degrade(self, kind, ctx, note);
    }

    fn drop_item(&mut self, kind: Kind, ctx: Ctx<'_>, note: &str) {
        Ledger::drop_item(self, kind, ctx, note);
    }

    fn tick(&mut self, kind: Kind, n: u64) {
        Ledger::tick(self, kind, n);
    }

    fn fail(&mut self, kind: Kind, ctx: Ctx<'_>, note: &str) -> Loud {
        Ledger::fail(self, kind, ctx, note)
    }
}

/// 把推理上下文渲染成一条可落盘的 ctx 文本。
fn render_ctx(ctx: &Ctx<'_>) -> String {
    let mut out = String::with_capacity(64);
    let _ = write!(out, "{}|{}", ctx.kind.as_str(), domain_name(ctx.domain));
    if let Some(run_dir) = ctx.run_dir {
        let _ = write!(out, "|{}", run_dir.display());
    }
    out
}

/// 域的落盘串名。
///
/// `crate::schema::consts::Domain` 未提供串名（`consts.rs` 非本片文件，不改），本件在渲染处
/// 给出映射：只用于 ctx 文本，不参与内部判别。
fn domain_name(domain: Domain) -> &'static str {
    match domain {
        Domain::Decon => "decon",
        Domain::Storygen => "storygen",
    }
}

/// 按 `chars()` 截断 ctx 文本：超限时结果恰落在 [`MAX_CTX`] 字符上。
fn truncate_ctx(text: &str) -> String {
    let mark_chars = TRUNC_MARK.chars().count();
    if text.chars().count() <= MAX_CTX {
        return text.to_string();
    }
    let mut out: String = text
        .chars()
        .take(MAX_CTX.saturating_sub(mark_chars))
        .collect();
    out.push_str(TRUNC_MARK);
    out
}
