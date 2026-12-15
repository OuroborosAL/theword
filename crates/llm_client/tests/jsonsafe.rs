//! `jsonsafe` 自愈层：三态、失败语义三分、重试与 `max_new` 翻倍（本地 mock，不走外网）。
//!
//! mock：`tests/common/mod.rs` 的本地回环服务（工作区依赖清单里没有第三方 mock crate）。
//! 「服务端迟迟不应答」的停顿档另用一个只 accept 不回包的本地回环监听器（同样不出网）。

#![expect(clippy::expect_used, reason = "测试夹具与断言")]

mod common;

use std::net::TcpListener;
use std::time::Duration;

use common::{Mock, Response};
use kernel_schema::chat_json::Error as Rejection;
use kernel_schema::chat_json::State;
use kernel_schema::consts::{Domain, Model};
use kernel_schema::port::{Ctx, Kind, Request};
use llm_client::transport::{Transport, build_http_client};
use support::assert_matches;

/// 内容是 `{"choice":2}` 的可用应答（SSE）。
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
    "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":3,\"completion_tokens\":2,\"total_tokens\":5}}\n\n",
    "data: [DONE]\n\n",
);

/// 内容是被截断的 JSON（根值没闭合、也没有可抢救的完整嵌套值 ⇒ 抢救不出 ⇒ `Failed` 态）。
const SSE_TRUNCATED: &str = concat!(
    "data: {\"choices\":[{\"delta\":{\"content\":\"{\\\"choice\\\":\"}}]}\n\n",
    "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":3,\"completion_tokens\":2,\"total_tokens\":5}}\n\n",
    "data: [DONE]\n\n",
);

/// 内容不是 JSON 对象的应答（schema 要对象 ⇒ 形状不符 ⇒ `Failed` 态）。
const SSE_NOT_OBJECT: &str = concat!(
    "data: {\"choices\":[{\"delta\":{\"content\":\"[1,2]\"}}]}\n\n",
    "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":3,\"completion_tokens\":2,\"total_tokens\":5}}\n\n",
    "data: [DONE]\n\n",
);

/// 一次 SSE 应答。
fn sse(text: &str) -> Response {
    Response::Sse {
        chunks: vec![text.as_bytes().to_vec()],
        gap: Duration::ZERO,
    }
}

/// 一次错误应答（状态码 + 错误体）。
fn error(code: u16) -> Response {
    Response::Status {
        code,
        headers: vec![("content-type".to_string(), "application/json".to_string())],
        body: b"{\"error\":{\"code\":\"boom\"}}".to_vec(),
    }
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
        max_new: 64,
        timeout: Some(Duration::from_secs(10)),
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

/// 把结果体转成 JSON 值（读九字段里的 `attempts` / `notes` / `state`）。
fn receipt_json(reply: &kernel_schema::chat_json::Reply) -> serde_json::Value {
    serde_json::to_value(reply).expect("投影 Reply")
}

/// 失败结果体的说明数组（读九字段里的 `notes`）。
fn notes_of(reply: &kernel_schema::chat_json::Reply) -> Vec<serde_json::Value> {
    receipt_json(reply)
        .get("notes")
        .and_then(serde_json::Value::as_array)
        .cloned()
        .expect("notes 数组")
}

#[tokio::test]
async fn nested_schema_rejects_flat_legend() {
    let mock = Mock::start();
    mock.enqueue(sse("data: {\"choices\":[{\"delta\":{\"content\":\"{\\\"legend\\\":[\\\"A\\\",\\\"name\\\"]}\"}}]}\n\ndata: [DONE]\n\n"));
    let mut req = request();
    req.schema_json = Some(r#"{"type":"object","required":["legend"],"properties":{"legend":{"type":"array","items":{"type":"array","items":{"type":"string"},"minItems":2,"maxItems":2}}}}"#.into());
    let reply = llm_client::jsonsafe::chat_json(&common::transport(&mock), &req, &context(), 0)
        .await
        .expect("soft schema failure");
    assert_matches!(reply.state(), State::Failed);
}

#[tokio::test]
async fn nested_constraints_and_salvage_are_validated() {
    let schema = r#"{"type":"object","properties":{"items":{"type":"array","items":{"type":"object","required":["kind","names"],"additionalProperties":false,"properties":{"kind":{"enum":["ok"]},"names":{"type":"array","minItems":2,"items":{"type":"string"}}}}}}}"#;
    for (content, expected) in [
        (r#"{"items":[{"kind":"ok","names":["a","b"]}]}"#, State::Ok),
        (
            r#"{"items":[{"kind":"bad","names":["a","b"]}]}"#,
            State::Failed,
        ),
        (r#"{"items":[{"kind":"ok","names":["a"]}]}"#, State::Failed),
        (r#"{"items":[{"kind":"ok"}]}"#, State::Failed),
        (
            r#"{"items":[{"kind":"ok","names":["a","b"],"extra":1}]}"#,
            State::Failed,
        ),
        (
            r#"{"items":[{"kind":"ok","names":["a",2]}]}"#,
            State::Failed,
        ),
        (
            r#"{"items":[{"kind":"bad","names":["a","b"]}]} trailing"#,
            State::Failed,
        ),
    ] {
        let mock = Mock::start();
        let event = serde_json::json!({"choices":[{"delta":{"content":content}}]});
        let stream = format!("data: {event}\n\ndata: [DONE]\n\n");
        mock.enqueue(sse(&stream));
        let mut req = request();
        req.schema_json = Some(schema.into());
        let reply = llm_client::jsonsafe::chat_json(&common::transport(&mock), &req, &context(), 0)
            .await
            .expect("response");
        assert_eq!(reply.state(), expected, "{content}");
    }
}

#[tokio::test]
async fn invalid_schema_is_rejected_before_network() {
    let mock = Mock::start();
    let mut req = request();
    req.schema_json = Some(r#"{"type":"not-a-type"}"#.into());
    let error = llm_client::jsonsafe::chat_json(&common::transport(&mock), &req, &context(), 0)
        .await
        .expect_err("invalid schema");
    assert!(error.to_string().contains("invalid JSON schema"));
    assert!(mock.recorded().is_empty());
}

#[tokio::test]
async fn valid_numeric_enum_and_non_object_are_not_misclassified() {
    for (schema, content) in [
        (r#"{"properties":{"x":{"enum":[1]}}}"#, r#"{"x":1}"#),
        (r#"{"required":["x"]}"#, "[1,2]"),
    ] {
        let mock = Mock::start();
        let event = serde_json::json!({"choices":[{"delta":{"content":content}}]});
        mock.enqueue(sse(&format!("data: {event}\n\ndata: [DONE]\n\n")));
        let mut req = request();
        req.schema_json = Some(schema.into());
        let reply = llm_client::jsonsafe::chat_json(&common::transport(&mock), &req, &context(), 0)
            .await
            .expect("valid schema result");
        assert_matches!(reply.state(), State::Ok);
    }
}

#[tokio::test]
async fn schema_references_are_local_only() {
    for (schema, content, succeeds) in [
        (
            r##"{"$defs":{"word":{"type":"string"}},"type":"object","properties":{"x":{"$ref":"#/$defs/word"}}}"##,
            r#"{"x":"ok"}"#,
            true,
        ),
        (r#"{"$ref":"https://example.org/schema.json"}"#, "{}", false),
        (r#"{"$ref":"file:///tmp/schema.json"}"#, "{}", false),
    ] {
        let mock = Mock::start();
        let event = serde_json::json!({"choices":[{"delta":{"content":content}}]});
        mock.enqueue(sse(&format!("data: {event}\n\ndata: [DONE]\n\n")));
        let mut req = request();
        req.schema_json = Some(schema.into());
        let result =
            llm_client::jsonsafe::chat_json(&common::transport(&mock), &req, &context(), 0).await;
        assert_eq!(result.is_ok(), succeeds);
        if !succeeds {
            assert!(mock.recorded().is_empty());
        }
    }
}

#[tokio::test]
async fn root_closed_violation_has_same_classification_after_salvage() {
    for suffix in ["", " trailing"] {
        let mock = Mock::start();
        let event =
            serde_json::json!({"choices":[{"delta":{"content":format!("{{\"x\":2}}{suffix}")}}]});
        mock.enqueue(sse(&format!("data: {event}\n\ndata: [DONE]\n\n")));
        let mut req = request();
        req.schema_json = Some(r#"{"type":"object","properties":{"x":{"enum":[1]}}}"#.into());
        assert!(
            llm_client::jsonsafe::chat_json(&common::transport(&mock), &req, &context(), 0)
                .await
                .is_err()
        );
    }
}

#[tokio::test]
async fn mixed_errors_and_root_reference_preserve_closed_classification() {
    for (schema, loud) in [
        (
            r#"{"type":"object","required":["x"],"additionalProperties":false,"properties":{"x":{"type":"string"}}}"#,
            true,
        ),
        (
            r##"{"$defs":{"root":{"type":"object","required":["x"],"additionalProperties":false,"properties":{"x":{"type":"string"}}}},"$ref":"#/$defs/root"}"##,
            false,
        ),
        (r#"{"allOf":[{"required":["x"]}]}"#, false),
    ] {
        for suffix in ["", " trailing"] {
            let mock = Mock::start();
            let event = serde_json::json!({"choices":[{"delta":{"content":format!("{{\"unexpected\":1}}{suffix}")}}]});
            mock.enqueue(sse(&format!("data: {event}\n\ndata: [DONE]\n\n")));
            let mut req = request();
            req.schema_json = Some(schema.into());
            let result =
                llm_client::jsonsafe::chat_json(&common::transport(&mock), &req, &context(), 0)
                    .await;
            if loud {
                assert!(result.is_err());
            } else {
                assert_matches!(result.expect("soft failure").state(), State::Failed);
            }
        }
    }
}

#[tokio::test]
async fn root_array_items_enum_is_soft_failure() {
    let mock = Mock::start();
    mock.enqueue(sse(
        "data: {\"choices\":[{\"delta\":{\"content\":\"[2]\"}}]}\n\ndata: [DONE]\n\n",
    ));
    let mut req = request();
    req.schema_json = Some(r#"{"type":"array","items":{"enum":[1]}}"#.into());
    let reply = llm_client::jsonsafe::chat_json(&common::transport(&mock), &req, &context(), 0)
        .await
        .expect("soft failure");
    assert_matches!(reply.state(), State::Failed);
}

#[tokio::test]
async fn salvaged_empty_object_has_empty_state() {
    let mock = Mock::start();
    mock.enqueue(sse(
        "data: {\"choices\":[{\"delta\":{\"content\":\"{} trailing\"}}]}\n\ndata: [DONE]\n\n",
    ));
    let reply =
        llm_client::jsonsafe::chat_json(&common::transport(&mock), &request(), &context(), 0)
            .await
            .expect("salvaged empty");
    assert_matches!(reply.state(), State::Empty);
    assert!(reply.salvaged());
}

#[tokio::test]
async fn schema_request_uses_openai_wire_format() {
    let mock = Mock::start();
    mock.enqueue(sse(SSE_OK));
    let transport = common::transport(&mock);
    let _ = llm_client::jsonsafe::chat_json(&transport, &request(), &context(), 0).await;
    let recorded = mock.recorded();
    let body: serde_json::Value = serde_json::from_slice(&recorded[0].body).expect("JSON request");
    assert_eq!(
        body["response_format"],
        serde_json::json!({
            "type": "json_schema", "json_schema": {"name": "response", "schema": {"type": "object"}}
        })
    );
}

#[tokio::test]
async fn structured_sse_error_is_a_schema_failure() {
    let mock = Mock::start();
    mock.enqueue(sse("data: {\"error\":{\"code\":\"structured_output_failed\",\"type\":\"structured_output_failed\",\"message\":\"bad JSON\"}}\n\ndata: [DONE]\n\n"));
    let transport = common::transport(&mock);
    let reply = llm_client::jsonsafe::chat_json(&transport, &request(), &context(), 0)
        .await
        .expect("soft failure");
    assert_matches!(reply.state(), State::Failed);
    assert!(format!("{:?}", notes_of(&reply)).contains("structured_output_failed"));
}

#[tokio::test]
async fn other_sse_error_is_a_hard_failure() {
    let mock = Mock::start();
    mock.enqueue(sse("data: {\"error\":{\"code\":\"engine_not_ready\",\"type\":\"server_error\",\"message\":\"failed\"}}\n\ndata: [DONE]\n\n"));
    let transport = common::transport(&mock);
    let error = llm_client::jsonsafe::chat_json(&transport, &request(), &context(), 0)
        .await
        .expect_err("hard failure");
    assert!(error.to_string().contains("engine_not_ready"));
}

/// 成功路径：`state == State::Ok` 且载荷非空。
#[tokio::test]
async fn success_path_yields_ok_state_with_payload() {
    let mock = Mock::start();
    mock.enqueue(sse(SSE_OK));
    let transport = common::transport(&mock);
    let reply = llm_client::jsonsafe::chat_json(
        &transport,
        &request(),
        &context(),
        llm_client::jsonsafe::DEFAULT_RETRIES,
    )
    .await
    .expect("结构化调用");
    assert_matches!(reply.state(), State::Ok);
    assert!(reply.obj().is_some(), "成功态必须带载荷");
    assert!(!reply.salvaged());
}

#[tokio::test]
async fn recovered_response_remains_available_and_is_marked() {
    let mock = Mock::start();
    mock.enqueue(sse("data: {\"choices\":[{\"delta\":{\"content\":\"{\\\"choice\\\":2} trailing\"}}]}\n\ndata: [DONE]\n\n"));
    let transport = common::transport(&mock);
    let reply = llm_client::jsonsafe::chat_json(&transport, &request(), &context(), 0)
        .await
        .expect("recovered response");
    assert_matches!(reply.state(), State::Ok);
    assert_eq!(reply.obj().map(|obj| obj.get()), Some("{\"choice\":2}"));
    assert!(reply.salvaged());
}

#[tokio::test]
async fn length_finish_reason_is_marked_even_when_json_is_complete() {
    let mock = Mock::start();
    mock.enqueue(sse("data: {\"choices\":[{\"delta\":{\"content\":\"{\\\"choice\\\":2}\"},\"finish_reason\":\"length\"}]}\n\ndata: [DONE]\n\n"));
    let reply =
        llm_client::jsonsafe::chat_json(&common::transport(&mock), &request(), &context(), 0)
            .await
            .expect("response");
    assert!(reply.incomplete());
}

#[tokio::test]
async fn complete_json_with_length_finish_retries_with_larger_budget() {
    let mock = Mock::start();
    mock.enqueue(sse("data: {\"choices\":[{\"delta\":{\"content\":\"{\\\"choice\\\":2}\"},\"finish_reason\":\"length\"}]}\n\ndata: [DONE]\n\n"));
    mock.enqueue(sse(SSE_OK));
    let reply =
        llm_client::jsonsafe::chat_json(&common::transport(&mock), &request(), &context(), 1)
            .await
            .expect("response");
    assert!(!reply.incomplete());
    assert_matches!(reply.state(), State::Ok);
    let recorded = mock.recorded();
    assert_eq!(recorded.len(), 2);
    assert_eq!(max_tokens_of(&recorded[0]), 64);
    assert_eq!(max_tokens_of(&recorded[1]), 128);
}

#[tokio::test]
async fn length_finish_stops_at_retry_budget_and_remains_incomplete() {
    let mock = Mock::start();
    let truncated = "data: {\"choices\":[{\"delta\":{\"content\":\"{\\\"choice\\\":2}\"},\"finish_reason\":\"length\"}]}\n\ndata: [DONE]\n\n";
    for _ in 0..3 {
        mock.enqueue(sse(truncated));
    }
    let reply =
        llm_client::jsonsafe::chat_json(&common::transport(&mock), &request(), &context(), 2)
            .await
            .expect("response");
    assert!(reply.incomplete());
    let recorded = mock.recorded();
    assert_eq!(recorded.len(), 3);
    assert_eq!(
        recorded.iter().map(max_tokens_of).collect::<Vec<_>>(),
        vec![64, 128, 256]
    );
}

#[tokio::test]
async fn decon_length_at_output_ceiling_does_not_expand_or_repeat() {
    let mock = Mock::start();
    mock.enqueue(sse("data: {\"choices\":[{\"delta\":{\"content\":\"{\\\"choice\\\":2}\"},\"finish_reason\":\"length\"}]}\n\ndata: [DONE]\n\n"));
    let mut req = request();
    req.max_new = 8192;
    let reply = llm_client::jsonsafe::chat_json(&common::transport(&mock), &req, &context(), 2)
        .await
        .expect("response");
    assert!(reply.incomplete());
    let recorded = mock.recorded();
    assert_eq!(recorded.len(), 1);
    assert_eq!(max_tokens_of(&recorded[0]), 8192);
}

#[tokio::test]
async fn decon_counts_full_prompt_and_bounds_length_retry() {
    let mock = Mock::start();
    mock.enqueue(Response::json(
        "{\"model\":\"test-model\",\"prompt_tokens\":2000}",
    ));
    mock.enqueue(Response::json(
        "{\"model\":\"test-model\",\"prompt_tokens\":6000}",
    ));
    mock.enqueue(Response::json("{\"model\":\"test-model\",\"tokens\":4}"));
    mock.enqueue(sse("data: {\"choices\":[{\"delta\":{\"content\":\"{\\\"choice\\\":2}\"},\"finish_reason\":\"length\"}]}\n\ndata: [DONE]\n\n"));
    mock.enqueue(sse(SSE_OK));
    let mut req = request();
    req.kind = Model::ConstructionIdentityBatch;
    req.max_new = 8192;
    let mut ctx = context();
    ctx.kind = req.kind;
    let reply = llm_client::jsonsafe::chat_json(&common::transport(&mock), &req, &ctx, 1)
        .await
        .expect("response");
    assert!(!reply.incomplete());
    let recorded = mock.recorded();
    assert_eq!(recorded.len(), 5);
    assert_eq!(max_tokens_of(&recorded[3]), 8192);
    assert_eq!(max_tokens_of(&recorded[4]), 10384);
    let counted: serde_json::Value =
        serde_json::from_slice(&recorded[1].body).expect("count request json");
    assert!(counted.get("response_format").is_some());
}

#[tokio::test]
async fn decon_rejects_over_budget_before_generation() {
    let mock = Mock::start();
    mock.enqueue(Response::json(
        "{\"model\":\"test-model\",\"prompt_tokens\":2000}",
    ));
    mock.enqueue(Response::json(
        "{\"model\":\"test-model\",\"prompt_tokens\":8193}",
    ));
    mock.enqueue(Response::json("{\"model\":\"test-model\",\"tokens\":4}"));
    let mut req = request();
    req.kind = Model::ConstructionIdentityBatch;
    req.max_new = 8192;
    let mut ctx = context();
    ctx.kind = req.kind;
    assert!(
        llm_client::jsonsafe::chat_json(&common::transport(&mock), &req, &ctx, 1)
            .await
            .is_err()
    );
    assert_eq!(mock.recorded().len(), 3);
}

/// 空结果路径：`state == State::Empty`，载荷是 `{}`（与 `None` 不二义）。
#[tokio::test]
async fn empty_payload_yields_empty_state_with_some_payload() {
    let mock = Mock::start();
    mock.enqueue(sse(SSE_EMPTY));
    let transport = common::transport(&mock);
    let reply = llm_client::jsonsafe::chat_json(
        &transport,
        &request(),
        &context(),
        llm_client::jsonsafe::DEFAULT_RETRIES,
    )
    .await
    .expect("空结果调用");
    assert_matches!(reply.state(), State::Empty);
    assert!(
        reply.obj().is_some(),
        "空态的载荷是 `{{}}`（Some），不是 None"
    );
    assert_eq!(reply.obj().map(|obj| obj.get()), Some("{}"));
}

/// 失败路径（解析耗尽）：`state == State::Failed` 且 `notes` 非空。
#[tokio::test]
async fn unparsable_payload_yields_failed_state_with_notes() {
    let mock = Mock::start();
    for _ in 0..3 {
        mock.enqueue(sse(SSE_BROKEN));
    }
    let transport = common::transport(&mock);
    let reply = llm_client::jsonsafe::chat_json(
        &transport,
        &request(),
        &context(),
        llm_client::jsonsafe::DEFAULT_RETRIES,
    )
    .await
    .expect("软失败不是错误面");
    assert_matches!(reply.state(), State::Failed);
    assert!(!notes_of(&reply).is_empty(), "失败态必须带非空说明");
    assert!(
        reply.obj().is_none(),
        "失败态的载荷恒为 None（与空态的 `{{}}` 不二义）"
    );
}

/// 截断且抢救不出 ⇒ `Failed` 态（软失败，不是错误面）。
#[tokio::test]
async fn truncated_payload_that_cannot_be_salvaged_yields_failed_state() {
    let mock = Mock::start();
    for _ in 0..3 {
        mock.enqueue(sse(SSE_TRUNCATED));
    }
    let transport = common::transport(&mock);
    let reply = llm_client::jsonsafe::chat_json(
        &transport,
        &request(),
        &context(),
        llm_client::jsonsafe::DEFAULT_RETRIES,
    )
    .await
    .expect("截断软失败不是错误面");
    assert_matches!(reply.state(), State::Failed);
    assert!(!notes_of(&reply).is_empty(), "失败态必须带非空说明");
}

/// 形状不符（schema 要对象、答复是数组）⇒ `Failed` 态（软失败）。
#[tokio::test]
async fn payload_not_matching_the_schema_shape_yields_failed_state() {
    let mock = Mock::start();
    mock.enqueue(sse(SSE_NOT_OBJECT));
    let transport = common::transport(&mock);
    let reply = llm_client::jsonsafe::chat_json(
        &transport,
        &request(),
        &context(),
        llm_client::jsonsafe::DEFAULT_RETRIES,
    )
    .await
    .expect("形状不符是软失败");
    assert_matches!(reply.state(), State::Failed);
    assert!(!notes_of(&reply).is_empty(), "失败态必须带非空说明");
}

/// 502（服务端的结构化输出复核失败）⇒ `Ok(state == Failed)`，不是 `Err`。
#[tokio::test]
async fn status_502_is_a_soft_failure_not_an_error() {
    let mock = Mock::start();
    mock.enqueue(error(502));
    let transport = common::transport(&mock);
    let reply = llm_client::jsonsafe::chat_json(
        &transport,
        &request(),
        &context(),
        llm_client::jsonsafe::DEFAULT_RETRIES,
    )
    .await
    .expect("502 是软失败");
    assert_matches!(reply.state(), State::Failed);
    assert!(!notes_of(&reply).is_empty(), "失败态必须带非空说明");
}

/// 401 / 404 ⇒ `Err(Loud)`，kind 分别是未授权与未知模型。
#[tokio::test]
async fn status_401_and_404_are_hard_failures() {
    let mock = Mock::start();
    mock.enqueue(error(401));
    let transport = common::transport(&mock);
    let err = llm_client::jsonsafe::chat_json(
        &transport,
        &request(),
        &context(),
        llm_client::jsonsafe::DEFAULT_RETRIES,
    )
    .await
    .expect_err("401 是硬失败");
    assert_eq!(err.kind, Kind::LlmUnauthorized);

    let mock = Mock::start();
    mock.enqueue(error(404));
    let transport = common::transport(&mock);
    let err = llm_client::jsonsafe::chat_json(
        &transport,
        &request(),
        &context(),
        llm_client::jsonsafe::DEFAULT_RETRIES,
    )
    .await
    .expect_err("404 是硬失败");
    assert_eq!(err.kind, Kind::LlmUnknownModel);
}

/// 400 / 409 / 503 ⇒ `Err(Loud)`（非 2xx 的兜底面）。
#[tokio::test]
async fn other_non_2xx_statuses_are_hard_failures() {
    for status in [400u16, 409, 503] {
        let mock = Mock::start();
        mock.enqueue(error(status));
        let transport = common::transport(&mock);
        let err = llm_client::jsonsafe::chat_json(
            &transport,
            &request(),
            &context(),
            llm_client::jsonsafe::DEFAULT_RETRIES,
        )
        .await
        .expect_err("非 2xx 是硬失败");
        assert_eq!(err.kind, Kind::JsonCallError, "状态码 {status}");
    }
}

/// 连接被拒 ⇒ `Err(Loud)`（传输面失败）。
#[tokio::test]
async fn connection_refused_is_a_hard_failure() {
    // 先占一个端口再放掉 ⇒ 该端口无人监听 ⇒ 连接被拒。
    let listener = TcpListener::bind("127.0.0.1:0").expect("绑定回环端口");
    let port = listener.local_addr().expect("读本地地址").port();
    drop(listener);
    let transport = transport_for(port);
    let err = llm_client::jsonsafe::chat_json(
        &transport,
        &request(),
        &context(),
        llm_client::jsonsafe::DEFAULT_RETRIES,
    )
    .await
    .expect_err("连接被拒是硬失败");
    assert!(!err.note.is_empty(), "硬失败必须带诊断说明");
}

/// 网络面失败（服务端立刻断链）⇒ `Err(Loud)`。
#[tokio::test]
async fn broken_connection_is_a_hard_failure() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("绑定回环端口");
    let port = listener.local_addr().expect("读本地地址").port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { continue };
            // 立刻断链：不给任何应答字节。
            drop(stream);
        }
    });
    let transport = transport_for(port);
    let err = llm_client::jsonsafe::chat_json(
        &transport,
        &request(),
        &context(),
        llm_client::jsonsafe::DEFAULT_RETRIES,
    )
    .await
    .expect_err("断链是硬失败");
    assert!(!err.note.is_empty(), "硬失败必须带诊断说明");
}

/// 排队期超时 ⇒ `Err(Loud)`（kind 是 `LlmTimeout`）。
#[tokio::test]
async fn queue_timeout_is_a_hard_failure() {
    // 只 accept 不回包：首字迟迟不来 ⇒ 请求侧预算到期。
    let listener = TcpListener::bind("127.0.0.1:0").expect("绑定回环端口");
    let port = listener.local_addr().expect("读本地地址").port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { continue };
            std::thread::sleep(Duration::from_secs(2));
            drop(stream);
        }
    });
    let transport = transport_for(port);
    let mut req = request();
    req.timeout = Some(Duration::from_millis(200));
    let err = llm_client::jsonsafe::chat_json(
        &transport,
        &req,
        &context(),
        llm_client::jsonsafe::DEFAULT_RETRIES,
    )
    .await
    .expect_err("排队超时是硬失败");
    assert_eq!(err.kind, Kind::LlmTimeout);
}

/// 三次尝试：尝试次数递增（`0..=retries` ⇒ 缺省重试 2 次 ⇒ 三次尝试）。
#[tokio::test]
async fn attempts_increase_across_the_retry_budget() {
    let mock = Mock::start();
    for _ in 0..3 {
        mock.enqueue(sse(SSE_BROKEN));
    }
    let transport = common::transport(&mock);
    let reply = llm_client::jsonsafe::chat_json(
        &transport,
        &request(),
        &context(),
        llm_client::jsonsafe::DEFAULT_RETRIES,
    )
    .await
    .expect("软失败不是错误面");
    assert_matches!(reply.state(), State::Failed);
    let attempts = receipt_json(&reply)
        .get("attempts")
        .and_then(serde_json::Value::as_u64)
        .expect("attempts");
    assert_eq!(attempts, 3, "缺省重试 2 次 ⇒ 三次尝试");
}

/// 撞帽（`incomplete_generation`）⇒ `max_new` 翻倍再试（翻倍落在请求体构造上）。
#[tokio::test]
async fn incomplete_generation_doubles_max_new_on_the_next_request() {
    // 产出 token 数达到 `max_new` ⇒ 判为撞帽 ⇒ 下一发的 `max_tokens` 翻倍。
    let capped = concat!(
        "data: {\"choices\":[{\"delta\":{\"content\":\"not-json\"}}]}\n\n",
        "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":3,\"completion_tokens\":64,\"total_tokens\":67}}\n\n",
        "data: [DONE]\n\n",
    );
    let mock = Mock::start();
    for _ in 0..3 {
        mock.enqueue(sse(capped));
    }
    let transport = common::transport(&mock);
    let reply = llm_client::jsonsafe::chat_json(
        &transport,
        &request(),
        &context(),
        llm_client::jsonsafe::DEFAULT_RETRIES,
    )
    .await
    .expect("软失败不是错误面");
    assert_matches!(reply.state(), State::Failed);

    let recorded = mock.recorded();
    assert!(recorded.len() >= 2, "至少发了两次");
    let first = recorded.first().expect("第一发");
    let second = recorded.get(1).expect("第二发");
    assert_eq!(
        max_tokens_of(first),
        64,
        "第一发的 max_tokens 等于请求的 max_new"
    );
    assert_eq!(max_tokens_of(second), 128, "撞帽后第二发的 max_tokens 翻倍");
}

/// 构造 `failed(vec![], ..)` ⇒ `Err(Error::FailedWithoutNotes)`（L1 的唯一失败构造器口径）。
#[test]
fn failed_with_empty_notes_is_rejected() {
    let err = kernel_schema::chat_json::Reply::failed(
        Vec::new(),
        "",
        kernel_schema::chat_json::Usage::default(),
        0,
        0,
    )
    .expect_err("空 notes 必须被拒");
    assert_matches!(err, Rejection::FailedWithoutNotes);
}

/// `state` 的落盘字面量是 `ok` / `empty` / `failed`（`snake_case`，§3.2.1）。
#[tokio::test]
async fn state_wire_literals_are_snake_case() {
    let mock = Mock::start();
    mock.enqueue(sse(SSE_OK));
    let transport = common::transport(&mock);
    let reply = llm_client::jsonsafe::chat_json(
        &transport,
        &request(),
        &context(),
        llm_client::jsonsafe::DEFAULT_RETRIES,
    )
    .await
    .expect("结构化调用");
    assert_eq!(
        receipt_json(&reply).get("state"),
        Some(&serde_json::json!("ok"))
    );

    let mock = Mock::start();
    mock.enqueue(sse(SSE_EMPTY));
    let transport = common::transport(&mock);
    let reply = llm_client::jsonsafe::chat_json(
        &transport,
        &request(),
        &context(),
        llm_client::jsonsafe::DEFAULT_RETRIES,
    )
    .await
    .expect("空结果调用");
    assert_eq!(
        receipt_json(&reply).get("state"),
        Some(&serde_json::json!("empty"))
    );

    let mock = Mock::start();
    for _ in 0..3 {
        mock.enqueue(sse(SSE_BROKEN));
    }
    let transport = common::transport(&mock);
    let reply = llm_client::jsonsafe::chat_json(
        &transport,
        &request(),
        &context(),
        llm_client::jsonsafe::DEFAULT_RETRIES,
    )
    .await
    .expect("软失败不是错误面");
    assert_eq!(
        receipt_json(&reply).get("state"),
        Some(&serde_json::json!("failed"))
    );
}

/// 指向给定端口的传输对象（白名单列环回 ⇒ 环回放行，§6.8）。
///
/// 配置面复用 `tests/common` 的 `config`（`Config` 六字段全私有 ⇒ 只能经 `Deserialize`
/// 构造；不在本文件复制第二份字段面）。
fn transport_for(port: u16) -> Transport {
    let cfg = common::config(port);
    let client = build_http_client(&cfg).expect("建 HTTP 客户端");
    Transport::new(&client, cfg).expect("装配传输对象")
}

/// 从 mock 记录的请求体里读出 `max_tokens`；读不出 ⇒ `0`（与期望值不等即失败）。
fn max_tokens_of(recorded: &common::Recorded) -> u64 {
    serde_json::from_slice::<serde_json::Value>(&recorded.body)
        .ok()
        .and_then(|value| value.get("max_tokens").and_then(serde_json::Value::as_u64))
        .unwrap_or(0)
}
