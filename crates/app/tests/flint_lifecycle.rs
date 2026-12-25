//! 推理服务（flint）生命周期的接线验收（`cargo test -p app --test flint_lifecycle`）。
//!
//! 零公网：本地 mock 是 `std::net::TcpListener`（只绑 `127.0.0.1:0`）+ `std::thread`
//! 手写的 HTTP/1.1 应答，逐条脚本化（口径同 `llm_client/tests/common/mod.rs` 的同一做法；
//! 本工作区不引第三方 mock crate）。探针两条用真 interval 等一轮，故标注为慢用例；
//! 需要真实推理服务的样例一律 `#[ignore]`。

#![expect(clippy::unwrap_used, reason = "测试")]
#![expect(clippy::expect_used, reason = "测试")]
#![expect(clippy::panic, reason = "测试断言的失败路径")]

use std::collections::VecDeque;
use std::fmt::Write as _;
use std::io::{BufRead, BufReader, Read, Write as _};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use app::config::{Inference, inference};
use app::wiring::{
    HEALTH_FAIL_STREAK, HEALTH_PROBE_INTERVAL_S, LLM_CLIENT_PROBE_BUDGET_S,
    LLM_CLIENT_READY_BUDGET_S, VRAM_PROBE_INTERVAL_S, await_ready, spawn_health_probe,
    spawn_inference, spawn_vram_probe, stop_inference,
};
use llm_client::client::Health;
use llm_client::transport::{Route, Transport};
use support::assert_matches;
use tokio::sync::watch;

/// mock 收到的一次请求。
#[derive(Clone, Debug)]
struct Recorded {
    /// 方法。
    method: String,
    /// 路径（不含查询串）。
    path: String,
}

/// mock 的一条应答脚本。
#[derive(Clone, Debug)]
struct Script {
    /// 状态码。
    code: u16,
    /// 应答体。
    body: String,
}

/// 本地回环 mock：`127.0.0.1:0`，应答按脚本队列弹出；队列空时回 404。
struct Mock {
    /// 监听地址。
    addr: SocketAddr,
    /// 应答脚本。
    scripts: Arc<Mutex<VecDeque<Script>>>,
    /// 已收到的请求。
    recorded: Arc<Mutex<Vec<Recorded>>>,
}

impl Mock {
    /// 起一张 mock（后台线程逐请求应答，读到 EOF 即止）。
    fn start() -> Mock {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        let scripts: Arc<Mutex<VecDeque<Script>>> = Arc::new(Mutex::new(VecDeque::new()));
        let recorded: Arc<Mutex<Vec<Recorded>>> = Arc::new(Mutex::new(Vec::new()));
        let scripts_for_worker = Arc::clone(&scripts);
        let recorded_for_worker = Arc::clone(&recorded);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { return };
                serve(stream, &scripts_for_worker, &recorded_for_worker);
            }
        });
        Mock {
            addr,
            scripts,
            recorded,
        }
    }

    /// 压入一条应答。
    fn push(&self, code: u16, body: &str) {
        self.scripts.lock().unwrap().push_back(Script {
            code,
            body: body.to_string(),
        });
    }

    /// 压入一条 JSON 应答。
    fn push_json(&self, body: &str) {
        self.push(200, body);
    }

    /// 已收到的请求快照。
    fn recorded(&self) -> Vec<Recorded> {
        self.recorded.lock().unwrap().clone()
    }

    /// 六字段配置（`llm_client::client::Config` 只经反序列化构造）。
    ///
    /// `api_key_env` 取 `null` ⇒ 客户端不带 `Authorization` 头，本用例因此**不读 env**
    /// （也免去测试进程的全局 env 副作用）。
    fn config(&self) -> llm_client::client::Config {
        let text = format!(
            "{{\"scheme\":\"http\",\"host\":\"127.0.0.1\",\"port\":{},\
              \"api_key_env\":null,\"timeout_s\":5,\
              \"allow_hosts\":[\"127.0.0.0/8\"]}}",
            self.addr.port()
        );
        serde_json::from_str(&text).expect("六字段配置夹具可反序列化")
    }

    /// 一个指向本 mock 的传输对象（`Transport::new` 需要调用方给出 HTTP 客户端，
    /// 故 app 侧走 `Client::new` 再取 `transport()`——见 `_plan/app-plan.json` notes 第 5 条）。
    fn transport(&self) -> Transport {
        let client = llm_client::Client::new(self.config()).expect("客户端可构造");
        client.transport().clone()
    }
}

/// 处理一条连接：读请求行与头，弹一条脚本应答。
fn serve(
    mut stream: TcpStream,
    scripts: &Arc<Mutex<VecDeque<Script>>>,
    recorded: &Arc<Mutex<Vec<Recorded>>>,
) {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut line = String::new();
    if reader.read_line(&mut line).unwrap_or(0) == 0 {
        return;
    }
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let target = parts.next().unwrap_or("").to_string();
    // 端点一律不带查询串（`specs/llm_client.md` 的端点路径条）⇒ 只取路径，查询串丢弃。
    let path = match target.split_once('?') {
        Some((path, _)) => path.to_string(),
        None => target,
    };
    // 读完头（`Content-Length` 的体也读掉，保证连接可继续用）。
    let mut length = 0usize;
    loop {
        line.clear();
        if reader.read_line(&mut line).unwrap_or(0) == 0 {
            break;
        }
        let trimmed = line.trim_end();
        if trimmed.is_empty() {
            break;
        }
        if let Some((key, value)) = trimmed.split_once(':')
            && key.eq_ignore_ascii_case("content-length")
        {
            length = value.trim().parse().unwrap_or(0);
        }
    }
    if length > 0 {
        let mut body = vec![0u8; length];
        let _ = reader.read_exact(&mut body);
    }
    recorded.lock().unwrap().push(Recorded { method, path });

    let script = scripts.lock().unwrap().pop_front().unwrap_or(Script {
        code: 404,
        body: "{}".to_string(),
    });
    let mut response = String::with_capacity(script.body.len() + 160);
    // `connection: close`：一条连接只答一条请求（本 mock 不实现 keep-alive 复用）。
    let _ = write!(
        response,
        "HTTP/1.1 {} X\r\ncontent-type: application/json\r\nconnection: close\r\n\
         content-length: {}\r\n\r\n{}",
        script.code,
        script.body.len(),
        script.body
    );
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.flush();
}

/// 判据 ① 的第一段：拉起进程。子进程存在（进程号非零）。
#[test]
fn spawn_inference_starts_a_child_process() {
    // 拉起的是**当前测试可执行文件**（跨平台的「一定存在且可执行」的程序），参数让它
    // 跑零个用例即退出；本用例只断言「子进程被创建出来」，不依赖它的退出码。
    let spec = Inference {
        program: std::env::current_exe().expect("当前测试可执行文件的路径可取"),
        args: vec![
            "--exact".to_string(),
            "no_such_test_case_for_the_lifecycle_probe".to_string(),
        ],
    };
    let mut child = spawn_inference(&spec).expect("拉起成功");
    assert!(child.id() > 0, "子进程存在（进程号非零）");

    // 关闭序的一段：停进程并回收。
    stop_inference(&mut child).expect("停进程成功");
    assert!(
        child.try_wait().expect("查询子进程状态").is_some(),
        "停进程后子进程已被回收"
    );
}

/// 判据 ① 的第一段（失败面）：程序不存在 ⇒ `Error::Spawn`。
#[test]
fn spawn_inference_reports_io_failure_for_a_missing_program() {
    let spec = Inference {
        program: PathBuf::from("no-such-inference-service-program-xyz"),
        args: Vec::new(),
    };
    let err = spawn_inference(&spec).expect_err("不存在的程序必须失败");
    assert_matches!(err, app::wiring::Error::Spawn { .. });
}

/// 判据 ① 的第二段：`/health` 应答 ⇒ 就绪（预算内成功返回）。
#[tokio::test]
async fn await_ready_succeeds_once_health_answers() {
    let mock = Mock::start();
    mock.push_json("{\"loaded\":true}");
    let transport = mock.transport();

    let ready = await_ready(&transport, Duration::from_secs(5)).await;
    assert_matches!(ready, Ok(()));

    // 探的路径就是客户端自己的路径常量（不硬编码路径串）。
    let recorded = mock.recorded();
    assert_eq!(
        recorded.first().map(|row| row.path.as_str()),
        Some(Route::Health.path()),
        "就绪等待探的是 `/health`"
    );
}

/// 判据 ① 的第二段（失败面）：预算耗尽仍未应答 ⇒ `Error::NotReady`。
#[tokio::test]
async fn await_ready_reports_not_ready_when_the_budget_runs_out() {
    let mock = Mock::start();
    // 每次 `/health` 都回 500 ⇒ 探针恒为 `Err`。
    for _ in 0..8 {
        mock.push(500, "{}");
    }
    let transport = mock.transport();

    let budget = Duration::from_secs(1);
    let err = await_ready(&transport, budget)
        .await
        .expect_err("预算耗尽必须失败");
    assert_matches!(err, app::wiring::Error::NotReady { .. });
}

/// 判据 ②：就绪预算与运行期探针预算**是两个数**，不得互相顶替。
#[test]
fn ready_budget_and_probe_budget_are_two_numbers() {
    // 运行期单次探针预算：值 2（`rewrite/crates/kernel_schema/src/tuning.rs:302`）。
    assert_eq!(LLM_CLIENT_PROBE_BUDGET_S, 2);
    // 启动期就绪预算：唯一定义点在同文件 `:315`；它与上面的运行期预算是两个数。
    assert_ne!(LLM_CLIENT_READY_BUDGET_S, LLM_CLIENT_PROBE_BUDGET_S);
    const {
        assert!(LLM_CLIENT_READY_BUDGET_S > LLM_CLIENT_PROBE_BUDGET_S);
    }
}

/// 判据 ④：健康探针返回 `watch::Receiver<Health>`，连续 3 次失败后快照为 `Unhealthy`。
#[tokio::test]
async fn health_probe_broadcasts_three_consecutive_failures() {
    let mock = Mock::start();
    // 每次 `/health` 都回 500 ⇒ 采样恒为 `Err`。
    for _ in 0..8 {
        mock.push(500, "{}");
    }
    let transport = mock.transport();
    let rx: watch::Receiver<Health> = spawn_health_probe(transport);

    // 形状判据之一：返回型就是 `watch::Receiver<Health>`（上方类型标注即断言）。
    assert_matches!(
        *rx.borrow(),
        Health::Unknown | Health::Ok | Health::Unhealthy { .. }
    );

    // 等三个探针周期（首拍立即触发，故三次连续失败落在 ~2 × interval 之后；留一拍余量）。
    let wait = Duration::from_secs(HEALTH_PROBE_INTERVAL_S).saturating_mul(3);
    let deadline = tokio::time::Instant::now() + wait;
    let mut seen = *rx.borrow();
    while tokio::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(200)).await;
        seen = *rx.borrow();
        if matches!(seen, Health::Unhealthy { consecutive } if consecutive >= HEALTH_FAIL_STREAK) {
            break;
        }
    }
    assert_matches!(seen, Health::Unhealthy { consecutive } if consecutive == HEALTH_FAIL_STREAK);
}

/// 判据 ④ 的形状面：`spawn_health_probe` 的签名里没有 `sink` 形参（只广播不记账）。
#[test]
fn health_probe_signature_has_no_sink() {
    let src = wiring_source();
    let signature = signature_of(&src, "pub fn spawn_health_probe");
    assert!(
        !signature.to_ascii_lowercase().contains("sink"),
        "`spawn_health_probe` 只广播不记账，签名里不得出现 sink：{signature}"
    );
    // 反面对照：账本确实存在于公开面（`decon_ledger` 与 `Sink` 都用得到），故此处只判形状。
    assert!(
        src.contains("watch::Receiver<Health>"),
        "健康快照的载体是 watch 通道（§11.15.4）"
    );
}

/// 判据 ⑤：显存采样按 `VRAM_PROBE_INTERVAL_S` 秒 interval 调控制面显存端点（保留）。
#[tokio::test]
async fn vram_probe_samples_the_control_plane_endpoint() {
    let mock = Mock::start();
    mock.push_json("{\"reserve_mib\":null,\"total_mib\":24576,\"used_mib\":1024}");
    let transport = mock.transport();
    let handle = spawn_vram_probe(transport);

    // 首拍立即触发 ⇒ 一个 interval 内必有一次采样。
    let deadline = tokio::time::Instant::now() + Duration::from_secs(VRAM_PROBE_INTERVAL_S);
    loop {
        if mock
            .recorded()
            .iter()
            .any(|row| row.path == Route::Vram.path())
        {
            break;
        }
        if tokio::time::Instant::now() >= deadline {
            // 未等到采样：用 abort 收尾，让断言给出明确失败。
            handle.abort();
            panic!("显存采样在 {VRAM_PROBE_INTERVAL_S} 秒周期内未发出请求");
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    handle.abort();

    // 路径断言走**客户端自身的路径常量**（`Route::Vram.path()`），不硬编码路径串。
    let vram = mock
        .recorded()
        .into_iter()
        .find(|row| row.path == Route::Vram.path())
        .expect("发出过显存采样请求");
    assert_eq!(vram.method, "POST");
}

/// 需要真实推理服务的样例（默认 `#[ignore]`；B15 的 app 侧启动前置同口径）。
#[tokio::test]
#[ignore = "需要真实推理服务二进制与模型文件；本工作区的验收只用本地 mock"]
async fn lifecycle_against_a_real_service() {
    // 拉起规格来自配置面（`app::config::inference`）：`rewrite/configs/inference.toml` 的
    // `[inference]` 表。
    let config_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../configs");
    let spec = inference(&config_dir).expect("拉起规格可读定");

    let mut child = spawn_inference(&spec).expect("拉起推理服务进程成功");

    let text = "{\"scheme\":\"http\",\"host\":\"127.0.0.1\",\"port\":8080,\
                \"timeout_s\":5,\"allow_hosts\":[\"127.0.0.0/8\"]}";
    let cfg: llm_client::client::Config = serde_json::from_str(text).expect("客户端配置可反序列化");
    let client = llm_client::Client::new(cfg).expect("客户端可构造");
    let transport = client.transport().clone();

    // 启动期就绪预算（唯一定义点 `rewrite/crates/kernel_schema/src/tuning.rs:315`）。
    await_ready(&transport, Duration::from_secs(LLM_CLIENT_READY_BUDGET_S))
        .await
        .expect("推理服务在就绪预算内应答 `/health`");

    stop_inference(&mut child).expect("停进程成功");
}

/// 取 `wiring.rs` 源码。
fn wiring_source() -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src")
        .join("wiring.rs");
    std::fs::read_to_string(path).expect("wiring.rs 可读")
}

/// 从源码里截取某个声明的签名段（从声明行到第一个 `{` 或 `;`）。
fn signature_of<'a>(src: &'a str, marker: &str) -> &'a str {
    let Some(start) = src.find(marker) else {
        return "";
    };
    let rest = &src[start..];
    let end = rest.find(['{', ';']).unwrap_or(rest.len());
    &rest[..end]
}
