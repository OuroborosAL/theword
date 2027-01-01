//! 端点白名单：兼容面 3 + 控制面 3（§6.4 / §11.7.3 / §11.7.7 / M8.3.1）。
//!
//! 断言面：`Route::ALL.len() == 4`、四条 `path()` 各自的字面（**定义点唯一**在
//! `kernel::schema::tuning`，本 crate 只 `use`）、**兼容面两条路径（`/v1/models` 与
//! `/v1/chat/completions`）不在 `Route` 里**、**控制面三条路径都不以 `/v1/` 开头**、
//! 两条兼容面路径常量在源码里各恰出现一次、**旧端点不得回到源码里**（`/v1/load` /
//! `/v1/unload` / `/v1/vram` 与 Anthropic / Responses 兼容面一个都不许出现）。

#![expect(clippy::unwrap_used, reason = "测试")]

mod common;

use common::{Mock, Response};
use llm::transport::Route;
use support::assert_matches;

/// 端点闭集：四条（一条兼容面观测 + 三条控制面）。
#[test]
fn route_all_has_four_endpoints() {
    assert_eq!(Route::ALL.len(), 4);
}

/// 唯一一条 `path()` 字面（§11.7.3：端点路径的编译期单源）。
#[test]
fn route_path_is_health() {
    assert_eq!(Route::Health.path(), "/health");
}

/// 端点白名单：兼容面 3 + 控制面 3：源码里的端点字面集合不多不少。
///
/// 生成面不在 `Route` 里（它是独立方法），故本判据分两段：`Route` 给四条路径（一条观测 +
/// 三条控制面）；生成路径 `/v1/chat/completions` 与模型列表路径 `/v1/models` 各自由
/// **独立路径常量**承载；两端不得交叉（`/v1/messages` 与 `/v1/responses` 一个位点都不走，
/// §6.4）。
///
/// 扫描面**剔除注释行**：文档注释里解释「为什么没有某些端点」时会提到那些路径名，
/// 那是叙述、不是暴露；判据盯的是**代码行**里的端点字面。
#[test]
fn endpoint_whitelist_is_one_generation_plus_one_observation_plus_three_control() {
    let source = [
        include_str!("../src/transport/mod.rs"),
        include_str!("../src/transport/throttle.rs"),
        include_str!("../src/transport/circuit.rs"),
        include_str!("../src/transport/sse.rs"),
    ]
    .join("\n");
    let code: String = source
        .lines()
        .filter(|line| {
            let head = line.trim_start();
            !head.starts_with("//")
        })
        .collect::<Vec<_>>()
        .join("\n");

    let mut observed: Vec<&str> = Route::ALL.iter().map(|route| route.path()).collect();
    observed.sort_unstable();
    assert_eq!(
        observed,
        [
            "/control/models/load",
            "/control/models/unload",
            "/control/vram",
            "/health",
        ]
        .as_slice()
    );

    // 兼容面两条：各自是独立路径常量（`CHAT_PATH` / `MODELS_PATH`），字面各恰出现一次。
    assert_eq!(
        code.matches("\"/v1/chat/completions\"").count(),
        1,
        "生成端点的路径字面必须恰出现一次（编译期单源）"
    );
    assert_eq!(
        code.matches("\"/v1/models\"").count(),
        1,
        "模型列表端点的路径字面必须恰出现一次（编译期单源）"
    );
    // 四条路径的字面各出现一次，且**恰在一处**：兼容面观测路径在本 crate，控制面三条在
    // `kernel::schema::tuning`（前缀字面的定义点唯一，`03:109`）。
    let tuning = include_str!("../../kernel/src/schema/tuning.rs");
    for path in Route::ALL {
        let literal = format!("\"{}\"", path.path());
        let here = code.matches(&literal).count();
        let there = tuning.matches(&literal).count();
        assert_eq!(
            here + there,
            1,
            "端点路径 {} 的字面必须恰出现一次（本 crate 或 kernel::schema::tuning 二者之一）",
            path.path()
        );
    }
    for gone in [
        "/v1/load",
        "/v1/unload",
        "/v1/vram",
        "/v1/messages",
        "/v1/responses",
        "/v1/embeddings",
        "/v1/completions",
    ] {
        assert!(
            !code.contains(gone),
            "端点白名单不得含 {gone}（§6.4：生成面闭集是一个端点；加载 / 卸载 / 显存面走控制面前缀）"
        );
    }
}

/// 兼容面两条**不入** `Route`：它们各由独立路径常量 + 独立方法承载
/// （`03-推理后端与客户端.md:367` 的断言：`Route::ALL` 不含 `/v1/models` 与
/// `/v1/chat/completions` 两条路径）。
#[test]
fn compat_paths_are_not_in_route() {
    for path in Route::ALL {
        assert!(
            path.path() != "/v1/models" && path.path() != "/v1/chat/completions",
            "兼容面路径不得进 Route 闭集（03:367）"
        );
    }
}

/// 控制面三条路径带**统一前缀常量**且与兼容面**不交**：任一路径都不以 `/v1/` 开头
/// （`03-推理后端与客户端.md:367` 的断言）。
#[test]
fn control_paths_do_not_start_with_v1() {
    for route in [Route::ModelLoad, Route::ModelUnload, Route::Vram] {
        assert!(
            !route.path().starts_with("/v1/"),
            "控制面路径不得以 /v1/ 开头：{}",
            route.path()
        );
    }
}

/// `GET /health` 一条 mock 用例：客户端取三个字段，其余字段忽略。
#[tokio::test]
async fn health_reads_loaded_flag() {
    let mock = Mock::start();
    mock.enqueue(Response::json(
        r#"{"status":"ok","loaded":true,"model":"flint","max_context":4096}"#,
    ));
    let transport = common::transport(&mock);

    let reply = transport.health().await.unwrap();
    assert!(reply.loaded);
    assert_eq!(reply.model.as_deref(), Some("flint"));
    assert_eq!(reply.max_context, Some(4096));
    let recorded = mock.recorded();
    assert_eq!(recorded[0].method, "GET");
    assert_eq!(recorded[0].path, "/health");
}

/// `GET /v1/models` 一条 mock 用例：兼容面模型列表走独立路径常量，**不进 `Route`**。
#[tokio::test]
async fn models_reads_model_entries() {
    let mock = Mock::start();
    mock.enqueue(Response::json(
        r#"{"object":"list","data":[{"id":"flint","object":"model","status":{"value":"loaded"},"meta":{"n_ctx":4096}}]}"#,
    ));
    let transport = common::transport(&mock);

    let reply = transport.models().await.unwrap();
    assert_eq!(reply.data.len(), 1);
    assert_eq!(reply.data[0].id, "flint");
    assert_eq!(reply.data[0].status.value, "loaded");
    assert_eq!(reply.data[0].meta.n_ctx, 4096);
    let recorded = mock.recorded();
    assert_eq!(recorded[0].method, "GET");
    assert_eq!(recorded[0].path, "/v1/models");
}

/// `POST <control>/models/load` 一条 mock 用例：控制面写端点的路径来自
/// `kernel::schema::tuning`，应答口径与 `transport::Health` 一致（`loaded` + `model`）。
#[tokio::test]
async fn model_load_posts_to_control_path() {
    let mock = Mock::start();
    mock.enqueue(Response::json(
        r#"{"status":"loaded","model":"flint","loaded":true,"max_context":4096}"#,
    ));
    let transport = common::transport(&mock);

    let reply = transport.model_load("flint", Some(4096)).await.unwrap();
    assert!(reply.loaded);
    assert_eq!(reply.model.as_deref(), Some("flint"));
    let recorded = mock.recorded();
    assert_eq!(recorded[0].method, "POST");
    assert_eq!(recorded[0].path, "/control/models/load");
}

/// `POST <control>/models/unload` 一条 mock 用例：按**实例 id** 卸。
#[tokio::test]
async fn model_unload_posts_instance_id() {
    let mock = Mock::start();
    mock.enqueue(Response::json(
        r#"{"status":"unloaded","model":"flint","loaded":false}"#,
    ));
    let transport = common::transport(&mock);

    let reply = transport.model_unload("flint").await.unwrap();
    assert!(!reply.loaded);
    let recorded = mock.recorded();
    assert_eq!(recorded[0].method, "POST");
    assert_eq!(recorded[0].path, "/control/models/unload");
}

/// 503 + `Retry-After`：落 `BadStatusRetry` 并**携带**秒数（机器可读等待信号不丢）。
#[tokio::test]
async fn busy_status_carries_retry_after() {
    let mock = Mock::start();
    mock.enqueue(Response::Status {
        code: 503,
        headers: vec![("retry-after".to_string(), "7".to_string())],
        body: b"busy".to_vec(),
    });
    let transport = common::transport(&mock);

    assert_matches!(
        transport.health().await,
        Err(llm::Error::BadStatusRetry {
            status: 503,
            retry_after_s: Some(7),
            ..
        })
    );
}

/// 503 无 `Retry-After` 头 ⇒ 变体仍在，`retry_after_s` 为 `None`。
#[tokio::test]
async fn busy_status_without_header_has_no_retry_after() {
    let mock = Mock::start();
    mock.enqueue(Response::Status {
        code: 503,
        headers: Vec::new(),
        body: b"busy".to_vec(),
    });
    let transport = common::transport(&mock);

    assert_matches!(
        transport.health().await,
        Err(llm::Error::BadStatusRetry {
            status: 503,
            retry_after_s: None,
            ..
        })
    );
}

/// 409 + `Retry-After`：控制面 `model_busy` 的等待信号**不丢**（落 `BadStatusRetry`）。
#[tokio::test]
async fn model_busy_status_carries_retry_after() {
    let mock = Mock::start();
    mock.enqueue(Response::Status {
        code: 409,
        headers: vec![("retry-after".to_string(), "3".to_string())],
        body: b"model_busy".to_vec(),
    });
    let transport = common::transport(&mock);

    assert_matches!(
        transport.health().await,
        Err(llm::Error::BadStatusRetry {
            status: 409,
            retry_after_s: Some(3),
            ..
        })
    );
}

/// 401 ⇒ `Unauthorized`（防御面：服务端将来若开鉴权即用得上）。
#[tokio::test]
async fn unauthorized_status_maps_to_unauthorized() {
    let mock = Mock::start();
    mock.enqueue(Response::Status {
        code: 401,
        headers: Vec::new(),
        body: b"no key".to_vec(),
    });
    let transport = common::transport(&mock);

    assert_matches!(transport.health().await, Err(llm::Error::Unauthorized(_)));
}
