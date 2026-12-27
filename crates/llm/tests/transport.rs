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
