//! 自愈重试层（`llm_client` 的第 6 号模块）：目标树里**唯一**有权重发的一层 +
//! 截断抢救 + 三态结果体。
//!
//! 自愈口径：`for attempt in 0..=retries` 是**全树唯一的重试循环**（传输层零重试、无重试
//! 形参）；生成在协议层无帽（线上不发 `max_tokens`），不再做 `max_new` 翻倍重试。
//!
//! 退避：两次尝试之间等 `指数退避 + 抖动`（[`backoff_delay`]）。硬失败（传输面、状态码
//! 面）**不重试**⇒ 不等；只有内容级失败（解析耗尽 / 撞帽 / 截断）才进入下一次尝试。
//!
//! 截断抢救：调 `crate::parse::salvage_truncated_json`（本 crate 内唯一实现，本模块不复制
//! 第二份）；抢救不出 ⇒ `state = Failed` + 非空 `notes`。
//!
//! schema 复核：标准 JSON Schema 校验正常与抢救结果，根级闭集违规保留 Loud 分类。
//!
//! 类型面：本模块**不新定义公开类型**——结果是 L1 的 `kernel::schema::chat_json::Reply`，
//! 失败构造器唯一在 L1 的 `Reply::failed`。自有的只是局部值（尝试计数、
//! 抢救结果），不构成新的公开类型面。

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use core::fmt::Write as _;

use kernel::schema::chat_json::{Note, Usage};
use kernel::schema::port::{Ctx, Kind, Loud, Request};
use kernel::schema::tuning::{
    BACKOFF_BASE_MS, BACKOFF_JITTER_MS, BACKOFF_MAX_SHIFT, TIMEOUT_FLOOR_S,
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
    /// 本轮超时；`None` 用缺省生成预算。
    pub timeout: Option<Duration>,
    /// 上下文窗口上限（token）：提示词 + 生成上限不得超过它。
    pub context_tokens: u32,
}

/// 单次调用的内部形状（单轮与多轮共用）。
pub(crate) struct Call<'a> {
    model: &'a str,
    messages: Vec<Message>,
    schema_json: Option<&'a str>,
    temperature: f64,
    timeout: Option<Duration>,
    budget: Budget,
}

/// 输出预算口径：单轮走通用输入装箱闸；多轮按上下文窗口计算剩余空间。
#[derive(Clone, Copy, Debug)]
enum Budget {
    Single,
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
            schema_json: req.schema_json.as_deref(),
            temperature: req.temperature,
            timeout: req.timeout,
            budget: Budget::Single,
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
        for (index, turn) in turns.messages.iter().enumerate() {
            if turn.content.trim().is_empty() {
                return Err(invalid_turns("conversation turn content is empty"));
            }
            if turn.role == TurnRole::System && index != 0 {
                return Err(invalid_turns("system turn must be the first turn"));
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
            schema_json: turns.schema_json.as_deref(),
            temperature: turns.temperature,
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
) -> Result<kernel::schema::chat_json::Reply, Loud> {
    run_call(transport, Call::of_turns(model, turns)?, ctx, retries).await
}

/// 缺省重试次数（定义点已迁入 `kernel::schema::tuning`，`RUST-FEATURES.md:47`-`:51` 的
/// 「数值可调项单源」口径）。
///
/// 本处只做**路径再导出**：既有引用路径 `llm::jsonsafe::DEFAULT_RETRIES` 不变，
/// 定义点与文档正文见 [`kernel::schema::tuning`]。
pub use kernel::schema::tuning::DEFAULT_RETRIES;

// 退避三常量（`BACKOFF_BASE_MS` / `BACKOFF_JITTER_MS` / `BACKOFF_MAX_SHIFT`）的
// 定义点已迁入 `kernel::schema::tuning`（`tuning.rs:258` / `:264` / `:270`，数值可调项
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
) -> Result<kernel::schema::chat_json::Reply, Loud> {
    run_call(transport, Call::of_request(req), ctx, retries).await
}

pub(crate) async fn run_call(
    transport: &Transport,
    call: Call<'_>,
    ctx: &Ctx<'_>,
    retries: u8,
) -> Result<kernel::schema::chat_json::Reply, Loud> {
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
    // 请求与校验共用同一份 schema（经 bounded SHA-256 缓存复用已编译校验器）。
    let validator = match (call.schema_json, schema_value.as_ref()) {
        (Some(text), Some(schema)) => Some(cached_validator(text, schema)?),
        _ => None,
    };

    // 生成无帽（2026-12-19 裁决：max_new 不是真东西——线上从不发给引擎）。
    // 预算闸只剩输入侧：提示词必须给上下文留出生成空间；输出长度由 schema
    // 自然终止与引擎分级 KV 吸收，不再有输出上限剪裁。
    if let Budget::Context(limit) = call.budget {
        let total_chars: usize = call
            .messages
            .iter()
            .map(|message| message.content.chars().count())
            .fold(0usize, usize::saturating_add);
        let messages_len = call.messages.len();
        let estimated_upper = total_chars
            .saturating_mul(2)
            .saturating_add(messages_len.saturating_mul(8));
        let limit_usize = usize::try_from(limit).unwrap_or(usize::MAX);
        let skip_count_rpc = limit >= 65_536 && estimated_upper <= limit_usize / 2;
        if !skip_count_rpc {
            let prompt = transport
                .count_chat(&build_body(transport, &call))
                .await
                .map_err(Loud::from)?;
            let room = limit_usize.saturating_sub(prompt);
            if room == 0 {
                return Err(Loud {
                    kind: Kind::JsonCallError,
                    note: format!(
                        "conversation prompt {prompt} leaves no output room in context {limit}"
                    ),
                });
            }
        }
    }
    // 通用输入装箱契约的真 token 执法（2026-12-19）：最后一条用户消息
    // （本轮新输入）必须 ≤ 8192 真 tokens，引擎 tokenizer 实测；
    // 安全快路径：最后一条用户消息 ≤ 3500 字符时跳过 `/v1/tokenize/text-count` RPC。
    if let Some(last_user) = call.messages.last()
        && last_user.content.chars().count() > 3_500
    {
        let input_tokens = transport
            .count_text(call.model, &last_user.content)
            .await
            .map_err(Loud::from)?;
        if input_tokens > 8192 {
            let head: String = last_user.content.chars().take(80).collect();
            return Err(Loud {
                kind: Kind::JsonCallError,
                note: format!(
                    "input-packing contract violated: user input {input_tokens} real tokens exceeds 8192; inputs must be packed numbered units, not unbounded concatenation; input head: {head}"
                ),
            });
        }
    }
    let mut notes: Vec<Note> = Vec::new();
    // 上一轮失败时的文本 / usage / 产出量（失败结果体带它们；§3.2.1 九字段表）。
    let mut last_text = String::new();
    let mut last_usage = Usage::default();
    let mut last_produced: u32 = 0;

    for attempt in 0..=retries {
        // 本轮的尝试序号（1 起）：`Reply.attempts` 的口径是「已发出几次」。
        let attempts = u32::from(attempt).saturating_add(1);
        let retry_index = u32::from(attempt);
        let body = build_body(transport, &call);
        let timeout = timeout_for(transport, call.timeout);
        let attempt_started = tokio::time::Instant::now();
        let raw = match transport.chat_completions(&body, timeout).await {
            Ok(raw) => raw,
            Err(err) => {
                if matches!(
                    &err,
                    crate::error::Error::StreamError { code, .. } if code == "repetition_loop"
                ) {
                    record_usage_event(
                        transport,
                        crate::transport::UsageEvent {
                            usage_present: false,
                            prompt_tokens: 0,
                            completion_tokens: 0,
                            saw_done: false,
                            incomplete: false,
                            ttft_ms: None,
                            total_ms: u64::try_from(attempt_started.elapsed().as_millis())
                                .unwrap_or(u64::MAX),
                            retries: retry_index,
                            salvaged: false,
                            rep_tripped: true,
                        },
                    );
                }
                // 502（服务端的结构化输出复核失败）是**软失败**（状态码映射表：502 不走
                // `Err(Loud)`，由本模块包成 `Reply::failed`）；其余传输面一律硬失败。
                if is_structured_output_failure(&err) {
                    let detail = match &err {
                        crate::error::Error::StreamError { message, .. } => message.as_str(),
                        crate::error::Error::BadStatus { body_head, .. } => body_head.as_str(),
                        _ => "",
                    };
                    record_diagnostic(transport, detail);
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
                // 服务器抖动类（server_error 流错误 / 5xx / 429、503 与带 `Retry-After` 的 409 /
                // 瞬态连接或超时传输错误）可重试：优先遵循 `Retry-After`（封顶 60 s），
                // 否则指数退避 + 抖动；熔断打开态及永久传输/配置/4xx 错误直接上抛。
                if let Some(delay) = transient_retry_delay(&err, u32::from(attempt))
                    && attempt < retries
                {
                    tracing::warn!(
                        attempt = attempts,
                        delay_ms = u64::try_from(delay.as_millis()).unwrap_or(u64::MAX),
                        error = %err,
                        "transient server error; backing off and retrying"
                    );
                    tokio::time::sleep(delay).await;
                    continue;
                }
                // 硬失败：**不重试**（失败语义三分的第一分）⇒ 直接上抛。
                return Err(Loud::from(err));
            }
        };

        record_diagnostic(transport, &raw.text);
        let produced = produced_of(&raw);
        let incomplete = raw.incomplete;
        let usage = raw.usage;
        let usage_present = raw.usage_present;
        let saw_done = raw.saw_done;
        let ttft_ms = raw.ttft_ms;
        let total_ms = raw.total_ms;
        let text = raw.text;

        // 撞帽翻倍重试机已随 max_new 一并拆除（2026-12-19）：生成无帽 ⇒ 不存在
        // 撞帽截断；`incomplete` 信号残留只可能来自服务端上下文耗尽，走截断抢救
        // 而非重试——重试同一输入在同一上下文里只会再耗尽一次。

        // 先剥思考段 `<think>...</think>`，再剥代码围栏，防止思考段里的 `{` 干扰 JSON 解析或抢救。
        let no_think = crate::rep::strip_think(&text);
        let stripped = crate::parse::strip_fence(&no_think);
        match parse_value(stripped) {
            Ok(obj) => {
                record_usage_event(
                    transport,
                    crate::transport::UsageEvent {
                        usage_present,
                        prompt_tokens: usage.prompt_tokens,
                        completion_tokens: usage.completion_tokens,
                        saw_done,
                        incomplete,
                        ttft_ms,
                        total_ms,
                        retries: retry_index,
                        salvaged: false,
                        rep_tripped: false,
                    },
                );
                return finish_validated_reply(
                    obj,
                    &text,
                    usage,
                    attempts,
                    produced,
                    incomplete,
                    false,
                    schema_value.as_ref(),
                    validator.as_deref(),
                    &mut notes,
                );
            }
            Err(err) => {
                // 截断抢救：只接受已闭合根值的后缀截取。未闭合根值不得把嵌套内层
                // 提升为成功答复，本轮按解析失败进入重试或 Failed。
                let salvaged = crate::parse::salvage_truncated_json(stripped).map(str::to_string);
                if let Some(salvaged) = salvaged
                    && let Ok(obj) = parse_value(&salvaged)
                {
                    record_usage_event(
                        transport,
                        crate::transport::UsageEvent {
                            usage_present,
                            prompt_tokens: usage.prompt_tokens,
                            completion_tokens: usage.completion_tokens,
                            saw_done,
                            incomplete,
                            ttft_ms,
                            total_ms,
                            retries: retry_index,
                            salvaged: true,
                            rep_tripped: false,
                        },
                    );
                    return finish_validated_reply(
                        obj,
                        &text,
                        usage,
                        attempts,
                        produced,
                        incomplete,
                        true,
                        schema_value.as_ref(),
                        validator.as_deref(),
                        &mut notes,
                    );
                }
                record_usage_event(
                    transport,
                    crate::transport::UsageEvent {
                        usage_present,
                        prompt_tokens: usage.prompt_tokens,
                        completion_tokens: usage.completion_tokens,
                        saw_done,
                        incomplete,
                        ttft_ms,
                        total_ms,
                        retries: retry_index,
                        salvaged: false,
                        rep_tripped: false,
                    },
                );
                // 生成无帽 ⇒ 截断只可能源于服务端上下文耗尽或流中断；
                // 「看着像被截断的 JSON」记截断说明，其余记解析说明。
                let looks_truncated = stripped.contains('{') || stripped.contains('[');
                if looks_truncated {
                    notes.push(Note::Truncated {
                        got: u64::from(produced),
                        want: 0,
                    });
                } else {
                    notes.push(Note::Parse {
                        at: parse_offset(&err),
                    });
                }
                last_text = text;
                last_usage = usage;
                last_produced = produced;
                if attempt < retries {
                    // 内容级失败退避 + 抖动后再试（硬失败早已上抛）。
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

#[expect(
    clippy::too_many_arguments,
    reason = "direct-parse and salvage paths share one post-parse validator and reply builder"
)]
fn finish_validated_reply(
    obj: Box<serde_json::value::RawValue>,
    text: &str,
    usage: Usage,
    attempts: u32,
    produced: u32,
    incomplete: bool,
    salvaged: bool,
    schema_value: Option<&serde_json::Value>,
    validator: Option<&json_schema_rs::CompiledSchema>,
    notes: &mut Vec<Note>,
) -> Result<kernel::schema::chat_json::Reply, Loud> {
    // 只解析一次 `Value`，供形状判定、schema 复核与空对象判定复用。
    let parsed = serde_json::from_str::<serde_json::Value>(obj.get()).ok();
    // 形状不符（schema 要对象、答复不是对象）⇒ 软失败（三态表）。
    if let Some(schema_json) = schema_value
        && schema_expects_object(schema_json)
        && !parsed.as_ref().is_some_and(serde_json::Value::is_object)
    {
        notes.push(Note::SchemaMismatch {
            path: "$".to_string(),
        });
        return failed_reply(std::mem::take(notes), text, usage, attempts, produced);
    }
    if let Some(path) = schema_mismatch(validator, parsed.as_ref())? {
        notes.push(Note::SchemaMismatch { path });
        return failed_reply(std::mem::take(notes), text, usage, attempts, produced);
    }
    // 合法空值（`{}`）⇒ `Empty` 态（不是失败，也不与 `None` 二义）。
    let reply = if parsed
        .as_ref()
        .is_some_and(|value| matches!(value.as_object(), Some(map) if map.is_empty()))
    {
        kernel::schema::chat_json::Reply::empty(text, usage, attempts)
    } else {
        kernel::schema::chat_json::Reply::ok(obj, text, usage, attempts, produced, Vec::new())
    };
    let reply = if salvaged {
        reply.with_salvaged()
    } else {
        reply
    };
    Ok(reply.with_incomplete(incomplete))
}

const MAX_RETRY_AFTER_S: u64 = 60;

fn record_usage_event(transport: &Transport, event: crate::transport::UsageEvent) {
    if let Ok(mut events) = transport.usage_events.lock()
        && let Some(events) = events.as_mut()
    {
        events.push(event);
    }
}

fn record_diagnostic(transport: &Transport, detail: &str) {
    if let Ok(mut diagnostics) = transport.response_diagnostics.lock()
        && let Some(diagnostics) = diagnostics.as_mut()
        && diagnostics.len() < 16
    {
        let mut chars = detail.chars();
        let excerpt: String = chars.by_ref().take(4096).collect();
        diagnostics.push(crate::transport::ResponseDiagnostic {
            category: "other",
            excerpt,
            truncated: chars.next().is_some(),
        });
    }
}

fn transient_retry_delay(err: &crate::error::Error, attempt: u32) -> Option<Duration> {
    match err {
        crate::error::Error::BadStatusRetry {
            status: 429 | 503 | 409,
            retry_after_s,
            body_head,
        } if body_head != crate::transport::CIRCUIT_OPEN_MARKER => {
            let delay = retry_after_s.map_or_else(
                || backoff_delay(attempt),
                |secs| Duration::from_secs(secs.min(MAX_RETRY_AFTER_S)),
            );
            Some(delay)
        }
        crate::error::Error::StreamError { kind, code, .. }
            if kind.contains("server_error") || code == "internal_error" =>
        {
            Some(backoff_delay(attempt))
        }
        crate::error::Error::Transport(e) if e.is_timeout() || e.is_connect() => {
            Some(backoff_delay(attempt))
        }
        crate::error::Error::BadStatus { status, .. } if *status >= 500 => {
            Some(backoff_delay(attempt))
        }
        crate::error::Error::QueueBudget { .. }
        | crate::error::Error::StreamIdle { .. }
        | crate::error::Error::Incomplete { .. } => Some(backoff_delay(attempt)),
        _ => None,
    }
}

const SCHEMA_VALIDATOR_CACHE_CAP: usize = 64;

const SHA256_K: [u32; 64] = [
    0x428a_2f98,
    0x7137_4491,
    0xb5c0_fbcf,
    0xe9b5_dba5,
    0x3956_c25b,
    0x59f1_11f1,
    0x923f_82a4,
    0xab1c_5ed5,
    0xd807_aa98,
    0x1283_5b01,
    0x2431_85be,
    0x550c_7dc3,
    0x72be_5d74,
    0x80de_b1fe,
    0x9bdc_06a7,
    0xc19b_f174,
    0xe49b_69c1,
    0xefbe_4786,
    0x0fc1_9dc6,
    0x240c_a1cc,
    0x2de9_2c6f,
    0x4a74_84aa,
    0x5cb0_a9dc,
    0x76f9_88da,
    0x983e_5152,
    0xa831_c66d,
    0xb003_27c8,
    0xbf59_7fc7,
    0xc6e0_0bf3,
    0xd5a7_9147,
    0x06ca_6351,
    0x1429_2967,
    0x27b7_0a85,
    0x2e1b_2138,
    0x4d2c_6dfc,
    0x5338_0d13,
    0x650a_7354,
    0x766a_0abb,
    0x81c2_c92e,
    0x9272_2c85,
    0xa2bf_e8a1,
    0xa81a_664b,
    0xc24b_8b70,
    0xc76c_51a3,
    0xd192_e819,
    0xd699_0624,
    0xf40e_3585,
    0x106a_a070,
    0x19a4_c116,
    0x1e37_6c08,
    0x2748_774c,
    0x34b0_bcb5,
    0x391c_0cb3,
    0x4ed8_aa4a,
    0x5b9c_ca4f,
    0x682e_6ff3,
    0x748f_82ee,
    0x78a5_636f,
    0x84c8_7814,
    0x8cc7_0208,
    0x90be_fffa,
    0xa450_6ceb,
    0xbef9_a3f7,
    0xc671_78f2,
];

/// Pure-Rust FIPS 180-4 SHA-256 digest used for validator cache keying
/// (`llm_client` carries zero `sha2` dependency).
fn sha256_bytes(bytes: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] = [
        0x6a09_e667,
        0xbb67_ae85,
        0x3c6e_f372,
        0xa54f_f53a,
        0x510e_527f,
        0x9b05_688c,
        0x1f83_d9ab,
        0x5be0_cd19,
    ];
    let bit_len = u64::try_from(bytes.len())
        .unwrap_or(u64::MAX)
        .wrapping_mul(8);
    let mut padded = Vec::with_capacity(bytes.len().saturating_add(72));
    padded.extend_from_slice(bytes);
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in padded.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (dst, &word_bytes) in w.iter_mut().take(16).zip(chunk.as_chunks::<4>().0) {
            *dst = u32::from_be_bytes(word_bytes);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let big_s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(big_s1)
                .wrapping_add(ch)
                .wrapping_add(SHA256_K[i])
                .wrapping_add(w[i]);
            let big_s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = big_s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    let mut out = [0u8; 32];
    for (word, dst) in h.iter().zip(out.as_chunks_mut::<4>().0) {
        dst.copy_from_slice(&word.to_be_bytes());
    }
    out
}

struct ValidatorCache {
    entries: HashMap<[u8; 32], Arc<json_schema_rs::CompiledSchema>>,
    order: VecDeque<[u8; 32]>,
}

fn validator_cache() -> &'static Mutex<ValidatorCache> {
    static CACHE: OnceLock<Mutex<ValidatorCache>> = OnceLock::new();
    CACHE.get_or_init(|| {
        Mutex::new(ValidatorCache {
            entries: HashMap::new(),
            order: VecDeque::new(),
        })
    })
}

fn cached_validator(
    schema_text: &str,
    schema: &serde_json::Value,
) -> Result<Arc<json_schema_rs::CompiledSchema>, Loud> {
    let key = sha256_bytes(schema_text.as_bytes());
    let cache = validator_cache();
    let hit = match cache.lock() {
        Ok(guard) => guard.entries.get(&key).cloned(),
        Err(poisoned) => poisoned.into_inner().entries.get(&key).cloned(),
    };
    if let Some(validator) = hit {
        return Ok(validator);
    }
    let schema_doc = json_schema_rs::Schema::try_from(schema).map_err(|err| Loud {
        kind: Kind::JsonCallError,
        note: format!("invalid JSON schema: {err}"),
    })?;
    let registry = json_schema_rs::Registry::new(&schema_doc).map_err(|err| Loud {
        kind: Kind::JsonCallError,
        note: format!("invalid JSON schema: {err}"),
    })?;
    let built = Arc::new(
        json_schema_rs::CompiledSchema::new(&registry).map_err(|err| Loud {
            kind: Kind::JsonCallError,
            note: format!("invalid JSON schema: {err}"),
        })?,
    );
    let mut guard = match cache.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    if !guard.entries.contains_key(&key) {
        while guard.entries.len() >= SCHEMA_VALIDATOR_CACHE_CAP {
            let Some(evict_key) = guard.order.pop_front() else {
                break;
            };
            guard.entries.remove(&evict_key);
        }
        guard.order.push_back(key);
        guard.entries.insert(key, Arc::clone(&built));
    }
    Ok(built)
}

fn schema_mismatch(
    validator: Option<&json_schema_rs::CompiledSchema>,
    parsed: Option<&serde_json::Value>,
) -> Result<Option<String>, Loud> {
    let Some(validator) = validator else {
        return Ok(None);
    };
    let Some(value) = parsed else {
        return Ok(Some("$".into()));
    };
    let mut first = None;
    for err in validator.iter_errors(value) {
        let schema_path = err.keyword_location.to_string();
        let instance_path = err.instance_location.to_string();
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
            first = Some(format!("{}: {}", err.instance_location, err));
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

/// 构造本次请求体。生成无帽（2026-12-19 裁决）——线上不带 `max_tokens`，
/// schema 约束生成自然终止；长度失控由服务端上下文几何兜底。
fn build_body(transport: &Transport, call: &Call<'_>) -> ChatBody {
    let mut body = ChatBody::streaming(
        call.model.to_string(),
        call.messages.clone(),
        call.temperature,
    );
    body.reasoning_effort = transport.reasoning_effort().map(str::to_owned);
    body.seed = transport.seed();
    if let Some(raw_text) = call.schema_json
        && let Ok(raw_schema) = serde_json::value::RawValue::from_string(raw_text.to_owned())
    {
        body.response_format = Some(ResponseFormat {
            kind: "json_schema",
            json_schema: crate::transport::ResponseSchema {
                name: "response",
                schema: raw_schema,
            },
        });
    }
    body
}

/// 本次请求的超时：显式值优先，否则用客户端配置的 `timeout_s`。
/// `timeout_s == 0` 时才回落到 [`TIMEOUT_FLOOR_S`]，避免把已配置的 30 秒抬到 600 秒。
fn timeout_for(transport: &Transport, timeout: Option<Duration>) -> Duration {
    if let Some(timeout) = timeout {
        return timeout;
    }
    let configured = transport.timeout_s();
    if configured == 0 {
        Duration::from_secs(TIMEOUT_FLOOR_S)
    } else {
        Duration::from_secs(configured)
    }
}

/// 本轮产出量：`usage` 缺席时以文本长度兜底（参照实现 `decon/jsonsafe.py:114`）。
fn produced_of(raw: &RawReply) -> u32 {
    if raw.usage.completion_tokens > 0 {
        return raw.usage.completion_tokens;
    }
    u32::try_from(raw.text.chars().count()).unwrap_or(u32::MAX)
}

/// schema 是否声明「根是对象」（形状复核的判据；三层职责的第 ② 层）。
fn schema_expects_object(schema: &serde_json::Value) -> bool {
    schema.get("type").and_then(serde_json::Value::as_str) == Some("object")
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
/// 这样本函数**不必点名** `kernel::schema::chat_json::Error`——本 crate 对 `kernel::schema::`
/// 的可见面只放六项（`kernel::schema::chat_json::Reply` / `Usage` 等），错误枚举不在其中，
/// 点名即让依赖方向门禁报红（`rewrite/crates/tools/src/check_dependency_direction.rs:35`）。
fn failed_reply(
    notes: Vec<Note>,
    text: &str,
    usage: Usage,
    attempts: u32,
    produced: u32,
) -> Result<kernel::schema::chat_json::Reply, Loud> {
    // let-else 提前退出：失败态必须带非空说明，空说明即构造期硬失败。
    if notes.is_empty() {
        return Err(crate::error::Error::FailedWithoutNotes.into());
    }
    kernel::schema::chat_json::Reply::failed(notes, text, usage, attempts, produced).map_err(
        |_err| Loud {
            kind: Kind::JsonCallError,
            note: "state/obj 不自洽".to_string(),
        },
    )
}
