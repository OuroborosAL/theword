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
//! `llm::client::Config` 的 `api_key_env` 在构造期读一次（本文件不写任何凭据
//! 字面量）。

#![expect(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "测试夹具与断言"
)]

use kernel::schema::consts::{Domain, Model};
use kernel::schema::port::{Ctx, Request};
use llm::client::{Client, Config};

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

fn request(model: &str) -> Request {
    Request {
        model: model.to_owned(),
        kind: Model::JudgeClassify,
        system: "用一句话回答。".to_owned(),
        user: "1+1 等于几？".to_owned(),
        schema_json: None,
        temperature: 0.0,
        timeout: None,
    }
}

fn context() -> Ctx<'static> {
    Ctx {
        kind: Model::JudgeClassify,
        domain: Domain::Decon,
        run_dir: None,
    }
}

/// 端到端：`/health` 观测 → 生成 → 控制面三端点各一发。
#[tokio::test]
#[ignore = "需真实推理服务：FLINT_HOST / FLINT_PORT / FLINT_MODEL 指向已驻留模型的服务"]
async fn real_service_round_trip() {
    let model = env(MODEL_ENV).expect("必须给出 FLINT_MODEL（已驻留的模型名）");
    let client = Client::new(config()).expect("构造客户端");
    let observed = client.transport().health().await.expect("探 /health");
    assert!(observed.loaded, "传输面读到的 loaded 必须为 true");
    assert!(
        observed
            .model
            .as_deref()
            .is_some_and(|name| !name.is_empty()),
        " /health 必须带 model"
    );
    assert!(
        observed.max_context.unwrap_or(0) > 0,
        "/health 必须带 max_context"
    );

    let text = client
        .chat_text_audit(&request(&model), &context())
        .await
        .expect("生成")
        .0;
    assert!(!text.is_empty(), "生成正文不能为空");

    client
        .transport()
        .model_load(&model, None)
        .await
        .expect("load");
    client
        .transport()
        .model_unload(&model)
        .await
        .expect("unload");
    client.transport().vram_reserve(None).await.expect("vram");
}
