//! 状态码 → 错误变体的穷举映射与禁重定向（§11.7.8 / §6.9 / M8.1.3）。
//!
//! 断言面：`map_status` 的 401 / 404 / 503 / `_` 四分支各一条（`500` / `400`
//! ⇒ `BadStatus { status, .. }` 且 `status` 等于原值；`503` ⇒ `BadStatusRetry`
//! 并携带 `retry_after_s`）；**409 两臂**（带 `Retry-After` ⇒ `BadStatusRetry`、
//! 不带 ⇒ `BadStatus`）；禁重定向用例（服务端回 `302` + `Location: /health`
//! ⇒ 客户端拿到 `302` 本身，不跟随）。

#![expect(clippy::unwrap_used, reason = "测试")]

mod common;

use common::{Mock, Response};
use llm::Error;
use llm::transport::map_status;
use support::assert_matches;

/// 401 ⇒ `Unauthorized`（载荷是应答正文的头部）。
#[test]
fn map_status_401_is_unauthorized() {
    let err = map_status(401, None, b"missing api key");
    assert_matches!(err, Error::Unauthorized(note) if note.contains("missing api key"));
}

/// 404 ⇒ `UnknownModel`（`03-推理后端与客户端.md:21`：客户端只把 404 判成未知模型）。
#[test]
fn map_status_404_is_unknown_model() {
    let err = map_status(404, None, b"model not found");
    assert_matches!(err, Error::UnknownModel(note) if note.contains("model not found"));
}

/// 其余非 2xx（500 / 400）⇒ `BadStatus`，且 `status` 保留原值。
#[test]
fn map_status_others_preserve_status() {
    for status in [500u16, 400] {
        let err = map_status(status, None, b"boom");
        assert_matches!(err, Error::BadStatus { status: got, .. } if got == status);
    }
}

/// `503` ⇒ `BadStatusRetry`：带 `Retry-After` 时携带秒数，无头时为 `None`。
#[test]
fn map_status_503_is_retryable_with_retry_after() {
    let err = map_status(503, Some(7), b"busy");
    assert_matches!(
        err,
        Error::BadStatusRetry {
            status: 503,
            retry_after_s: Some(7),
            ..
        }
    );

    let err = map_status(503, None, b"busy");
    assert_matches!(
        err,
        Error::BadStatusRetry {
            status: 503,
            retry_after_s: None,
            ..
        }
    );
}

/// `409` 带 `Retry-After` ⇒ `BadStatusRetry`（**信号不丢**）：控制面 `model_busy`
/// 的等待秒数必须透传。
#[test]
fn map_status_409_with_retry_after_is_retryable() {
    let err = map_status(409, Some(3), b"model_busy");
    assert_matches!(
        err,
        Error::BadStatusRetry {
            status: 409,
            retry_after_s: Some(3),
            ..
        }
    );
}

/// `409` **不带** `Retry-After` ⇒ `BadStatus`（`_` 臂的其余分支，不臆造等待信号）。
#[test]
fn map_status_409_without_retry_after_is_bad_status() {
    let err = map_status(409, None, b"model_busy");
    assert_matches!(err, Error::BadStatus { status: 409, .. });
}

/// `429` ⇒ `BadStatusRetry`（限流同样携带 `Retry-After` 秒数）。
#[test]
fn map_status_429_is_retryable_with_retry_after() {
    let err = map_status(429, Some(2), b"rate limit");
    assert_matches!(
        err,
        Error::BadStatusRetry {
            status: 429,
            retry_after_s: Some(2),
            ..
        }
    );

    let err = map_status(429, None, b"rate limit");
    assert_matches!(
        err,
        Error::BadStatusRetry {
            status: 429,
            retry_after_s: None,
            ..
        }
    );
}

/// `502` 也落在 `BadStatus`：本函数**不**把 502 变成别的变体（`jsonsafe` 依
/// `status == 502` 包成 `Reply::failed`，§11.7.10）。
#[test]
fn map_status_502_stays_bad_status() {
    let err = map_status(502, None, b"structured_output_failed");
    assert_matches!(err, Error::BadStatus { status: 502, .. });
}

/// 服务端回 `302` + `Location: /health` ⇒ 客户端不跟随：拿到的就是 `302` 本身，
/// 且服务端只收到**一次**请求、路径仍是原路径（§6.7 禁重定向）。
#[tokio::test]
async fn redirect_is_not_followed() {
    let mock = Mock::start();
    mock.enqueue(Response::Redirect {
        code: 302,
        location: "/health".to_string(),
    });
    let transport = common::transport(&mock);

    let err = transport.health().await.unwrap_err();
    assert_matches!(err, Error::BadStatus { status: 302, .. });

    let recorded = mock.recorded();
    assert_eq!(recorded.len(), 1, "禁重定向：不得再发第二次请求");
    assert_eq!(recorded[0].path, "/health");
    assert_eq!(recorded[0].method, "GET");
}

fn error_status(code: u16) -> Response {
    Response::Status {
        code,
        headers: vec![("content-type".to_string(), "application/json".to_string())],
        body: b"{\"error\":{\"code\":\"boom\"}}".to_vec(),
    }
}

fn sse_ok() -> Response {
    Response::Sse {
        chunks: vec![concat!(
            "data: {\"choices\":[{\"delta\":{\"content\":\"{\\\"choice\\\":2}\"}}]}\n\n",
            "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":1,\"completion_tokens\":1,\"total_tokens\":2}}\n\n",
            "data: [DONE]\n\n"
        )
        .as_bytes()
        .to_vec()],
        gap: std::time::Duration::ZERO,
    }
}

fn chat_request() -> kernel::schema::port::Request {
    kernel::schema::port::Request {
        model: "test-model".to_string(),
        kind: kernel::schema::consts::Model::JudgeClassify,
        system: "system".to_string(),
        user: "user".to_string(),
        schema_json: Some("{\"type\":\"object\"}".to_string()),
        temperature: 0.0,
        timeout: Some(std::time::Duration::from_secs(5)),
    }
}

fn chat_context() -> kernel::schema::port::Ctx<'static> {
    kernel::schema::port::Ctx {
        kind: kernel::schema::consts::Model::JudgeClassify,
        domain: kernel::schema::consts::Domain::Decon,
        run_dir: None,
    }
}

/// HalfOpen 探测若以非熔断错误结束（404），必须释放占用并重新打开；
/// 冷却后再探测应能打到服务端，而不是一直本地 503。
#[tokio::test]
async fn half_open_non_trip_probe_does_not_wedge_circuit() {
    use kernel::schema::port::Port;
    use llm::{CircuitConfig, CircuitState};

    let mock = Mock::start();
    // jsonsafe 对 5xx 会重试；冷却短于退避时，重试会变成 HalfOpen 探测。
    // 先把重试预算耗在 500 上，再让冷却后的探测打到 404。
    mock.enqueue(error_status(500));
    mock.enqueue(error_status(500));
    mock.enqueue(error_status(500));
    mock.enqueue(error_status(404));
    mock.enqueue(sse_ok());
    let client = llm::Client::new(common::config(mock.port()))
        .expect("client")
        .with_circuit_breaker(CircuitConfig::new(1, std::time::Duration::from_millis(40)));

    let _ = client
        .chat_json(&chat_request(), &chat_context())
        .await
        .expect_err("500 opens the breaker");
    assert_eq!(client.circuit_state(), CircuitState::Open);

    tokio::time::sleep(std::time::Duration::from_millis(80)).await;
    let probe = client
        .chat_json(&chat_request(), &chat_context())
        .await
        .expect_err("404 probe");
    assert!(
        !probe.note.contains("circuit breaker open"),
        "cooldown probe must reach the server: {}",
        probe.note
    );
    assert_eq!(client.circuit_state(), CircuitState::Open);

    tokio::time::sleep(std::time::Duration::from_millis(80)).await;
    let recovered = client
        .chat_json(&chat_request(), &chat_context())
        .await
        .expect("later probe must not stay wedged in HalfOpen");
    assert_eq!(recovered.state(), kernel::schema::chat_json::State::Ok);
    assert_eq!(client.circuit_state(), CircuitState::Closed);
    assert_eq!(mock.recorded().len(), 5);
}

/// HTTP 502 是结构化输出软失败，不得打开熔断器。
#[tokio::test]
async fn structured_output_502_does_not_open_circuit() {
    use kernel::schema::chat_json::State;
    use kernel::schema::port::Port;
    use llm::{CircuitConfig, CircuitState};

    let mock = Mock::start();
    mock.enqueue(error_status(502));
    mock.enqueue(error_status(502));
    let client = llm::Client::new(common::config(mock.port()))
        .expect("client")
        .with_circuit_breaker(CircuitConfig::new(1, std::time::Duration::from_secs(30)));

    let first = client
        .chat_json(&chat_request(), &chat_context())
        .await
        .expect("502 is a soft fail");
    assert_eq!(first.state(), State::Failed);
    assert_eq!(client.circuit_state(), CircuitState::Closed);

    let second = client
        .chat_json(&chat_request(), &chat_context())
        .await
        .expect("second 502 must still reach the server");
    assert_eq!(second.state(), State::Failed);
    assert_eq!(client.circuit_state(), CircuitState::Closed);
    assert_eq!(mock.recorded().len(), 2);
}

fn hang_listener() -> (u16, std::thread::JoinHandle<()>) {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("bind hang server");
    let port = listener.local_addr().expect("hang port").port();
    let server = std::thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let mut buf = [0u8; 1024];
            let _ = std::io::Read::read(&mut stream, &mut buf);
            std::thread::sleep(std::time::Duration::from_secs(30));
        }
    });
    (port, server)
}

/// RC10：生成面必须观察已绑定的取消令牌。
#[tokio::test]
async fn rc10_generation_observes_cancel() {
    use kernel::schema::port::{Cancel, Port};

    let (port, _server) = hang_listener();
    let client = llm::Client::new(common::config(port)).expect("client");
    let cancel = Cancel::new();
    client.transport().bind_cancel(cancel.clone());
    let req = chat_request();
    let ctx = chat_context();
    let started = std::time::Instant::now();
    let cancel_flag = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(40)).await;
        cancel_flag.cancel();
    });
    let err = client
        .chat_json(&req, &ctx)
        .await
        .expect_err("cancelled generation must fail");
    assert!(
        err.note.contains("cancelled") || err.note.contains("499"),
        "cancel note: {}",
        err.note
    );
    assert!(
        started.elapsed() < std::time::Duration::from_secs(2),
        "generation must abort on cancel instead of waiting the request budget"
    );
}

/// RC10：卸载必须观察已绑定的取消令牌。
#[tokio::test]
async fn rc10_unload_observes_cancel() {
    use kernel::schema::port::Cancel;

    let (port, _server) = hang_listener();
    let transport = {
        let cfg = common::config(port);
        let http = llm::transport::build_http_client(&cfg).expect("http");
        llm::transport::Transport::new(&http, cfg).expect("transport")
    };
    let cancel = Cancel::new();
    transport.bind_cancel(cancel.clone());
    let started = std::time::Instant::now();
    let cancel_flag = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(40)).await;
        cancel_flag.cancel();
    });
    let err = transport
        .model_unload("test-model")
        .await
        .expect_err("cancelled unload must fail");
    assert_matches!(err, Error::BadStatus { status: 499, .. });
    assert!(
        started.elapsed() < std::time::Duration::from_secs(2),
        "unload must abort on cancel instead of waiting UNLOAD_BUDGET"
    );
}
