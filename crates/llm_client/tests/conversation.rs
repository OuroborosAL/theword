//! 多轮结构化出口（`chat_turns_audit`）：消息顺序、尾轮约束、上下文剩余空间截断。
//!
//! mock：回环 `TcpListener` + 按路径路由（`/v1/tokenize/count` 返回固定 token 数，
//! `/v1/chat/completions` 返回 SSE），并记录每次生成请求的 JSON body。

#![expect(clippy::unwrap_used, clippy::expect_used, reason = "测试夹具与断言")]

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use kernel_schema::chat_json::State;
use kernel_schema::consts::{Domain, Model};
use kernel_schema::port::Ctx;
use llm_client::client::{Client, Config};
use llm_client::jsonsafe::{Turn, TurnRole, Turns};

/// 内容是 `{"choice":2}` 的可用应答。
const SSE_OK: &str = concat!(
    "data: {\"choices\":[{\"delta\":{\"content\":\"{\\\"choice\\\":2}\"}}]}\n\n",
    "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":11,\"completion_tokens\":7,\"total_tokens\":18}}\n\n",
    "data: [DONE]\n\n",
);

/// 已记录的生成请求体（按到达顺序）。
type Recorded = Arc<Mutex<Vec<serde_json::Value>>>;

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

/// 读满一个 HTTP 请求（头 + `Content-Length` 指定的 body）。
fn read_request(stream: &mut TcpStream) -> (String, String) {
    let mut data = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        let read = stream.read(&mut chunk).unwrap_or(0);
        if read == 0 {
            return (String::new(), String::new());
        }
        data.extend_from_slice(&chunk[..read]);
        let Some(end) = find(&data, b"\r\n\r\n") else {
            continue;
        };
        let head = String::from_utf8_lossy(&data[..end]).to_string();
        let length = head
            .lines()
            .filter_map(|line| {
                let lower = line.to_ascii_lowercase();
                lower
                    .strip_prefix("content-length:")
                    .and_then(|value| value.trim().parse::<usize>().ok())
            })
            .next()
            .unwrap_or(0);
        if data.len() >= end + 4 + length {
            let path = head
                .lines()
                .next()
                .unwrap_or("")
                .split_whitespace()
                .nth(1)
                .unwrap_or("")
                .to_string();
            let body = String::from_utf8_lossy(&data[end + 4..end + 4 + length]).to_string();
            return (path, body);
        }
    }
}

/// 启动 mock：`tokens` 是 `/v1/tokenize/count` 的固定返回值。
fn spawn_mock(tokens: usize) -> (u16, Recorded) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("绑定回环端口");
    let port = listener.local_addr().expect("读本地地址").port();
    let recorded: Recorded = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&recorded);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let (path, body) = read_request(&mut stream);
            let (content_type, payload) = if path == "/v1/tokenize/count" {
                (
                    "application/json",
                    format!("{{\"prompt_tokens\":{tokens}}}"),
                )
            } else if path == "/v1/tokenize/text-count" {
                // 输入闸实测：mock 返回小计数（远低于 8192）让合规输入通过。
                (
                    "application/json",
                    "{\"tokens\":100}".to_string(),
                )
            } else {
                sink.lock()
                    .unwrap()
                    .push(serde_json::from_str(&body).unwrap_or(serde_json::Value::Null));
                ("text/event-stream", SSE_OK.to_string())
            };
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                payload.len()
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(payload.as_bytes());
        }
    });
    (port, recorded)
}

fn client_for(port: u16) -> Client {
    let config: Config = serde_json::from_value(serde_json::json!({
        "scheme": "http",
        "host": "127.0.0.1",
        "port": port,
        "timeout_s": 30,
        "allow_hosts": ["127.0.0.0/8"],
    }))
    .expect("反序列化配置");
    Client::new(config).unwrap()
}

fn context() -> Ctx<'static> {
    Ctx {
        kind: Model::JudgeClassify,
        domain: Domain::Decon,
        run_dir: None,
    }
}

fn turn(role: TurnRole, content: &str) -> Turn {
    Turn {
        role,
        content: content.to_string(),
    }
}

fn turns(messages: Vec<Turn>, context_tokens: u32) -> Turns {
    Turns {
        model: "test-model".to_string(),
        messages,
        schema_json: Some("{\"type\":\"object\"}".to_string()),
        temperature: 0.0,
        timeout: Some(Duration::from_secs(10)),
        context_tokens,
    }
}

fn ordered_messages() -> Vec<Turn> {
    vec![
        turn(TurnRole::System, "immutable system"),
        turn(TurnRole::User, "chunk 1"),
        turn(TurnRole::Assistant, "{\"choice\":1}"),
        turn(TurnRole::User, "chunk 2"),
    ]
}

#[tokio::test]
async fn turns_send_messages_in_order_and_parse_structured_reply() {
    let (port, recorded) = spawn_mock(100);
    let client = client_for(port);
    let (reply, _row) = client
        .chat_turns_audit(&turns(ordered_messages(), 16_384), &context())
        .await
        .unwrap();
    assert_eq!(reply.state(), State::Ok);
    let requests = recorded.lock().unwrap();
    assert_eq!(requests.len(), 1);
    let messages = requests[0]["messages"].as_array().unwrap();
    let roles: Vec<&str> = messages
        .iter()
        .map(|message| message["role"].as_str().unwrap())
        .collect();
    assert_eq!(roles, ["system", "user", "assistant", "user"]);
    assert_eq!(messages[2]["content"], "{\"choice\":1}");
    assert!(requests[0]["response_format"].is_object());
}

#[tokio::test]
async fn turns_must_end_with_user_and_fail_closed_without_request() {
    let (port, recorded) = spawn_mock(100);
    let client = client_for(port);
    let mut messages = ordered_messages();
    messages.push(turn(TurnRole::Assistant, "dangling"));
    let error = client
        .chat_turns_audit(&turns(messages, 16_384), &context())
        .await
        .unwrap_err();
    assert!(error.note.contains("end with a user turn"));
    assert!(recorded.lock().unwrap().is_empty());
}

#[tokio::test]
async fn turns_reject_misplaced_system_and_empty_content() {
    let (port, recorded) = spawn_mock(100);
    let client = client_for(port);
    let misplaced = vec![
        turn(TurnRole::User, "chunk"),
        turn(TurnRole::System, "late system"),
        turn(TurnRole::User, "question"),
    ];
    let error = client
        .chat_turns_audit(&turns(misplaced, 16_384), &context())
        .await
        .unwrap_err();
    assert!(error.note.contains("system turn must be the first"));
    let blank = vec![turn(TurnRole::User, "   ")];
    let error = client
        .chat_turns_audit(&turns(blank, 16_384), &context())
        .await
        .unwrap_err();
    assert!(error.note.contains("empty"));
    assert!(recorded.lock().unwrap().is_empty());
}

#[tokio::test]
async fn turns_prompt_without_output_room_fails_closed() {
    let (port, recorded) = spawn_mock(16);
    let client = client_for(port);
    let error = client
        .chat_turns_audit(&turns(ordered_messages(), 16), &context())
        .await
        .unwrap_err();
    assert!(error.note.contains("no output room"));
    assert!(recorded.lock().unwrap().is_empty());
}

#[tokio::test]
async fn turns_never_send_a_generation_cap() {
    // 2026-12-19 裁决：max_new 不是真东西——线上请求体永不带 max_tokens，
    // 生成由 schema 自然终止。本哨兵钉死这条线：请求体里出现 max_tokens 键即失败。
    let (port, recorded) = spawn_mock(100);
    let client = client_for(port);
    let request = turns(ordered_messages(), 1_000);
    client.chat_turns_audit(&request, &context()).await.unwrap();
    let requests = recorded.lock().unwrap();
    assert!(requests[0].get("max_tokens").is_none());
    assert_eq!(requests[0]["reasoning_effort"], "none");
}

#[tokio::test]
async fn turns_reasoning_effort_is_configurable() {
    let (port, recorded) = spawn_mock(100);
    let client = client_for(port).with_reasoning_effort(Some("low".to_owned()));
    let request = turns(ordered_messages(), 1_000);
    client.chat_turns_audit(&request, &context()).await.unwrap();
    let requests = recorded.lock().unwrap();
    assert_eq!(requests[0]["reasoning_effort"], "low");
    drop(requests);

    let (port_omit, recorded_omit) = spawn_mock(100);
    let client_omit = client_for(port_omit).with_reasoning_effort(None);
    client_omit
        .chat_turns_audit(&request, &context())
        .await
        .unwrap();
    let requests_omit = recorded_omit.lock().unwrap();
    assert!(requests_omit[0].get("reasoning_effort").is_none());
}
