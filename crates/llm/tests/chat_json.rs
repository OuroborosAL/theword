//! `Port` 三出口与调用审计行（本地 mock，不走外网）。
//!
//! mock 说明：本地 `std::net::TcpListener` + 手写 HTTP/1.1 响应（工作区依赖清单里没有
//! 第三方 mock crate；tokio 未开 `net` feature，故不用 `tokio::net`）。

#![expect(clippy::unwrap_used, clippy::expect_used, reason = "测试夹具与断言")]

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use kernel::schema::chat_json::Error as Rejection;
use kernel::schema::chat_json::State;
use kernel::schema::consts::{Domain, Model};
use kernel::schema::port::{Ctx, Kind, Request};
use llm::client::{Client, Config};
use support::assert_matches;

/// 内容是 `{"choice":2}` 的可用应答。
const SSE_OK: &str = concat!(
    "data: {\"choices\":[{\"delta\":{\"content\":\"{\\\"choice\\\":2}\"}}]}\n\n",
    "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":11,\"completion_tokens\":7,\"total_tokens\":18}}\n\n",
    "data: [DONE]\n\n",
);

/// 内容是空对象 `{}` 的应答（合法空值 ⇒ `Empty` 态）。
const SSE_EMPTY: &str = concat!(
    "data: {\"choices\":[{\"delta\":{\"content\":\"{}\"}}]}\n\n",
    "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":3,\"completion_tokens\":0,\"total_tokens\":3}}\n\n",
    "data: [DONE]\n\n",
);

/// 内容不是 JSON 的应答（解析耗尽 ⇒ `Failed` 态）。
const SSE_BROKEN: &str = concat!(
    "data: {\"choices\":[{\"delta\":{\"content\":\"not-json\"}}]}\n\n",
    "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":3,\"completion_tokens\":0,\"total_tokens\":3}}\n\n",
    "data: [DONE]\n\n",
);

/// 内容是 `{"text":"hello"}` 的应答（文本出口用）。
const SSE_TEXT: &str = concat!(
    "data: {\"choices\":[{\"delta\":{\"content\":\"{\\\"text\\\":\\\"hello\\\"}\"}}]}\n\n",
    "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":5,\"completion_tokens\":2,\"total_tokens\":7}}\n\n",
    "data: [DONE]\n\n",
);

/// 内容不是 JSON 对象的应答（schema 要对象 ⇒ 形状不符 ⇒ `Failed` 态）。
const SSE_NOT_OBJECT: &str = concat!(
    "data: {\"choices\":[{\"delta\":{\"content\":\"[1,2]\"}}]}\n\n",
    "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":3,\"completion_tokens\":2,\"total_tokens\":5}}\n\n",
    "data: [DONE]\n\n",
);

/// 内容是被截断的 JSON（根值没闭合、也没有可抢救的完整嵌套值 ⇒ 抢救不出 ⇒ `Failed` 态）。
const SSE_TRUNCATED: &str = concat!(
    "data: {\"choices\":[{\"delta\":{\"content\":\"{\\\"choice\\\":\"}}]}\n\n",
    "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":3,\"completion_tokens\":2,\"total_tokens\":5}}\n\n",
    "data: [DONE]\n\n",
);

/// 本地 mock HTTP 服务：回环、随机端口、手写 HTTP/1.1 响应；按给定顺序逐个应答，序列用尽后
/// 重复最后一个（重试场景需要多次应答）。
///
/// 每条应答是 `(状态码, 响应体)`：状态码用于覆盖「八类网络 / 状态码失败 ⇒ `Err(Loud)`」。
fn spawn_mock(replies: Vec<(u16, &'static str)>) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("绑定回环端口");
    let port = listener.local_addr().expect("读本地地址").port();
    let replies = Arc::new(Mutex::new(replies));
    let counter = Arc::new(AtomicUsize::new(0));
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut buf = [0u8; 4096];
            let _ = stream.read(&mut buf);
            let index = counter.fetch_add(1, Ordering::Relaxed);
            let (code, body) = {
                let guard = replies.lock().unwrap_or_else(|poison| poison.into_inner());
                let last = guard.len().saturating_sub(1);
                guard[index.min(last)]
            };
            let head = format!(
                "HTTP/1.1 {code} {}\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                reason(code),
                body.len()
            );
            let mut response = head.into_bytes();
            response.extend_from_slice(body.as_bytes());
            let _ = stream.write_all(&response);
        }
    });
    port
}

/// 造一份指向 mock 的配置。
fn config_for(port: u16) -> Config {
    serde_json::from_value(serde_json::json!({
        "scheme": "http",
        "host": "127.0.0.1",
        "port": port,
        "timeout_s": 30,
        "allow_hosts": ["127.0.0.0/8"],
    }))
    .expect("反序列化配置")
}

/// 造一个指向 mock 的客户端。
fn client_for(port: u16) -> Client {
    Client::new(config_for(port)).unwrap()
}

/// 一次结构化请求（位点固定为 `JudgeClassify`）。
fn request() -> Request {
    Request {
        model: "test-model".to_string(),
        kind: Model::JudgeClassify,
        system: "system".to_string(),
        user: "user".to_string(),
        schema_json: Some("{\"type\":\"object\"}".to_string()),
        temperature: 0.0,
        timeout: Some(std::time::Duration::from_secs(10)),
    }
}

/// 一次调用的上下文。
fn context() -> Ctx<'static> {
    Ctx {
        kind: Model::JudgeClassify,
        domain: Domain::Decon,
        run_dir: None,
    }
}

#[tokio::test]
async fn configured_model_is_sent_in_the_http_request() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = Vec::new();
        let mut buffer = [0; 4096];
        loop {
            let n = stream.read(&mut buffer).unwrap();
            if n == 0 {
                break;
            }
            request.extend_from_slice(&buffer[..n]);
            if let Some(end) = request.windows(4).position(|v| v == b"\r\n\r\n") {
                let header = String::from_utf8_lossy(&request[..end]);
                let length: usize = header
                    .lines()
                    .find_map(|l| {
                        l.to_ascii_lowercase()
                            .strip_prefix("content-length:")
                            .map(|v| v.trim().parse().unwrap())
                    })
                    .unwrap();
                if request.len() >= end + 4 + length {
                    break;
                }
            }
        }
        write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", SSE_OK.len(), SSE_OK).unwrap();
        let end = request.windows(4).position(|v| v == b"\r\n\r\n").unwrap();
        serde_json::from_slice::<serde_json::Value>(&request[end + 4..]).unwrap()
    });
    let client = client_for(port).with_model("actual/model.gguf".into());
    client
        .chat_json_audit(&request(), &context())
        .await
        .unwrap();
    assert_eq!(server.join().unwrap()["model"], "actual/model.gguf");
}

/// 结构化出口：成功路径返回 `Ok` 态、载荷非空，并产出恰好一条审计行。
#[tokio::test]
async fn chat_json_exit_returns_ok_state_and_one_row() {
    let port = spawn_mock(vec![(200, SSE_OK)]);
    let client = client_for(port);
    let req = request();
    let (reply, row) = client
        .chat_json_audit(&req, &context())
        .await
        .expect("结构化调用");
    assert_matches!(reply.state(), State::Ok);
    assert!(reply.obj().is_some(), "成功态必须带载荷");
    assert_eq!(row.kind, req.kind, "审计行的位点必须与请求一致");
    assert!(row.attempts >= 1, "审计行的尝试次数必须与实际调用一致");
    assert!(row.attempts <= 3, "重试预算内（缺省重试 2 次 ⇒ 最多 3 次）");
    assert!(
        row.usage.total_tokens > 0,
        "审计行的 usage 必须带上实发 token 数"
    );
}

/// 文本出口：交付结果体的原始文本。
#[tokio::test]
async fn chat_text_exit_returns_the_raw_text() {
    let port = spawn_mock(vec![(200, SSE_TEXT)]);
    let client = client_for(port);
    let (text, row) = client
        .chat_text_audit(&request(), &context())
        .await
        .expect("文本调用");
    assert!(text.contains("hello"), "文本出口必须交付原始文本：{text}");
    assert_eq!(row.kind, Model::JudgeClassify);
}

/// 选择出口：命中 ⇒ `Ok(Some(下标))`。
#[tokio::test]
async fn chat_select_exit_returns_the_hit_index() {
    let port = spawn_mock(vec![(200, SSE_OK)]);
    let client = client_for(port);
    let (picked, _row) = client
        .chat_select_audit(&request(), &context())
        .await
        .expect("选择调用");
    assert_eq!(picked, Some(2), "命中下标必须是载荷里的选择值");
}

/// 选择出口读取 jsonsafe 已抢救的 `obj`，不回读带后缀的原文。
#[tokio::test]
async fn chat_select_reads_salvaged_obj_not_raw_text() {
    const SSE_SALVAGED_CHOICE: &str = concat!(
        "data: {\"choices\":[{\"delta\":{\"content\":\"{\\\"choice\\\":2} trailing\"}}]}\n\n",
        "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":3,\"completion_tokens\":2,\"total_tokens\":5}}\n\n",
        "data: [DONE]\n\n",
    );
    let port = spawn_mock(vec![(200, SSE_SALVAGED_CHOICE)]);
    let client = client_for(port);
    let (picked, _row) = client
        .chat_select_audit(&request(), &context())
        .await
        .expect("选择调用");
    assert_eq!(picked, Some(2), "抢救后的 obj 必须能选出下标");
}

/// 选择出口：无命中 ⇒ `Ok(None)`，不与 `Ok(Some(0))` 混淆。
#[tokio::test]
async fn chat_select_exit_returns_none_when_no_hit() {
    let port = spawn_mock(vec![(200, SSE_EMPTY)]);
    let client = client_for(port);
    let (picked, _row) = client
        .chat_select_audit(&request(), &context())
        .await
        .expect("选择调用");
    assert_eq!(picked, None, "无命中必须是 None，不是 Some(0)");
}

/// 三态：Ok / Empty / Failed 各有用例；非 `Ok` 时 `notes` 非空。
#[tokio::test]
async fn three_states_are_distinguished_and_notes_are_not_empty() {
    let port = spawn_mock(vec![(200, SSE_OK)]);
    let (reply, _row) = client_for(port)
        .chat_json_audit(&request(), &context())
        .await
        .expect("Ok 态");
    assert_matches!(reply.state(), State::Ok);

    let port = spawn_mock(vec![(200, SSE_EMPTY)]);
    let (reply, _row) = client_for(port)
        .chat_json_audit(&request(), &context())
        .await
        .expect("Empty 态");
    assert_matches!(reply.state(), State::Empty);

    let port = spawn_mock(vec![(200, SSE_BROKEN)]);
    let (reply, _row) = client_for(port)
        .chat_json_audit(&request(), &context())
        .await
        .expect("Failed 态（软失败不是错误面）");
    assert_matches!(reply.state(), State::Failed);
    let value = serde_json::to_value(&reply).expect("投影 Reply");
    let notes = value
        .get("notes")
        .and_then(serde_json::Value::as_array)
        .expect("notes 数组");
    assert!(!notes.is_empty(), "失败态必须带非空说明");
}

/// 审计行与实际调用一致：尝试次数与结果体里的尝试次数相等。
#[tokio::test]
async fn row_attempts_follow_the_actual_calls() {
    // 第一次应答是坏 JSON（软失败 ⇒ 自愈层重试），第二次是可用应答。
    let port = spawn_mock(vec![(200, SSE_BROKEN), (200, SSE_OK)]);
    let client = client_for(port);
    let (reply, row) = client
        .chat_json_audit(&request(), &context())
        .await
        .expect("重试后成功");
    assert_matches!(reply.state(), State::Ok);
    let value = serde_json::to_value(&reply).expect("投影 Reply");
    let attempts = value
        .get("attempts")
        .and_then(serde_json::Value::as_u64)
        .expect("attempts");
    assert_eq!(
        u64::from(row.attempts),
        attempts,
        "审计行的尝试次数必须与实际调用一致"
    );
    assert!(row.attempts >= 1, "尝试次数不得为零");
}

/// 抢救标记：审计行的 `salvaged` 与结果体一致。
#[tokio::test]
async fn salvaged_flag_mirrors_the_result_body() {
    let port = spawn_mock(vec![(200, SSE_OK)]);
    let client = client_for(port);
    let (reply, row) = client
        .chat_json_audit(&request(), &context())
        .await
        .expect("结构化调用");
    let value = serde_json::to_value(&reply).expect("投影 Reply");
    let salvaged = value
        .get("salvaged")
        .and_then(serde_json::Value::as_bool)
        .expect("salvaged");
    assert_eq!(row.salvaged, salvaged, "审计行的抢救标记必须与结果体一致");
}

/// 状态码短语（mock 应答行用）。
fn reason(code: u16) -> &'static str {
    match code {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        404 => "Not Found",
        409 => "Conflict",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        _ => "Status",
    }
}

/// 只 accept 不回包的 mock（首字迟迟不来 ⇒ 请求侧预算到期）。
fn spawn_silent_mock() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("绑定回环端口");
    let port = listener.local_addr().expect("读本地地址").port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut buf = [0u8; 4096];
            let _ = stream.read(&mut buf);
            std::thread::sleep(std::time::Duration::from_secs(2));
            drop(stream);
        }
    });
    port
}

/// 八类网络 / 状态码失败 ⇒ `Err(Loud)`（失败语义三分的第一分，`specs-merged.md:1993`）。
///
/// 八类逐条：401 / 404 / 400 / 409 / 503（状态码面）+ 连接被拒 / 断链（网络面）+
/// 首字超时（预算面）。
#[tokio::test]
async fn eight_hard_failures_are_loud_errors() {
    for (code, kind) in [
        (401u16, Kind::LlmUnauthorized),
        (404, Kind::LlmUnknownModel),
        (400, Kind::JsonCallError),
        (409, Kind::JsonCallError),
        (503, Kind::JsonCallError),
    ] {
        let port = spawn_mock(vec![(code, "")]);
        let client = client_for(port);
        let err = client
            .chat_json_audit(&request(), &context())
            .await
            .expect_err("状态码失败必须是 Err(Loud)");
        assert_eq!(err.kind, kind, "状态码 {code}");
        assert!(!err.note.is_empty(), "硬失败必须带诊断说明");
    }

    // 连接被拒：先占一个端口再放掉 ⇒ 该端口无人监听。
    let listener = TcpListener::bind("127.0.0.1:0").expect("绑定回环端口");
    let dead_port = listener.local_addr().expect("读本地地址").port();
    drop(listener);
    let client = client_for(dead_port);
    let err = client
        .chat_json_audit(&request(), &context())
        .await
        .expect_err("连接被拒是硬失败");
    assert!(!err.note.is_empty(), "硬失败必须带诊断说明");

    // 断链：服务端立刻断开，不给任何应答字节。
    let listener = TcpListener::bind("127.0.0.1:0").expect("绑定回环端口");
    let broken_port = listener.local_addr().expect("读本地地址").port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { continue };
            drop(stream);
        }
    });
    let client = client_for(broken_port);
    let err = client
        .chat_json_audit(&request(), &context())
        .await
        .expect_err("断链是硬失败");
    assert!(!err.note.is_empty(), "硬失败必须带诊断说明");

    // 首字超时：只 accept 不回包，请求侧预算到期。
    let port = spawn_silent_mock();
    let client = client_for(port);
    let mut req = request();
    req.timeout = Some(std::time::Duration::from_millis(200));
    let err = client
        .chat_json_audit(&req, &context())
        .await
        .expect_err("首字超时是硬失败");
    assert_eq!(err.kind, Kind::LlmTimeout);
}

/// 四类内容级失败 ⇒ `Ok(Reply { state: Failed, .. })`，不是 `Err`
/// （`specs-merged.md:1993` 的第二分）。
#[tokio::test]
async fn four_content_level_failures_are_ok_with_failed_state() {
    // ① 502 `structured_output_failed`（服务端结构化输出复核失败）。
    let port = spawn_mock(vec![(502, "")]);
    let client = client_for(port);
    let (reply, _row) = client
        .chat_json_audit(&request(), &context())
        .await
        .expect("502 是软失败");
    assert_matches!(reply.state(), State::Failed);

    // ② 解析耗尽（内容不是 JSON）。
    let port = spawn_mock(vec![(200, SSE_BROKEN)]);
    let client = client_for(port);
    let (reply, _row) = client
        .chat_json_audit(&request(), &context())
        .await
        .expect("解析耗尽是软失败");
    assert_matches!(reply.state(), State::Failed);

    // ③ schema 不符（schema 要对象、答复是数组）。
    let port = spawn_mock(vec![(200, SSE_NOT_OBJECT)]);
    let client = client_for(port);
    let (reply, _row) = client
        .chat_json_audit(&request(), &context())
        .await
        .expect("形状不符是软失败");
    assert_matches!(reply.state(), State::Failed);

    // ④ 截断且抢救不出（根值没闭合，也没有可抢救的完整嵌套值）。
    let port = spawn_mock(vec![(200, SSE_TRUNCATED)]);
    let client = client_for(port);
    let (reply, _row) = client
        .chat_json_audit(&request(), &context())
        .await
        .expect("截断软失败不是错误面");
    assert_matches!(reply.state(), State::Failed);
}

/// 非 `Ok` 态的 `notes` 必非空；空 `notes` 的失败结果体在**构造期**被拒
/// （`specs-merged.md:1993` 的第三分）。
#[test]
fn failed_reply_without_notes_is_rejected_at_construction() {
    let err = kernel::schema::chat_json::Reply::failed(
        Vec::new(),
        "",
        kernel::schema::chat_json::Usage::default(),
        0,
        0,
    )
    .expect_err("空 notes 必须被拒");
    assert_matches!(err, Rejection::FailedWithoutNotes);
}

/// 两次尝试之间必须退避 + 抖动（`specs-merged.md:1993`）：内容级失败重试一次时，
/// 两次尝试之间的等待**不少于**退避基数（200 ms）。
#[tokio::test]
async fn retries_wait_for_the_backoff() {
    let port = spawn_mock(vec![(200, SSE_BROKEN)]);
    let cfg = config_for(port);
    let http = llm::transport::build_http_client(&cfg).expect("建 HTTP 客户端");
    let transport = llm::transport::Transport::new(&http, cfg).expect("装配传输对象");
    let started = std::time::Instant::now();
    let reply = llm::jsonsafe::chat_json(&transport, &request(), &context(), 1)
        .await
        .expect("软失败不是错误面");
    let elapsed = started.elapsed();
    assert_matches!(reply.state(), State::Failed);
    assert!(
        elapsed >= std::time::Duration::from_millis(200),
        "两次尝试之间必须退避（实测 {elapsed:?}）"
    );
}
