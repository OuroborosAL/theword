//! 自愈重试层（`llm_client` 的第 6 号模块）：目标树里**唯一**有权重发的一层 +
//! 截断抢救 + 三态结果体。
//!
//! 自愈口径：`for attempt in 0..=retries` 是**全树唯一的重试循环**（传输层零重试、无重试
//! 形参）；产出撞上输出预算帽（`incomplete_generation`）⇒ `max_new` 翻倍再试，翻倍发生在
//! **请求体构造**时（`ChatBody::max_tokens`），不要求 `Request` 可克隆。
//!
//! 退避：两次尝试之间等 `指数退避 + 抖动`（[`backoff_delay`]）。硬失败（传输面、状态码
//! 面）**不重试**⇒ 不等；只有内容级失败（解析耗尽 / 撞帽 / 截断）才进入下一次尝试。
//!
//! 截断抢救：调 `crate::parse::salvage_truncated_json`（本 crate 内唯一实现，本模块不复制
//! 第二份）；抢救不出 ⇒ `state = Failed` + 非空 `notes`。
//!
//! schema 复核：标准 JSON Schema 校验正常与抢救结果，根级闭集违规保留 Loud 分类。
//!
//! 类型面：本模块**不新定义公开类型**——结果是 L1 的 `kernel_schema::chat_json::Reply`，
//! 失败构造器唯一在 L1 的 `Reply::failed`。自有的只是局部值（尝试计数、当前 `max_new`、
//! 抢救结果），不构成新的公开类型面。

use std::time::Duration;

use core::fmt::Write as _;

use kernel_schema::chat_json::{Note, Usage};
use kernel_schema::port::{Ctx, Kind, Loud, Request};
use kernel_schema::tuning::{
    BACKOFF_BASE_MS, BACKOFF_JITTER_MS, BACKOFF_MAX_SHIFT, LLM_CLIENT_TIMEOUT_SCALE_DEN,
    LLM_CLIENT_TIMEOUT_SCALE_NUM, NEAR_CAP_DEN, NEAR_CAP_NUM, TIMEOUT_FLOOR_S,
};

use crate::transport::{ChatBody, Message, RawReply, ResponseFormat, Transport};

/// 多轮消息的角色（线上只出现 `system` / `user` / `assistant`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TurnRole {
    /// 不可变系统指令（只能出现在序列首位）。
    System,
    /// 用户轮（输入切片或阶段查询）。
    User,
    /// 模型轮（先前输出，原样回放）。
    Assistant,
}

impl TurnRole {
    /// 线上角色字面。
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::User => "user",
            Self::Assistant => "assistant",
        }
    }
}

/// 多轮请求的一条消息。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Turn {
    /// 角色。
    pub role: TurnRole,
    /// 消息正文（原样发送）。
    pub content: String,
}

/// 多轮请求面：有序消息序列 + 与单轮请求同一套采样/结构化参数。
#[derive(Clone, Debug)]
pub struct Turns {
    /// 模型名（经客户端 `model_override` 改写）。
    pub model: String,
    /// 有序消息；必须以 `User` 结尾，`System` 只能在首位。
    pub messages: Vec<Turn>,
    /// 结构化输出 schema 文本；`None` 不请求结构化输出。
    pub schema_json: Option<String>,
    /// 采样温度。
    pub temperature: f64,
    /// 本轮生成上限（token）；实际上限会被剩余上下文空间截断。
    pub max_new: u32,
    /// 本轮超时；`None` 由调用点按 `max_new` 派生。
    pub timeout: Option<Duration>,
    /// 上下文窗口上限（token）：提示词 + 生成上限不得超过它。
    pub context_tokens: u32,
}

/// 单次调用的内部形状（单轮与多轮共用）。
pub(crate) struct Call<'a> {
    model: &'a str,
    messages: Vec<Message>,
    category: &'a str,
    schema_json: Option<&'a str>,
    temperature: f64,
    max_new: u32,
    timeout: Option<Duration>,
    budget: Budget,
}

/// 输出预算口径：单轮走 deconstruction 闸；多轮按上下文窗口计算剩余空间。
#[derive(Clone, Copy, Debug)]
enum Budget {
    Decon,
    Context(u32),
}

impl<'a> Call<'a> {
    /// 单轮请求（system + user）。
    pub(crate) fn of_request(req: &'a Request) -> Self {
        Self {
            model: &req.model,
            messages: vec![
                Message {
                    role: "system".to_string(),
                    content: req.system.clone(),
                },
                Message {
                    role: "user".to_string(),
                    content: req.user.clone(),
                },
            ],
            category: &req.system,
            schema_json: req.schema_json.as_deref(),
            temperature: req.temperature,
            max_new: req.max_new,
            timeout: req.timeout,
            budget: Budget::Decon,
        }
    }

    /// 多轮请求：校验消息形状（fail-closed，不发请求）。
    fn of_turns(model: &'a str, turns: &'a Turns) -> Result<Self, Loud> {
        let Some(last) = turns.messages.last() else {
            return Err(invalid_turns("conversation has no messages"));
        };
        if last.role != TurnRole::User {
            return Err(invalid_turns("conversation must end with a user turn"));
        }
        let mut category = "";
        for (index, turn) in turns.messages.iter().enumerate() {
            if turn.content.trim().is_empty() {
                return Err(invalid_turns("conversation turn content is empty"));
            }
            if turn.role == TurnRole::System {
                if index != 0 {
                    return Err(invalid_turns("system turn must be the first turn"));
                }
                category = turn.content.as_str();
            }
        }
        Ok(Self {
            model,
            messages: turns
                .messages
                .iter()
                .map(|turn| Message {
                    role: turn.role.as_str().to_string(),
                    content: turn.content.clone(),
                })
                .collect(),
            category,
            schema_json: turns.schema_json.as_deref(),
            temperature: turns.temperature,
            max_new: turns.max_new,
            timeout: turns.timeout,
            budget: Budget::Context(turns.context_tokens),
        })
    }
}

fn invalid_turns(note: &str) -> Loud {
    Loud {
        kind: Kind::JsonCallError,
        note: note.to_string(),
    }
}

/// 多轮结构化出口：有序消息一次性发出；输出仍走同一套自愈重试与 schema 校验。
///
/// `model` 由调用方（客户端）解析后传入，以便套用 `model_override`。
pub async fn chat_turns(
    transport: &Transport,
    turns: &Turns,
    model: &str,
    ctx: &Ctx<'_>,
    retries: u8,
) -> Result<kernel_schema::chat_json::Reply, Loud> {
    run_call(transport, Call::of_turns(model, turns)?, ctx, retries).await
}

/// 缺省重试次数（定义点已迁入 `kernel_schema::tuning`，`RUST-FEATURES.md:47`-`:51` 的
/// 「数值可调项单源」口径）。
///
/// 本处只做**路径再导出**：既有引用路径 `llm_client::jsonsafe::DEFAULT_RETRIES` 不变，
/// 定义点与文档正文见 [`kernel_schema::tuning`]。
pub use kernel_schema::tuning::DEFAULT_RETRIES;

// 退避三常量（`BACKOFF_BASE_MS` / `BACKOFF_JITTER_MS` / `BACKOFF_MAX_SHIFT`）的
// 定义点已迁入 `kernel_schema::tuning`（`tuning.rs:258` / `:264` / `:270`，数值可调项
// 单源口径 `RUST-FEATURES.md:47`）；本模块只经上方 `use` 取用，不复制第二份字面。

/// 结构化出口：自愈重试 + 截断抢救 + 三态结果体。
///
/// 目标树里**唯一**有权重发的一层：`for attempt in 0..=retries` 是全树唯一的重试循环；
/// `retries` 缺省 [`DEFAULT_RETRIES`]。
///
/// 1. 网络 / 超时 / 连接拒绝 / 401 / 404 / 409 / 503 / 400 ⇒ `Err(Loud)`；
/// 2. 502 `structured_output_failed` / 解析耗尽 / 截断 / 形状不符 ⇒
///    `Ok(Reply { state: Failed, .. })`，**不是** `Err`；
/// 3. `state != Ok` 时 `notes` 必非空（空 `notes` ⇒ `Err`）。
///
/// 本模块**不持任何 sink 形参**：降级账由调用点在调用点写。
pub async fn chat_json(
    transport: &Transport,
    req: &Request,
    ctx: &Ctx<'_>,
    retries: u8,
) -> Result<kernel_schema::chat_json::Reply, Loud> {
    run_call(transport, Call::of_request(req), ctx, retries).await
}

pub(crate) async fn run_call(
    transport: &Transport,
    call: Call<'_>,
    ctx: &Ctx<'_>,
    retries: u8,
) -> Result<kernel_schema::chat_json::Reply, Loud> {
    let schema_value = match call.schema_json {
        Some(text) => match serde_json::from_str::<serde_json::Value>(text) {
            Ok(value) => Some(value),
            Err(err) => {
                let mut note = String::new();
                let _ = write!(
                    note,
                    "请求 schema 不是合法 JSON（位点 {}）：{err}",
                    ctx.kind.as_str()
                );
                return Err(Loud {
                    kind: Kind::JsonCallError,
                    note,
                });
            }
        },
        None => None,
    };
    // 请求与校验共用同一份 schema。
    let validator = schema_value
        .as_ref()
        .map(|schema| {
            jsonschema::options()
                .with_retriever(NoExternalRefs)
                .build(schema)
        })
        .transpose()
        .map_err(|err| Loud {
            kind: Kind::JsonCallError,
            note: format!("invalid JSON schema: {err}"),
        })?;

    let mut max_new = call.max_new;
    let mut output_limit = u32::MAX;
    if let Budget::Context(limit) = call.budget {
        let prompt = transport
            .count_chat(&build_body(&call, max_new, schema_value.as_ref()))
            .await
            .map_err(Loud::from)?;
        let room = usize::try_from(limit)
            .unwrap_or(usize::MAX)
            .saturating_sub(prompt);
        if room == 0 {
            return Err(Loud {
                kind: Kind::JsonCallError,
                note: format!(
                    "conversation prompt {prompt} leaves no output room in context {limit}"
                ),
            });
        }
        output_limit = u32::try_from(room).unwrap_or(u32::MAX);
        max_new = max_new.min(output_limit);
    } else if ctx.extraction_identity_batch() {
        let (system_tokens, prompt_tokens, fits_input) =
            decon_budget(transport, &call, schema_value.as_ref()).await?;
        if system_tokens > 4096 || !fits_input || prompt_tokens > 8192 {
            return Err(Loud {
                kind: Kind::JsonCallError,
                note: format!(
                    "deconstruction token budget exceeded: system={system_tokens}, prompt={prompt_tokens}"
                ),
            });
        }
        output_limit = u32::try_from(16384usize.saturating_sub(prompt_tokens)).unwrap_or(0);
        max_new = max_new.min(output_limit);
    }
    let mut notes: Vec<Note> = Vec::new();
    // 上一轮失败时的文本 / usage / 产出量（失败结果体带它们；§3.2.1 九字段表）。
    let mut last_text = String::new();
    let mut last_usage = Usage::default();
    let mut last_produced: u32 = 0;

    for attempt in 0..=retries {
        // 本轮的尝试序号（1 起）：`Reply.attempts` 的口径是「已发出几次」。
        let attempts = u32::from(attempt).saturating_add(1);
        let body = build_body(&call, max_new, schema_value.as_ref());
        let timeout = timeout_for(call.timeout, max_new);
        let raw = match transport.chat_completions(&body, timeout).await {
            Ok(raw) => raw,
            Err(err) => {
                // 502（服务端的结构化输出复核失败）是**软失败**（状态码映射表：502 不走
                // `Err(Loud)`，由本模块包成 `Reply::failed`）；其余传输面一律硬失败。
                if is_structured_output_failure(&err) {
                    if let Ok(mut diagnostics) = transport.response_diagnostics.lock()
                        && let Some(diagnostics) = diagnostics.as_mut()
                        && diagnostics.len() < 16
                    {
                        let detail = match &err {
                            crate::error::Error::StreamError { message, .. } => message.as_str(),
                            crate::error::Error::BadStatus { body_head, .. } => body_head.as_str(),
                            _ => "",
                        };
                        let mut chars = detail.chars();
                        let excerpt = chars.by_ref().take(4096).collect();
                        let category = if call.category.contains("Extract explicit person names") {
                            "person"
                        } else if call.category.contains("Extract explicit place names") {
                            "place"
                        } else {
                            "other"
                        };
                        diagnostics.push(crate::transport::ResponseDiagnostic {
                            category,
                            excerpt,
                            truncated: chars.next().is_some(),
                        });
                    }
                    notes.push(Note::SchemaMismatch {
                        path: "structured_output_failed".to_string(),
                    });
                    return failed_reply(
                        notes,
                        last_text.as_str(),
                        last_usage,
                        attempts,
                        last_produced,
                    );
                }
                // 硬失败：**不重试**（失败语义三分的第一分）⇒ 直接上抛。
                return Err(Loud::from(err));
            }
        };

        if let Ok(mut events) = transport.usage_events.lock()
            && let Some(events) = events.as_mut()
        {
            events.push(crate::transport::UsageEvent {
                usage_present: raw.usage_present,
                prompt_tokens: raw.usage.prompt_tokens,
                completion_tokens: raw.usage.completion_tokens,
                saw_done: raw.saw_done,
                incomplete: raw.incomplete,
            });
        }
        if let Ok(mut diagnostics) = transport.response_diagnostics.lock()
            && let Some(diagnostics) = diagnostics.as_mut()
            && diagnostics.len() < 16
        {
            let mut chars = raw.text.chars();
            let excerpt: String = chars.by_ref().take(4096).collect();
            let category = if call.category.contains("Extract explicit person names") {
                "person"
            } else if call.category.contains("Extract explicit place names") {
                "place"
            } else {
                "other"
            };
            diagnostics.push(crate::transport::ResponseDiagnostic {
                category,
                excerpt,
                truncated: chars.next().is_some(),
            });
        }
        let produced = produced_of(&raw);
        let incomplete = raw.incomplete;
        let usage = raw.usage;
        let text = raw.text;

        // A syntactically complete object can still be a truncated generation.
        // Retry before parsing so callers do not receive a partial result as final.
        if incomplete
            && attempt < retries
            && max_new < output_limit
            && !(ctx.deconstruction_domain() && output_limit == u32::MAX && max_new >= 8192)
        {
            notes.push(Note::Truncated {
                got: u64::from(produced),
                want: u64::from(max_new),
            });
            last_text = text;
            last_usage = usage;
            last_produced = produced;
            max_new = max_new.saturating_mul(2).min(output_limit);
            tokio::time::sleep(backoff_delay(u32::from(attempt))).await;
            continue;
        }

        // 剥围栏 → 解析（`parse::strip_fence` 是本 crate 内唯一的文本容错实现）。
        let stripped = crate::parse::strip_fence(&text);
        match parse_value(stripped) {
            Ok(obj) => {
                // 形状不符（schema 要对象、答复不是对象）⇒ 软失败（三态表）。
                if let Some(schema_json) = schema_value.as_ref()
                    && schema_expects_object(schema_json)
                    && !is_object(obj.as_ref())
                {
                    notes.push(Note::SchemaMismatch {
                        path: "$".to_string(),
                    });
                    return failed_reply(notes, text.as_str(), usage, attempts, produced);
                }
                if let Some(path) = schema_mismatch(validator.as_ref(), obj.as_ref())? {
                    notes.push(Note::SchemaMismatch { path });
                    return failed_reply(notes, text.as_str(), usage, attempts, produced);
                }
                // 合法空值（`{}`）⇒ `Empty` 态（不是失败，也不与 `None` 不二义）。
                if is_empty_object(&obj) {
                    return Ok(kernel_schema::chat_json::Reply::empty(
                        text.as_str(),
                        usage,
                        attempts,
                    )
                    .with_incomplete(incomplete));
                }
                return Ok(kernel_schema::chat_json::Reply::ok(
                    obj,
                    text.as_str(),
                    usage,
                    attempts,
                    produced,
                    Vec::new(),
                )
                .with_incomplete(incomplete));
            }
            Err(err) => {
                // 截断抢救：本 crate 内唯一实现（`parse::salvage_truncated_json`）。
                let salvaged = crate::parse::salvage_truncated_json(stripped).map(str::to_string);
                if let Some(salvaged) = salvaged
                    && let Ok(obj) = parse_value(&salvaged)
                {
                    if let Some(path) = schema_mismatch(validator.as_ref(), obj.as_ref())? {
                        notes.push(Note::SchemaMismatch { path });
                        return failed_reply(notes, text.as_str(), usage, attempts, produced);
                    }
                    if is_empty_object(&obj) {
                        return Ok(kernel_schema::chat_json::Reply::empty(
                            text.as_str(),
                            usage,
                            attempts,
                        )
                        .with_salvaged()
                        .with_incomplete(incomplete));
                    }
                    return Ok(kernel_schema::chat_json::Reply::ok(
                        obj,
                        text.as_str(),
                        usage,
                        attempts,
                        produced,
                        Vec::new(),
                    )
                    .with_salvaged()
                    .with_incomplete(incomplete));
                }
                // 撞帽（`incomplete_generation`）或「看着像被截断的 JSON」⇒ 记截断说明；
                // 其余记解析说明。
                let looks_truncated = stripped.contains('{') || stripped.contains('[');
                if near_cap(max_new, produced) || looks_truncated {
                    notes.push(Note::Truncated {
                        got: u64::from(produced),
                        want: u64::from(max_new),
                    });
                } else {
                    notes.push(Note::Parse {
                        at: parse_offset(&err),
                    });
                }
                last_text = text;
                last_usage = usage;
                last_produced = produced;
                if near_cap(max_new, produced)
                    && (max_new >= output_limit
                        || (ctx.deconstruction_domain()
                            && output_limit == u32::MAX
                            && max_new >= 8192))
                {
                    return failed_reply(
                        notes,
                        last_text.as_str(),
                        last_usage,
                        attempts,
                        last_produced,
                    );
                }
                if attempt < retries {
                    // 撞帽 ⇒ 翻倍 `max_new` 再试（翻倍落在下一次请求体构造上）。
                    if near_cap(max_new, produced) {
                        max_new = max_new.saturating_mul(2).min(output_limit);
                    }
                    // 两次尝试之间必须退避 + 抖动（只重试内容级失败 ⇒ 只有内容级失败走到
                    // 这里；硬失败早已上抛）。
                    tokio::time::sleep(backoff_delay(u32::from(attempt))).await;
                    continue;
                }
            }
        }
    }

    notes.push(Note::RetryExhausted {
        attempts: u32::from(retries).saturating_add(1),
    });
    failed_reply(
        notes,
        last_text.as_str(),
        last_usage,
        u32::from(retries).saturating_add(1),
        last_produced,
    )
}

pub(crate) async fn decon_budget(
    transport: &Transport,
    call: &Call<'_>,
    schema: Option<&serde_json::Value>,
) -> Result<(usize, usize, bool), Loud> {
    let input_text = call
        .messages
        .last()
        .map_or("", |message| message.content.as_str());
    if input_text.len() > 65_536 {
        return Ok((0, usize::MAX, false));
    }
    let body = build_body(call, call.max_new, schema);
    let mut system_body = body.clone();
    if system_body.messages.len() > 1 {
        let _: Option<crate::transport::Message> = system_body.messages.pop();
    }
    let system = transport
        .count_chat(&system_body)
        .await
        .map_err(Loud::from)?;
    let prompt = match transport.count_chat(&body).await {
        Ok(n) => n,
        Err(crate::error::Error::BadStatus {
            status: 400 | 413, ..
        }) => return Ok((system, usize::MAX, false)),
        Err(err) => return Err(Loud::from(err)),
    };
    let input = match transport.count_text(call.model, input_text).await {
        Ok(n) => n,
        Err(crate::error::Error::BadStatus {
            status: 400 | 413, ..
        }) => return Ok((system, prompt, false)),
        Err(err) => return Err(Loud::from(err)),
    };
    eprintln!("[decon-token-budget] system={system} input={input} prompt={prompt} context=16384");
    Ok((system, prompt, input <= 4096))
}

struct NoExternalRefs;

impl jsonschema::Retrieve for NoExternalRefs {
    fn retrieve(
        &self,
        uri: &jsonschema::Uri<String>,
    ) -> Result<serde_json::Value, Box<dyn std::error::Error + Send + Sync>> {
        Err(format!("external schema retrieval prohibited: {uri}").into())
    }
}

fn schema_mismatch(
    validator: Option<&jsonschema::Validator>,
    obj: &serde_json::value::RawValue,
) -> Result<Option<String>, Loud> {
    let Some(validator) = validator else {
        return Ok(None);
    };
    let value: serde_json::Value = match serde_json::from_str(obj.get()) {
        Ok(value) => value,
        Err(_) => return Ok(Some("$".into())),
    };
    let mut first = None;
    for err in validator.iter_errors(&value) {
        let schema_path = err.schema_path().to_string();
        let instance_path = err.instance_path().to_string();
        let parts: Vec<_> = schema_path.split('/').collect();
        let root_closed = value.is_object()
            && ((schema_path == "/required" && instance_path.is_empty())
                || (parts.len() == 4
                    && parts[1] == "properties"
                    && matches!(parts[3], "enum" | "maxItems")
                    && instance_path.starts_with('/')
                    && !instance_path[1..].contains('/')));
        if root_closed {
            return Err(Loud {
                kind: Kind::JsonCallError,
                note: format!("schema closed-set violation: {err}"),
            });
        }
        if first.is_none() {
            first = Some(format!("{}: {}", err.instance_path(), err));
        }
    }
    Ok(first)
}

/// 本次重试前的等待：指数退避 + 抖动。
///
/// 退避档随尝试序号递增（`200ms → 400ms → …`，上限 `2^6` 档），抖动取当前时刻的纳秒熵与
/// 尝试序号混合后的低段 ⇒ 同一纳秒内的两次退避也不同相（抖动不是固定偏移）。
fn backoff_delay(attempt: u32) -> Duration {
    let shift = attempt.min(BACKOFF_MAX_SHIFT);
    let base = BACKOFF_BASE_MS.saturating_mul(1u64 << shift);
    Duration::from_millis(base.saturating_add(jitter_millis(attempt)))
}

/// 抖动值（毫秒）：`[0, BACKOFF_JITTER_MS]`。
fn jitter_millis(attempt: u32) -> u64 {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| u64::from(elapsed.subsec_nanos()))
        .unwrap_or(0);
    // 把尝试序号混进纳秒熵：同一纳秒内的两次退避也不同相。
    let mixed = nanos ^ u64::from(attempt).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    mixed % (BACKOFF_JITTER_MS + 1)
}

/// 构造本次请求体（`max_new` 可随自愈翻倍）。
///
/// 翻倍落在**请求体构造**时（`ChatBody::max_tokens`）：`Request` 不需要可克隆。
fn build_body(call: &Call<'_>, max_new: u32, schema: Option<&serde_json::Value>) -> ChatBody {
    let mut body = ChatBody::streaming(
        call.model.to_string(),
        call.messages.clone(),
        call.temperature,
        max_new,
    );
    if let Some(schema) = schema {
        body.response_format = Some(ResponseFormat {
            kind: "json_schema",
            json_schema: crate::transport::ResponseSchema {
                name: "response",
                schema: schema.clone(),
            },
        });
    }
    body
}

/// 本次请求的超时：显式值优先，否则按派生一档（`max(600, max_new * 1.2)` 秒）。
fn timeout_for(timeout: Option<Duration>, max_new: u32) -> Duration {
    if let Some(timeout) = timeout {
        return timeout;
    }
    // 1.2 倍按分数 6/5 做整数运算：`f64 → u64` 无 `TryFrom`，且 1.2 的二进制表示会让
    // `floor` 在边界上偏一格；`u32 → u64` 用 `u64::from` 精确扩宽（不截断）。
    let secs = u64::from(max_new).saturating_mul(LLM_CLIENT_TIMEOUT_SCALE_NUM)
        / LLM_CLIENT_TIMEOUT_SCALE_DEN;
    Duration::from_secs(secs.max(TIMEOUT_FLOOR_S))
}

/// 本轮产出量：`usage` 缺席时以文本长度兜底（参照实现 `decon/jsonsafe.py:114`）。
fn produced_of(raw: &RawReply) -> u32 {
    if raw.usage.completion_tokens > 0 {
        return raw.usage.completion_tokens;
    }
    u32::try_from(raw.text.chars().count()).unwrap_or(u32::MAX)
}

/// 产出是否撞上输出预算帽（`incomplete_generation` 的判据）。
///
/// 预算为零（`max_new == 0`）时不判撞帽：零预算没有可撞的帽，否则首轮就会被当成撞帽而
/// 翻倍（翻倍零仍是零）。
fn near_cap(max_new: u32, produced: u32) -> bool {
    max_new > 0 && produced >= max_new.saturating_mul(NEAR_CAP_NUM) / NEAR_CAP_DEN
}

/// schema 是否声明「根是对象」（形状复核的判据；三层职责的第 ② 层）。
fn schema_expects_object(schema: &serde_json::Value) -> bool {
    schema.get("type").and_then(serde_json::Value::as_str) == Some("object")
}

/// 载荷是不是 JSON 对象。
fn is_object(obj: &serde_json::value::RawValue) -> bool {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(obj.get()) else {
        return false;
    };
    value.is_object()
}

/// 载荷是不是合法空值（空对象 `{}`；`obj == {}` ⇒ `Empty` 态）。
fn is_empty_object(obj: &serde_json::value::RawValue) -> bool {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(obj.get()) else {
        return false;
    };
    matches!(value.as_object(), Some(map) if map.is_empty())
}

/// 解析失败处的位置（`serde_json` 的报错列号换算成零基；近似字节偏移）。
fn parse_offset(err: &serde_json::Error) -> u32 {
    u32::try_from(err.column().saturating_sub(1)).unwrap_or(u32::MAX)
}

/// 把文本解析成一个 JSON 值（保留原文；`serde_json` 的 `raw_value` 特性）。
fn parse_value(text: &str) -> Result<Box<serde_json::value::RawValue>, serde_json::Error> {
    serde_json::from_str::<Box<serde_json::value::RawValue>>(text)
}

/// 传输错误是否是服务端的结构化输出复核失败（502）。
///
/// 502 在状态码映射表里是**软失败**：不走 `Err(Loud)`，由本模块包成 `Reply::failed`。
/// 其余传输面（网络 / 超时 / 401 / 404 / 409 / 503 / 400）一律硬失败（失败语义三分的
/// 第一分）。
fn is_structured_output_failure(err: &crate::error::Error) -> bool {
    matches!(err, crate::error::Error::BadStatus { status: 502, .. })
        || matches!(err, crate::error::Error::StreamError { code, .. } if code == "structured_output_failed")
}

/// 失败结果：走 L1 的唯一失败构造器（`Reply::failed`），`notes` 为空即拒
/// （`specs-merged.md:1993` 的第三分）。
///
/// 空 `notes` 的判定**在调用 L1 之前**做（`Err(crate::error::Error::FailedWithoutNotes)`），
/// 这样本函数**不必点名** `kernel_schema::chat_json::Error`——本 crate 对 `kernel_schema::`
/// 的可见面只放六项（`kernel_schema::chat_json::Reply` / `Usage` 等），错误枚举不在其中，
/// 点名即让依赖方向门禁报红（`rewrite/crates/tools/src/check_dependency_direction.rs:35`）。
fn failed_reply(
    notes: Vec<Note>,
    text: &str,
    usage: Usage,
    attempts: u32,
    produced: u32,
) -> Result<kernel_schema::chat_json::Reply, Loud> {
    // let-else 提前退出：失败态必须带非空说明，空说明即构造期硬失败。
    if notes.is_empty() {
        return Err(crate::error::Error::FailedWithoutNotes.into());
    }
    kernel_schema::chat_json::Reply::failed(notes, text, usage, attempts, produced).map_err(
        |_err| Loud {
            kind: Kind::JsonCallError,
            note: "state/obj 不自洽".to_string(),
        },
    )
}
