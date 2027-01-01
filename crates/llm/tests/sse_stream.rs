//! SSE 切行四纪律（§6.10 纪律 ①②③④）。
//!
//! 断言面：
//!
//! - 一行跨两个块不得被截断（纪律 ①：按 `\n` 切行不按块切）；
//! - `data:` 前缀在字节层判定（纪律 ②：`strip_prefix(b"data:")` + `trim_ascii()`）；
//! - 只发一片不发 `[DONE]` ⇒ `Err(Error::Incomplete { got })` 且携带字节数（纪律 ③）；
//! - 首片后停顿超空闲档 ⇒ `Err(Error::StreamIdle)`，耗时落在空闲档附近而非停顿
//!   全长（纪律 ④ + 两段预算）。
//!
//! 读取面是 `transport::read_sse`：它只吃字节流，故本文件不需要起 HTTP 服务，
//! 用 `futures_util::stream` 造块流即可（零网络）。

#![expect(clippy::unwrap_used, reason = "测试")]

use std::time::{Duration, Instant};

use futures_util::StreamExt;
use futures_util::stream;
use llm::Error;
use llm::transport::read_sse;
use support::assert_matches;

/// 一块数据载荷的 SSE 行（`data: <json>\n\n`）。
fn line(delta: &str) -> Vec<u8> {
    format!("data: {{\"choices\":[{{\"delta\":{{\"content\":\"{delta}\"}}}}]}}\n\n").into_bytes()
}

/// 收流标记。
fn done() -> Vec<u8> {
    b"data: [DONE]\n\n".to_vec()
}

#[tokio::test]
async fn error_after_content_without_done_stops_the_stream() {
    let block = b"data: {\"choices\":[{\"delta\":{\"content\":\"partial\"}}]}\n\ndata: {\"error\":{\"code\":\"engine_not_ready\",\"message\":\"failed\"}}\n\n".to_vec();
    let chunks: Vec<Result<Vec<u8>, Error>> = vec![Ok(block)];
    let error = read_sse(
        stream::iter(chunks),
        Duration::from_secs(1),
        Duration::from_secs(1),
    )
    .await
    .unwrap_err();
    assert!(error.to_string().contains("engine_not_ready"));
}

#[tokio::test]
async fn error_word_in_content_is_not_an_error_frame() {
    let chunks: Vec<Result<Vec<u8>, Error>> = vec![Ok(line("error")), Ok(done())];
    assert!(
        read_sse(
            stream::iter(chunks),
            Duration::from_secs(1),
            Duration::from_secs(1)
        )
        .await
        .is_ok()
    );
}

#[tokio::test]
async fn error_frame_split_inside_utf8_is_preserved() {
    let bytes = "data: {\"error\":{\"code\":\"failed\",\"type\":\"server_error\",\"message\":\"错误\"}}\n\n".as_bytes();
    let at = bytes.iter().position(|b| *b == 0xe9).unwrap() + 1;
    let chunks: Vec<Result<Vec<u8>, Error>> =
        vec![Ok(bytes[..at].to_vec()), Ok(bytes[at..].to_vec())];
    let error = read_sse(
        stream::iter(chunks),
        Duration::from_secs(1),
        Duration::from_secs(1),
    )
    .await
    .unwrap_err();
    assert!(error.to_string().contains("错误"));
}

#[tokio::test]
async fn frames_after_done_in_same_chunk_are_ignored() {
    let block = b"data: {\"choices\":[{\"delta\":{\"content\":\"ok\"}}]}\n\ndata: [DONE]\n\ndata: {\"error\":{\"code\":\"late\"}}\n\n".to_vec();
    let chunks: Vec<Result<Vec<u8>, Error>> = vec![Ok(block)];
    let payloads = read_sse(
        stream::iter(chunks),
        Duration::from_secs(1),
        Duration::from_secs(1),
    )
    .await
    .unwrap();
    assert_eq!(payloads.len(), 1);
}

/// 纪律 ①：一行跨两个块不得被截断。
#[tokio::test]
async fn line_split_across_chunks_is_not_truncated() {
    let whole = line("你好");
    let at = whole.len() / 2;
    let first = whole[..at].to_vec();
    let second = whole[at..].to_vec();
    let chunks: Vec<Result<Vec<u8>, Error>> = vec![Ok(first), Ok(second), Ok(done())];

    let payloads = read_sse(
        stream::iter(chunks),
        Duration::from_secs(1),
        Duration::from_secs(1),
    )
    .await
    .unwrap();
    assert_eq!(payloads.len(), 1, "跨块的一行只产出一条载荷");
    let text = String::from_utf8(payloads[0].clone()).unwrap();
    assert!(text.contains("你好"), "跨块的行不得被截断：{text}");
}

/// 纪律 ①：一块含多行时逐行切出（不丢不并）。
#[tokio::test]
async fn multiple_lines_in_one_chunk_are_split() {
    let mut block = line("a");
    block.extend_from_slice(&line("b"));
    block.extend_from_slice(&done());
    let chunks: Vec<Result<Vec<u8>, Error>> = vec![Ok(block)];

    let payloads = read_sse(
        stream::iter(chunks),
        Duration::from_secs(1),
        Duration::from_secs(1),
    )
    .await
    .unwrap();
    assert_eq!(payloads.len(), 2);
}

/// 纪律 ②：`data:` 前缀在字节层判定——带前导空白的行不是数据行，`\r\n` 行尾被吃掉，
/// 载荷两侧空白被 `trim_ascii` 去掉。
#[tokio::test]
async fn data_prefix_is_judged_on_bytes() {
    let mut block = b"event: message\r\n".to_vec();
    block.extend_from_slice(b"data: {\"choices\":[{\"delta\":{\"content\":\"x\"}}]}  \r\n\r\n");
    block.extend_from_slice(b" data: not-a-data-line\n\n");
    block.extend_from_slice(&done());
    let chunks: Vec<Result<Vec<u8>, Error>> = vec![Ok(block)];

    let payloads = read_sse(
        stream::iter(chunks),
        Duration::from_secs(1),
        Duration::from_secs(1),
    )
    .await
    .unwrap();
    assert_eq!(
        payloads.len(),
        1,
        "只有真 data: 行是载荷（event: 行与缩进行都不是）"
    );
    let payload = payloads[0].clone();
    assert!(
        payload.starts_with(b"{\"choices\"".as_slice()),
        "载荷必须已剥 data: 前缀与两侧空白：{}",
        String::from_utf8_lossy(&payload)
    );
    assert!(
        !payload.ends_with(b" ".as_slice()),
        "trim_ascii 必须吃掉尾部空白"
    );
}

/// 纪律 ④：坏块跳过不中断流（JSON 坏的行不产出载荷，后续行照常）。
#[tokio::test]
async fn bad_payload_is_skipped_without_breaking_stream() {
    let mut block = b"data: {not json\n\n".to_vec();
    block.extend_from_slice(&line("ok"));
    block.extend_from_slice(&done());
    let chunks: Vec<Result<Vec<u8>, Error>> = vec![Ok(block)];

    let payloads = read_sse(
        stream::iter(chunks),
        Duration::from_secs(1),
        Duration::from_secs(1),
    )
    .await
    .unwrap();
    assert_eq!(payloads.len(), 2, "坏块照样作为载荷交出去，由上层跳过");
}

/// 纪律 ③：只发一片不发 `[DONE]` ⇒ `Err(Error::Incomplete { got })` 且携带字节数。
#[tokio::test]
async fn missing_done_is_incomplete_with_byte_count() {
    let chunk = line("半截");
    let expected: u64 = u64::try_from(chunk.len()).unwrap();
    let chunks: Vec<Result<Vec<u8>, Error>> = vec![Ok(chunk)];

    let err = read_sse(
        stream::iter(chunks),
        Duration::from_secs(1),
        Duration::from_secs(1),
    )
    .await
    .unwrap_err();
    assert_matches!(err, Error::Incomplete { got } if got == expected);
}

/// 纪律 ③：一块都不来（空流）也报 `Incomplete { got: 0 }`。
#[tokio::test]
async fn empty_stream_is_incomplete_with_zero_bytes() {
    let chunks: Vec<Result<Vec<u8>, Error>> = Vec::new();
    let err = read_sse(
        stream::iter(chunks),
        Duration::from_secs(1),
        Duration::from_secs(1),
    )
    .await
    .unwrap_err();
    assert_matches!(err, Error::Incomplete { got: 0 });
}

/// 纪律 ④ + 两段预算：首片后停顿超空闲档 ⇒ `Err(Error::StreamIdle)`，且耗时落在
/// 空闲档附近（不是停顿全长）——两段预算的切换点是「首个非空 `delta.content`」。
#[tokio::test]
async fn idle_after_first_content_is_stream_idle() {
    let pauser = Duration::from_millis(600);
    let idle = Duration::from_millis(120);
    let chunks =
        stream::iter(vec![Ok(line("首"))]).chain(stream::pending::<Result<Vec<u8>, Error>>());

    let started = Instant::now();
    let err = tokio::time::timeout(
        Duration::from_secs(5),
        read_sse(chunks, Duration::from_secs(1), idle),
    )
    .await
    .unwrap()
    .unwrap_err();
    let elapsed = started.elapsed();

    assert_matches!(err, Error::StreamIdle { .. });
    assert!(
        elapsed < pauser,
        "耗时必须落在空闲档附近而非停顿全长：{elapsed:?}"
    );
}

/// 纪律 ④：首字**之前**的停顿吃排队档（`QueueBudget`），不吃空闲档。
#[tokio::test]
async fn stall_before_first_content_is_queue_budget() {
    let chunks = stream::pending::<Result<Vec<u8>, Error>>();
    let started = Instant::now();
    let err = tokio::time::timeout(
        Duration::from_secs(5),
        read_sse(chunks, Duration::from_millis(80), Duration::from_secs(1)),
    )
    .await
    .unwrap()
    .unwrap_err();
    let elapsed = started.elapsed();

    assert_matches!(err, Error::QueueBudget { .. });
    assert!(elapsed < Duration::from_secs(1), "该走排队档：{elapsed:?}");
}

/// 纪律 ④：只有 `role` 块（`delta.content` 为 null / 空）不算「首字」——仍走排队档。
#[tokio::test]
async fn role_only_chunk_does_not_switch_budget() {
    let role_only = b"data: {\"choices\":[{\"delta\":{\"role\":\"assistant\"}}]}\n\n".to_vec();
    let chunks =
        stream::iter(vec![Ok(role_only)]).chain(stream::pending::<Result<Vec<u8>, Error>>());

    let err = tokio::time::timeout(
        Duration::from_secs(5),
        read_sse(chunks, Duration::from_millis(80), Duration::from_secs(1)),
    )
    .await
    .unwrap()
    .unwrap_err();
    assert_matches!(err, Error::QueueBudget { .. });
}

/// EOF 紧跟 `data: [DONE]` 无换行时仍视为正常收流。
#[tokio::test]
async fn trailing_done_without_newline_succeeds() {
    let block = b"data: {\"choices\":[{\"delta\":{\"content\":\"ok\"}}]}\n\ndata: [DONE]".to_vec();
    let payloads = read_sse(
        stream::iter(vec![Ok(block)]),
        Duration::from_secs(1),
        Duration::from_secs(1),
    )
    .await
    .unwrap();
    assert_eq!(payloads.len(), 1);
}

/// 字符串形态的 SSE 错误帧（`{"error": "..."}`）也能中止并上抛。
#[tokio::test]
async fn string_typed_sse_error_aborts_stream() {
    let block = b"data: {\"error\":\"rate limit hit\"}\n\n".to_vec();
    let err = read_sse(
        stream::iter(vec![Ok(block)]),
        Duration::from_secs(1),
        Duration::from_secs(1),
    )
    .await
    .unwrap_err();
    assert_matches!(err, Error::StreamError { message, .. } if message.contains("rate limit hit"));
}

/// 首字前持续收到空增量不得重置排队预算（绝对 `queue_deadline`）。
#[tokio::test]
async fn empty_deltas_do_not_reset_queue_deadline() {
    let empty_delta = b"data: {\"choices\":[{\"delta\":{\"content\":\"\"}}]}\n\n".to_vec();
    let chunks = stream::unfold(empty_delta, |item| async move {
        tokio::time::sleep(Duration::from_millis(25)).await;
        Some((Ok(item.clone()), item))
    });
    let err = tokio::time::timeout(
        Duration::from_secs(2),
        read_sse(chunks, Duration::from_millis(90), Duration::from_secs(1)),
    )
    .await
    .unwrap()
    .unwrap_err();
    assert_matches!(err, Error::QueueBudget { .. });
}

/// 流式应答体超 `MAX_BODY_BYTES` 时提前中止并报 `Error::BodyTooLarge`。
#[tokio::test]
async fn sse_stream_enforces_max_body_bytes() {
    let limit = llm::transport::MAX_BODY_BYTES;
    let oversized = vec![b' '; limit + 1];
    let err = read_sse(
        stream::iter(vec![Ok(oversized)]),
        Duration::from_secs(1),
        Duration::from_secs(1),
    )
    .await
    .unwrap_err();
    assert_matches!(err, Error::BodyTooLarge { limit: got } if got == u64::try_from(limit).unwrap());
}
