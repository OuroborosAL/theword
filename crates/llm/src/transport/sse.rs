//! SSE 流式切行、增量复读熔断、TTFT 采集与应答体字节上限读取。

use std::time::Duration;

use futures_util::{Stream, StreamExt};
use kernel::schema::chat_json::Usage;

use super::{MAX_BODY_BYTES, millis};
use crate::error::Error;

/// 单次请求的原始应答容器（`pub(crate)`，出不了 crate；§6.3 / §11.7.1）。
#[derive(Clone, Debug)]
pub(crate) struct RawReply {
    /// 聚合后的文本（流式为增量拼接，非流式为应答正文）。
    pub(crate) text: String,
    /// 实发 token 计数（缺失的槽落 0，不伪造）。
    pub(crate) usage: Usage,
    pub(crate) usage_present: bool,
    /// 是否见到 `[DONE]`（完整性判据，§6.10 纪律 ③）。
    pub(crate) saw_done: bool,
    /// 入站 reasoning 的**字符计数**（三别名全读、按序取首个非空；**只计数不回退**——
    /// reasoning 不进正文、不作内容回退，见 [`REASONING_ALIASES`]）。
    pub(crate) reasoning_chars: u32,
    /// Server terminated generation because of a length limit.
    pub(crate) incomplete: bool,
    /// Measured time-to-first-non-empty-content-token in milliseconds (streaming only).
    pub(crate) ttft_ms: Option<u64>,
    /// Measured end-to-end request duration in milliseconds.
    pub(crate) total_ms: u64,
}

/// 增量读取 HTTP 应答体，强制 `budget` 与 `limit` 字节上限。
pub(super) async fn read_limited_bytes(
    response: super::http::Response,
    budget: Duration,
    limit: usize,
) -> Result<Vec<u8>, Error> {
    let limit_u64 = u64::try_from(limit).unwrap_or(u64::MAX);
    if let Some(len) = response.content_length()
        && len > limit_u64
    {
        return Err(Error::BodyTooLarge { limit: limit_u64 });
    }
    let deadline = tokio::time::Instant::now() + budget;
    let mut stream = response.bytes_stream();
    let mut out = Vec::new();
    while let Some(item) = tokio::time::timeout_at(deadline, stream.next())
        .await
        .map_err(|_elapsed| Error::QueueBudget {
            waited_ms: millis(budget),
        })?
    {
        let chunk = item.map_err(Error::Transport)?;
        let next_len = out.len().saturating_add(chunk.len());
        if next_len > limit {
            return Err(Error::BodyTooLarge { limit: limit_u64 });
        }
        out.extend_from_slice(&chunk);
    }
    Ok(out)
}

/// SSE 流的读取面：逐块喂入、按 `\n` 切行、按两段预算切档（§6.10）。
///
/// 四条纪律的落点：
///
/// ① **按 `\n` 切行、不按块切**：行缓冲累积字节，一行可跨两块、一块可含多行；
///    坏块（JSON 坏）跳过不中断流（纪律 ④）。
/// ② **`data:` 前缀在字节层判定**：`strip_prefix(b"data:")` + `trim_ascii()`，
///    不先转 `String`。
/// ③ **`[DONE]` 是完整性判据**：未见 `[DONE]` 就收流 ⇒ `Err(Error::Incomplete
///    { got })`，`got` 携带已收字节数。
/// ④ **两段预算**：切换点是「首个非空 `delta.content`」——之前用 `queue` 档
///    （超时 ⇒ `QueueBudget`），之后用 `idle` 档（超时 ⇒ `StreamIdle`）。
///
/// 公开理由：§4.1 的 `--test sse_stream` 验收要求从**集成测试**断言这四条纪律，
/// 而请求体拼装四件按 §11.7.1 必须是 `pub(crate)` ⇒ 集成测试无法经
/// `chat_completions` 触达流式读取。本函数只吃字节（`Vec<u8>`）与公开错误变体，
/// 不暴露任何请求体件；与 notes 第 6 条同族（内部面写 `pub`、不进 crate 根的
/// 12 名再导出清单）。
/// 单次解析后的 SSE 数据载荷（避免在 `read_sse` 与 `aggregate` 间重复 JSON 解析）。
pub(super) struct ParsedChunk {
    delta: Option<String>,
    reasoning_chars: u32,
    usage: Option<Usage>,
    finish_reason_length: bool,
}

fn parse_sse_chunk(payload: &[u8]) -> Result<Option<ParsedChunk>, Error> {
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(payload) else {
        return Ok(None);
    };
    if let Some(error_val) = value.get("error") {
        if let Some(error) = error_val.as_object() {
            let field = |key: &str| {
                error
                    .get(key)
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or_default()
                    .to_owned()
            };
            return Err(Error::StreamError {
                code: field("code"),
                kind: field("type"),
                message: field("message"),
            });
        }
        if let Some(message) = error_val.as_str() {
            return Err(Error::StreamError {
                code: "stream_error".to_owned(),
                kind: "stream_error".to_owned(),
                message: message.to_owned(),
            });
        }
    }
    let choice0 = value.get("choices").and_then(|choices| choices.get(0));
    let finish_reason_length = choice0
        .and_then(|choice| choice.get("finish_reason"))
        .and_then(serde_json::Value::as_str)
        == Some("length");
    let delta_obj = choice0.and_then(|choice| choice.get("delta"));
    let delta = delta_obj
        .and_then(|d| d.get("content"))
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned);
    let reasoning_chars = delta_obj.and_then(reasoning_in).map_or(0, char_count);
    let usage = value.get("usage").map(|u| Usage {
        prompt_tokens: count_of(u.get("prompt_tokens")),
        completion_tokens: count_of(u.get("completion_tokens")),
        total_tokens: count_of(u.get("total_tokens")),
    });
    Ok(Some(ParsedChunk {
        delta,
        reasoning_chars,
        usage,
        finish_reason_length,
    }))
}

pub(super) struct SseOutcome {
    pub(super) payloads: Vec<Vec<u8>>,
    pub(super) chunks: Vec<ParsedChunk>,
    pub(super) ttft_ms: Option<u64>,
    pub(super) total_ms: u64,
}

pub(super) async fn read_sse_inner<S>(
    stream: S,
    queue: Duration,
    idle: Duration,
    max_bytes: usize,
    started: tokio::time::Instant,
) -> Result<SseOutcome, Error>
where
    S: Stream<Item = Result<Vec<u8>, Error>>,
{
    let limit_u64 = u64::try_from(max_bytes).unwrap_or(u64::MAX);
    let mut sse = Sse::new();
    let mut stream = std::pin::pin!(stream);
    let mut payloads: Vec<Vec<u8>> = Vec::new();
    let mut parsed_chunks: Vec<ParsedChunk> = Vec::new();
    let mut content_seen = false;
    let mut ttft_ms: Option<u64> = None;
    let mut content_acc = String::new();
    let mut rep_guard = crate::rep::Guard::new(None);
    // 绝对排队截止时间：空增量/保活评论不得重置首字前的排队预算。
    let queue_deadline = tokio::time::Instant::now() + queue;
    loop {
        let item = if content_seen {
            tokio::time::timeout(idle, stream.next()).await
        } else {
            tokio::time::timeout_at(queue_deadline, stream.next()).await
        };
        let Ok(item) = item else {
            return Err(if content_seen {
                Error::StreamIdle {
                    idle_ms: millis(idle),
                }
            } else {
                Error::QueueBudget {
                    waited_ms: millis(queue),
                }
            });
        };
        let Some(item) = item else {
            break;
        };
        let chunk = item?;
        if sse
            .got
            .saturating_add(u64::try_from(chunk.len()).unwrap_or(u64::MAX))
            > limit_u64
        {
            return Err(Error::BodyTooLarge { limit: limit_u64 });
        }
        let emitted = sse.push(&chunk);
        handle_sse_payloads(
            emitted,
            &mut payloads,
            &mut parsed_chunks,
            &mut content_seen,
            &mut ttft_ms,
            started,
            &mut content_acc,
            &mut rep_guard,
        )?;
        if sse.saw_done {
            break;
        }
    }
    let trailing = sse.finish_trailing()?;
    handle_sse_payloads(
        trailing,
        &mut payloads,
        &mut parsed_chunks,
        &mut content_seen,
        &mut ttft_ms,
        started,
        &mut content_acc,
        &mut rep_guard,
    )?;
    sse.ensure_done()?;
    Ok(SseOutcome {
        payloads,
        chunks: parsed_chunks,
        ttft_ms,
        total_ms: millis(started.elapsed()),
    })
}

#[expect(
    clippy::too_many_arguments,
    reason = "SSE frame accumulator keeps timing, parsed chunks, and repetition guard together"
)]
fn handle_sse_payloads(
    emitted: Vec<Vec<u8>>,
    payloads: &mut Vec<Vec<u8>>,
    parsed_chunks: &mut Vec<ParsedChunk>,
    content_seen: &mut bool,
    ttft_ms: &mut Option<u64>,
    started: tokio::time::Instant,
    content_acc: &mut String,
    rep_guard: &mut crate::rep::Guard,
) -> Result<(), Error> {
    for payload in emitted {
        if let Some(parsed) = parse_sse_chunk(&payload)? {
            if let Some(delta) = parsed.delta.as_deref()
                && !delta.is_empty()
            {
                if !*content_seen {
                    *content_seen = true;
                    *ttft_ms = Some(millis(started.elapsed()));
                }
                content_acc.push_str(delta);
                if let Some(window) = rep_guard.check(content_acc) {
                    return Err(Error::StreamError {
                        code: "repetition_loop".to_owned(),
                        kind: "client_abort".to_owned(),
                        message: format!("repetition loop detected in response tail: {window}"),
                    });
                }
            }
            parsed_chunks.push(parsed);
        }
        payloads.push(payload);
    }
    Ok(())
}

/// 读取 SSE 字节流，返回按 `\n` 切出且已剥 `data:` 前缀的数据载荷列表。
///
/// 执行四条纪律：跨块切行、`data:` 字节层判定、`[DONE]` 完整性核验（兼容 EOF 无换行）、
/// 以及绝对 `queue_deadline` + 首字后 `idle` 两段预算，并强制 [`MAX_BODY_BYTES`] 与
/// 增量复读熔断。
pub async fn read_sse<S>(stream: S, queue: Duration, idle: Duration) -> Result<Vec<Vec<u8>>, Error>
where
    S: Stream<Item = Result<Vec<u8>, Error>>,
{
    Ok(read_sse_inner(
        stream,
        queue,
        idle,
        MAX_BODY_BYTES,
        tokio::time::Instant::now(),
    )
    .await?
    .payloads)
}

/// SSE 行缓冲（§6.10 纪律 ①②③）。
///
/// 累积字节 + 只扫描新增区段的游标 + 每批 `drain(..consumed)`（纪律 ①）。
struct Sse {
    /// 未消费的字节（行首的半行 + 尚未扫描的新字节）。
    buf: Vec<u8>,
    /// 扫描游标：`buf` 中已扫描过的位置（其前无未处理的换行）。
    scan: usize,
    /// 已收字节数（`Incomplete { got }` 的载荷）。
    got: u64,
    /// 是否见到 `[DONE]`（完整性判据，纪律 ③）。
    saw_done: bool,
}

impl Sse {
    /// 空缓冲。
    fn new() -> Sse {
        Sse {
            buf: Vec::new(),
            scan: 0,
            got: 0,
            saw_done: false,
        }
    }

    /// 喂入一块字节，返回本次完成的 SSE 载荷（已剥 `data:` 前缀）。
    fn push(&mut self, chunk: &[u8]) -> Vec<Vec<u8>> {
        self.got = self
            .got
            .saturating_add(u64::try_from(chunk.len()).unwrap_or(u64::MAX));
        self.buf.extend_from_slice(chunk);
        let mut payloads: Vec<Vec<u8>> = Vec::new();
        let mut line_start = 0usize;
        let mut pos = self.scan;
        while pos < self.buf.len() {
            let Some(offset) = self.buf[pos..].iter().position(|byte| *byte == b'\n') else {
                break;
            };
            let end = pos + offset;
            // 先取出行判定结果（owned），再改本结构的其它字段：不把 `self.buf` 的
            // 借用带进 match 臂。
            let line = sse_payload(&self.buf[line_start..end]);
            match line {
                Line::Data(payload) => payloads.push(payload),
                Line::Done => {
                    self.saw_done = true;
                    line_start = end + 1;
                    break;
                }
                Line::Skip => {}
            }
            line_start = end + 1;
            pos = line_start;
        }
        if line_start > 0 {
            self.buf.drain(..line_start);
        }
        self.scan = self.buf.len();
        payloads
    }

    /// 流末冲刷未以 `\n` 结尾的残留行（兼容 EOF 紧跟 `data: [DONE]` 无换行）。
    fn finish_trailing(&mut self) -> Result<Vec<Vec<u8>>, Error> {
        if self.saw_done || self.buf.is_empty() {
            return Ok(Vec::new());
        }
        let line = sse_payload(&self.buf);
        self.buf.clear();
        self.scan = 0;
        match line {
            Line::Data(payload) => Ok(vec![payload]),
            Line::Done => {
                self.saw_done = true;
                Ok(Vec::new())
            }
            Line::Skip => Ok(Vec::new()),
        }
    }

    /// 收流结束：未见 `[DONE]` ⇒ `Err(Error::Incomplete { got })`（纪律 ③）。
    fn ensure_done(self) -> Result<(), Error> {
        if self.saw_done {
            Ok(())
        } else {
            Err(Error::Incomplete { got: self.got })
        }
    }
}

/// 一条 SSE 行的判定结果：数据 / 完整性标记 / 跳过，三变体可判别。
enum Line {
    /// 一条数据载荷（已剥 `data:` 前缀）。
    Data(Vec<u8>),
    /// 完整性标记 `[DONE]`。
    Done,
    /// 非数据行（空行、注释行、`event:` 行等）。
    Skip,
}

/// SSE 行的字节层判定：只认 `data:` 前缀；`[DONE]` 另作完整性判据（纪律 ②③）。
fn sse_payload(line: &[u8]) -> Line {
    let line = match line.strip_suffix(b"\r") {
        Some(trimmed) => trimmed,
        None => line,
    };
    let Some(rest) = line.strip_prefix(b"data:") else {
        return Line::Skip;
    };
    let payload = rest.trim_ascii();
    if payload.is_empty() {
        return Line::Skip;
    }
    if payload == b"[DONE]".as_slice() {
        return Line::Done;
    }
    Line::Data(payload.to_vec())
}

/// 聚合单次解析后的流式载荷：文本按增量拼接，`usage` 取最后一条带 `usage` 的载荷，
/// reasoning **只计数不回退**（三别名全读，见 [`REASONING_ALIASES`]）。
pub(super) fn aggregate_parsed(
    chunks: Vec<ParsedChunk>,
    ttft_ms: Option<u64>,
    total_ms: u64,
) -> RawReply {
    let mut text = String::new();
    let mut usage = Usage::default();
    let mut usage_present = false;
    let mut reasoning_chars: u32 = 0;
    let mut incomplete = false;
    for chunk in chunks {
        incomplete |= chunk.finish_reason_length;
        if let Some(delta) = chunk.delta
            && !delta.is_empty()
        {
            text.push_str(&delta);
        }
        reasoning_chars = reasoning_chars.saturating_add(chunk.reasoning_chars);
        if let Some(seen) = chunk.usage {
            usage = seen;
            usage_present = true;
        }
    }
    RawReply {
        text,
        usage,
        usage_present,
        saw_done: true,
        reasoning_chars,
        incomplete,
        ttft_ms,
        total_ms,
    }
}

pub(super) fn finish_reason_is_length(payload: &[u8]) -> bool {
    serde_json::from_slice::<serde_json::Value>(payload)
        .ok()
        .and_then(|value| {
            value
                .get("choices")?
                .get(0)?
                .get("finish_reason")?
                .as_str()
                .map(str::to_owned)
        })
        .is_some_and(|reason| reason == "length")
}

/// 入站 reasoning 的三个别名（字面单一源）。
///
/// 本表次序即读取次序。
const REASONING_ALIASES: [&str; 3] = ["reasoning_content", "reasoning", "reasoning_text"];

/// 取一个容器（`delta` / `message`）下的 reasoning 文本：三别名全读、按
/// [`REASONING_ALIASES`] 的次序取**首个非空**。
fn reasoning_in(container: &serde_json::Value) -> Option<&str> {
    REASONING_ALIASES
        .iter()
        .filter_map(|alias| container.get(*alias).and_then(serde_json::Value::as_str))
        .find(|text| !text.is_empty())
}

/// 非流式应答里的 reasoning 字符数（`choices[0].message` 下的三别名）。
pub(super) fn reasoning_chars_of_message(raw: &str) -> u32 {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(raw) else {
        return 0;
    };
    let Some(message) = value
        .get("choices")
        .and_then(|choices| choices.get(0))
        .and_then(|first| first.get("message"))
    else {
        return 0;
    };
    reasoning_in(message).map_or(0, char_count)
}

/// 字符计数（`u32` 口径，越界落 `u32::MAX`，不用 `as` 截断——F17）。
fn char_count(text: &str) -> u32 {
    u32::try_from(text.chars().count()).unwrap_or(u32::MAX)
}

/// 取非流式应答里的模型文本（`choices[0].message.content`）。
///
/// 取不到 ⇒ `None`（调用方回退到应答正文本身）。
pub(super) fn content_of(raw: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(raw).ok()?;
    let content = value
        .get("choices")?
        .get(0)?
        .get("message")?
        .get("content")?
        .as_str()?;
    Some(content.to_string())
}

/// 取一条 SSE 载荷里的 `usage`（`include_usage` 时服务端在流末附上）。
pub(super) fn usage_of_payload(payload: &[u8]) -> Option<Usage> {
    let value: serde_json::Value = serde_json::from_slice(payload).ok()?;
    value.get("usage").map(|usage| Usage {
        prompt_tokens: count_of(usage.get("prompt_tokens")),
        completion_tokens: count_of(usage.get("completion_tokens")),
        total_tokens: count_of(usage.get("total_tokens")),
    })
}

/// 取非流式应答正文里的 `usage`（缺失的槽落 0，不伪造）。
pub(super) fn usage_of_body(body: &[u8]) -> Usage {
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(body) else {
        return Usage::default();
    };
    let Some(usage) = value.get("usage") else {
        return Usage::default();
    };
    Usage {
        prompt_tokens: count_of(usage.get("prompt_tokens")),
        completion_tokens: count_of(usage.get("completion_tokens")),
        total_tokens: count_of(usage.get("total_tokens")),
    }
}

/// 一个 token 计数（缺失或越界 ⇒ 0）。
fn count_of(value: Option<&serde_json::Value>) -> u32 {
    value
        .and_then(|value| value.as_u64())
        .and_then(|count| u32::try_from(count).ok())
        .unwrap_or(0)
}
