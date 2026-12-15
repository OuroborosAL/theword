//! 最小实测入口：对着自建推理服务跑一次**真实往返**（`GET /health` + 一次
//! `POST /v1/chat/completions`），供实测阶段直接调用。
//!
//! 用法（推理服务缺省 `127.0.0.1:8080`，与客户端缺省端口同值，
//! `rewrite/flint_engine/src/main.rs:41`）：
//!
//! ```text
//! cargo run -p llm_client --example roundtrip -- \
//!     --base http://127.0.0.1:8080 \
//!     --model flint \
//!     --user "用一句话说明什么是端点闭集"
//! ```
//!
//! 可选参数：
//!
//! | 参数 | 缺省 | 说明 |
//! |---|---|---|
//! | `--base <url>` | `http://127.0.0.1:8080` | 基址（客户端与推理服务缺省端口同为 8080，`rewrite/flint_engine/src/main.rs:41`；非缺省监听面须显式给端口） |
//! | `--model <id>` | `test-model` | wire 的 `model` 值（服务端与自身加载的模型 id 比对，不一致回 404） |
//! | `--kind <wire>` | `judge.classify` | 位点类别（`Model` 闭集的落盘串） |
//! | `--domain <name>` | `decon` | 推理域（`decon` / `storygen`） |
//! | `--system <text>` | 空 | system 段 |
//! | `--user <text>` | `ping` | user 段 |
//! | `--schema <json>` | 不发 | 结构化输出 schema 文本（`Request::schema_json`） |
//! | `--max-new <n>` | `128` | 生成上限（token） |
//! | `--temperature <t>` | `0.6` | 采样温度（服务端采样缺省口径见 `arch-flint.md` D11 锚点） |
//! | `--timeout-s <n>` | `300` | 本次请求的总预算（显式档） |
//! | `--allow <cidr>` | `127.0.0.1/32` + `::1/128` | 白名单项（可重复；§6.8 双栈须同时列两条） |
//!
//! 输出：stdout 一行 JSON（`{"health":…,"row":…,"text":…}`），便于实测阶段直接
//! `jq` 取值；失败走 stderr + 非零退出码（0 = 拿到可交付文本）。
//!
//! 本件是 **example 目标**（不是库的一部分）：库 crate 不建 runtime、不读环境变量
//! （§1.6 / §6.11），运行时由本 example 自己用 `tokio::runtime::Builder` 建一个
//! current-thread runtime（**不用** `#[tokio::main]`：`macros` / `rt-multi-thread`
//! 是 `app` 侧的特性门控项，§6.7）。

use std::time::Duration;

use kernel_schema::consts::{Domain, Model};
use kernel_schema::port::{Ctx, Request};
use llm_client::client::{Client, Config};
use serde_json::json;

/// 例程参数。
struct Args {
    /// 基址（`http://host:port`）。
    base: String,
    /// wire 的 `model` 值。
    model: String,
    /// 位点类别（`Model` 落盘串）。
    kind: String,
    /// 推理域（`decon` / `storygen`）。
    domain: String,
    /// system 段。
    system: String,
    /// user 段。
    user: String,
    /// 结构化输出 schema 文本（`None` = 不发 `response_format`）。
    schema: Option<String>,
    /// 生成上限（token）。
    max_new: u32,
    /// 采样温度。
    temperature: f64,
    /// 本次请求总预算（秒）。
    timeout_s: u64,
    /// 白名单项（`addr/len` 文本）。
    allow_hosts: Vec<String>,
}

impl Default for Args {
    fn default() -> Self {
        Self {
            base: "http://127.0.0.1:8080".to_string(),
            model: "test-model".to_string(),
            kind: "judge.classify".to_string(),
            domain: "decon".to_string(),
            system: String::new(),
            user: "ping".to_string(),
            schema: None,
            max_new: 128,
            temperature: 0.6,
            timeout_s: 300,
            allow_hosts: vec!["127.0.0.1/32".to_string(), "::1/128".to_string()],
        }
    }
}

/// 逐个读命令行参数（手写解析：`llm_client` 的依赖清单里没有 `clap`，§1.4）。
fn parse_args() -> Result<Args, String> {
    let mut args = Args::default();
    let mut iter = std::env::args().skip(1);
    while let Some(flag) = iter.next() {
        let mut take = |name: &str| -> Result<String, String> {
            iter.next()
                .ok_or_else(|| format!("参数 {flag} 缺少值（应为 {flag} <{name}>）"))
        };
        match flag.as_str() {
            "--base" => args.base = take("url")?,
            "--model" => args.model = take("id")?,
            "--kind" => args.kind = take("wire")?,
            "--domain" => args.domain = take("name")?,
            "--system" => args.system = take("text")?,
            "--user" => args.user = take("text")?,
            "--schema" => args.schema = Some(take("json")?),
            "--max-new" => {
                args.max_new = take("n")?
                    .parse()
                    .map_err(|err| format!("--max-new 不是整数：{err}"))?;
            }
            "--temperature" => {
                args.temperature = take("t")?
                    .parse()
                    .map_err(|err| format!("--temperature 不是数字：{err}"))?;
            }
            "--timeout-s" => {
                args.timeout_s = take("n")?
                    .parse()
                    .map_err(|err| format!("--timeout-s 不是整数：{err}"))?;
            }
            "--allow" => args.allow_hosts.push(take("cidr")?),
            other => return Err(format!("未知参数：{other}")),
        }
    }
    Ok(args)
}

/// 从基址拆出 `scheme` / `host` / `port`（手写拆分：本件不引 `url` 解析库）。
fn split_base(base: &str) -> Result<(String, String, u16), String> {
    let (scheme, rest) = base
        .split_once("://")
        .ok_or_else(|| format!("基址缺 scheme：{base}（应为 http://host:port）"))?;
    if scheme != "http" && scheme != "https" {
        return Err(format!("基址 scheme 只允许 http / https，得到 {scheme}"));
    }
    let (authority, _path) = match rest.split_once('/') {
        Some((authority, path)) => (authority, path),
        None => (rest, ""),
    };
    if authority.is_empty() {
        return Err(format!("基址缺主机：{base}"));
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) => {
            let port: u16 = port
                .parse()
                .map_err(|err| format!("基址端口不是整数：{err}"))?;
            (host, port)
        }
        None => (authority, llm_client::client::DEFAULT_PORT),
    };
    Ok((scheme.to_string(), host.to_string(), port))
}

/// 解析 `Model` 的落盘串（`Model` 闭集的 `TryFrom<&str>`，§11.2.1）。
fn parse_kind(wire: &str) -> Result<Model, String> {
    Model::try_from(wire).map_err(|_| format!("未知位点类别：{wire}"))
}

/// 解析推理域。
fn parse_domain(name: &str) -> Result<Domain, String> {
    match name {
        "decon" => Ok(Domain::Decon),
        "storygen" => Ok(Domain::Storygen),
        other => Err(format!("未知推理域：{other}（decon / storygen）")),
    }
}

/// 构造五字段 `Config`（`deny_unknown_fields`：凭据键在反序列化期即被拒）。
fn build_config(args: &Args) -> Result<Config, String> {
    let (scheme, host, port) = split_base(&args.base)?;
    serde_json::from_value(json!({
        "scheme": scheme,
        "host": host,
        "port": port,
        "timeout_s": args.timeout_s,
        "allow_hosts": args.allow_hosts,
    }))
    .map_err(|err| format!("配置反序列化失败：{err}"))
}

/// 例程主体：探活 → 生成 → 打印。
async fn run(args: Args) -> Result<(), String> {
    let cfg = build_config(&args)?;
    let client = Client::new(cfg).map_err(|err| format!("构造客户端失败：{err}"))?;

    // ① 探活：`GET /health`（Route 的兼容面观测端点；本例只判 `loaded`）。
    let health = client
        .transport()
        .health()
        .await
        .map_err(|err| format!("探活失败：{err}"))?;
    if !health.loaded {
        return Err("探活成功但 loaded=false（推理服务进程在、模型未在位）".to_string());
    }

    // ② 生成：`Port` 的文本出口（带审计行，§11.7.13）。
    let kind = parse_kind(&args.kind)?;
    let domain = parse_domain(&args.domain)?;
    let request = Request {
        model: args.model.clone(),
        kind,
        system: args.system.clone(),
        user: args.user.clone(),
        schema_json: args.schema.clone(),
        temperature: args.temperature,
        max_new: args.max_new,
        timeout: Some(Duration::from_secs(args.timeout_s)),
    };
    let ctx = Ctx {
        kind,
        domain,
        run_dir: None,
    };
    let (text, row) = client
        .chat_text_audit(&request, &ctx)
        .await
        .map_err(|err| format!("生成失败：{err}"))?;

    let out = json!({
        "health": {"loaded": health.loaded},
        "row": {
            "kind": row.kind.as_str(),
            "attempts": row.attempts,
            "salvaged": row.salvaged,
            "usage": {
                "prompt_tokens": row.usage.prompt_tokens,
                "completion_tokens": row.usage.completion_tokens,
                "total_tokens": row.usage.total_tokens,
            },
        },
        "text": text,
    });
    println!(
        "{}",
        serde_json::to_string_pretty(&out).unwrap_or_else(|_| out.to_string())
    );
    Ok(())
}

fn main() -> Result<(), String> {
    let args = parse_args()?;
    // current-thread runtime：example 自建，不用 `#[tokio::main]`（§6.7 的特性门控项归 `app`）。
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|err| format!("建 runtime 失败：{err}"))?;
    rt.block_on(run(args))
}
