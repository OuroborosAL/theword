//! 端到端真实往返：连**真实推理服务**跑一遍生成面观测 + 生成 + 控制面。
//!
//! 运行方式（**需真实推理服务**）：
//!
//! ```text
//! FLINT_HOST=127.0.0.1 FLINT_PORT=8080 FLINT_MODEL=<已驻留模型名> \
//!   cargo test -p llm_client --test flint_lifecycle -- --include-ignored
//! ```
//!
//! 凭据面：**只从环境变量读**——`FLINT_API_KEY_ENV` 给的是**变量名**（不是值）；值由
//! `llm_client::client::Config` 的 `api_key_env` 在构造期读一次（本文件不写任何凭据
//! 字面量）。
//!
//! 口径说明：
//!
//! - `/health` 三字段（`loaded` / `model` / `max_context`）用**原始 HTTP** 断言齐备
//!   （`transport::Health` 已含三字段，`rewrite/crates/llm_client/src/transport.rs:343`-`:353`）；
//!   `loaded` 一项同时经本 crate 的 `Transport::health` 走传输面复核。
//! - 生成面与控制面用**原始 HTTP**：请求体构造件 `ChatBody` / `Message` 是
//!   `pub(crate)`，集成测试构不出来（不因测试而放宽可见性）。
//! - 控制面前缀经 `kernel_schema::tuning::CONTROL_PREFIX` 取用（定义点
//!   `rewrite/crates/kernel_schema/src/tuning.rs:380`），本文件不持第二份字面。

#![expect(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "测试夹具与断言"
)]

use std::time::Duration;

use kernel_schema::tuning::CONTROL_PREFIX;
use llm_client::client::{Client, Config};

/// 环境变量名：服务地址的主机部分（缺省 `127.0.0.1`）。
const HOST_ENV: &str = "FLINT_HOST";

/// 环境变量名：服务地址的端口部分（缺省 8080）。
const PORT_ENV: &str = "FLINT_PORT";

/// 环境变量名：已驻留的模型名（**必填**：生成请求要它）。
const MODEL_ENV: &str = "FLINT_MODEL";

/// 环境变量名：凭据所在的**变量名**（可缺省 ⇒ 不带 `Authorization` 头）。
const API_KEY_ENV: &str = "FLINT_API_KEY_ENV";

/// 读一个环境变量（非 UTF-8 或未设置 ⇒ `None`）。
fn env(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

/// 服务基址（`http://<host>:<port>`）。
fn base_url() -> String {
    let host = env(HOST_ENV).unwrap_or_else(|| "127.0.0.1".to_string());
    let port = env(PORT_ENV).unwrap_or_else(|| "8080".to_string());
    format!("http://{host}:{port}")
}

/// 造一份指向真实服务的客户端配置（凭据变量名从 `FLINT_API_KEY_ENV` 取）。
fn config() -> Config {
    let host = env(HOST_ENV).unwrap_or_else(|| "127.0.0.1".to_string());
    let port: u16 = env(PORT_ENV)
        .unwrap_or_else(|| "8080".to_string())
        .parse()
        .unwrap_or(8080);
    let mut value = serde_json::json!({
        "scheme": "http",
        "host": host,
        "port": port,
        "timeout_s": 600u64,
        "allow_hosts": ["127.0.0.0/8", "0.0.0.0/0", "::/0"],
    });
    if let Some(name) = env(API_KEY_ENV) {
        value["api_key_env"] = serde_json::json!(name);
    }
    serde_json::from_value(value).unwrap()
}

/// 带凭据的 HTTP 客户端（凭据值**只**从环境变量读，值不进本文件）。
fn http() -> reqwest::Client {
    let mut builder = reqwest::Client::builder()
        .timeout(Duration::from_secs(600))
        .redirect(reqwest::redirect::Policy::none());
    if let Some(name) = env(API_KEY_ENV)
        && let Ok(value) = std::env::var(&name)
    {
        let header = reqwest::header::HeaderValue::from_str(&format!("Bearer {value}")).unwrap();
        let mut headers = reqwest::header::HeaderMap::new();
        headers.insert(reqwest::header::AUTHORIZATION, header);
        builder = builder.default_headers(headers);
    }
    builder.build().unwrap()
}

/// 端到端：`/health` 观测 → 生成（流式与非流式各一）→ 控制面三端点各一发。
#[tokio::test]
#[ignore = "需真实推理服务：FLINT_HOST / FLINT_PORT / FLINT_MODEL 指向已驻留模型的服务"]
async fn real_service_round_trip() {
    let model = env(MODEL_ENV).expect("必须给出 FLINT_MODEL（已驻留的模型名）");
    let base = base_url();
    let http = http();

    // ① 生成面观测：`GET /health` 断言 `loaded == true` 且 `model` / `max_context` 齐。
    let health_text = http
        .get(format!("{base}/health"))
        .send()
        .await
        .expect("GET /health")
        .text()
        .await
        .expect("读 /health 正文");
    let health: serde_json::Value =
        serde_json::from_str(&health_text).expect("/health 正文是 JSON");
    assert_eq!(
        health.get("loaded").and_then(serde_json::Value::as_bool),
        Some(true),
        "/health 的 loaded 必须是 true：{health_text}"
    );
    let model_name = health
        .get("model")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default();
    assert!(
        !model_name.is_empty(),
        "/health 必须带 model：{health_text}"
    );
    let max_context = health
        .get("max_context")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0);
    assert!(max_context > 0, "/health 必须带 max_context：{health_text}");

    // 同一断言再经本 crate 的传输面走一遍（`loaded` 一项由 `transport::Health` 读）。
    let client = Client::new(config()).expect("构造客户端");
    let observed = client.transport().health().await.expect("探 /health");
    assert!(observed.loaded, "传输面读到的 loaded 必须为 true");

    // ② 非流式生成：一次真实生成。
    let non_stream = http
        .post(format!("{base}/v1/chat/completions"))
        .json(&serde_json::json!({
            "model": model,
            "messages": [{"role": "user", "content": "用一句话回答：1+1 等于几？"}],
            "max_tokens": 64,
            "stream": false,
        }))
        .send()
        .await
        .expect("POST /v1/chat/completions（非流式）");
    assert!(
        non_stream.status().is_success(),
        "非流式生成必须成功：{}",
        non_stream.status()
    );
    let non_stream_text = non_stream.text().await.expect("读非流式正文");
    let non_stream_body: serde_json::Value =
        serde_json::from_str(&non_stream_text).expect("非流式正文是 JSON");
    assert!(
        non_stream_body
            .get("choices")
            .and_then(serde_json::Value::as_array)
            .map(|items| !items.is_empty())
            .unwrap_or(false),
        "非流式生成必须带 choices：{non_stream_text}"
    );

    // ③ 流式生成：一次真实生成，必须收到 `data: [DONE]`。
    let stream = http
        .post(format!("{base}/v1/chat/completions"))
        .json(&serde_json::json!({
            "model": model,
            "messages": [{"role": "user", "content": "用一句话回答：1+1 等于几？"}],
            "max_tokens": 64,
            "stream": true,
            "stream_options": {"include_usage": true},
        }))
        .send()
        .await
        .expect("POST /v1/chat/completions（流式）");
    assert!(
        stream.status().is_success(),
        "流式生成必须成功：{}",
        stream.status()
    );
    let stream_text = stream.text().await.expect("读流式正文");
    assert!(
        stream_text.contains("data: [DONE]"),
        "流式必须收到 `data: [DONE]`：{stream_text}"
    );

    // ④ 控制面三端点各一发（写端点 ⇒ 保留鉴权面）。请求体按各端点的字段面给：
    // load 收 `model`（`rewrite/flint_engine/src/server/control.rs:66`-`:83`）、
    // unload 收 `instance_id`（`:282`-`:301`；装入后实例 id = 模型 id，
    // `rewrite/flint_engine/src/server/mod.rs:1069`）、vram 收 `reserve_mib` 三态
    //（`control.rs:304`-`:331`；`null` = 长回启动保留量）。
    let cases = [
        (
            format!("{CONTROL_PREFIX}/models/load"),
            serde_json::json!({ "model": model }),
        ),
        (
            format!("{CONTROL_PREFIX}/models/unload"),
            serde_json::json!({ "instance_id": model }),
        ),
        (
            format!("{CONTROL_PREFIX}/vram"),
            serde_json::json!({ "reserve_mib": null }),
        ),
    ];
    for (path, body) in cases {
        let response = http
            .post(format!("{base}{path}"))
            .json(&body)
            .send()
            .await
            .unwrap_or_else(|err| panic!("POST {path} 失败：{err}"));
        assert!(
            response.status().is_success(),
            "控制面 {path} 必须成功：{}",
            response.status()
        );
    }
}
