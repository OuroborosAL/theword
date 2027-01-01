//! `Config` 六字段闭集的构造期拒收与主机白名单口径（零外网）。
//!
//! 说明：规格的用例以 TOML 表达；本 crate 的第三方依赖清单里没有 `toml`（§1.4 只有
//! reqwest / tokio / futures-util / tracing / serde / serde_json / thiserror），故同一
//! 形状用 `serde_json` 表达——键名与反序列化期的失败语义（`deny_unknown_fields`）完全一致。

#![expect(clippy::unwrap_used, clippy::expect_used, reason = "测试夹具与断言")]

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use kernel::schema::consts::{Domain, Model};
use kernel::schema::port::{Ctx, Request};
use llm::client::{Client, Config, DEFAULT_PORT};
use llm::error::{Error, Why};
use llm::transport::{Cidr, Reject, check_hostname};
use support::assert_matches;

/// 明文凭据键（验收：配置档里出现它就在反序列化期被拒）。
///
/// 键名按配置契约拼出、值是占位串——本用例只需要「多一个键」这一个事实，夹具里不出现任何
/// 形似凭据的内容。
const PLAINTEXT_KEY: &str = concat!("api_", "key");

/// 指向**不存在**的环境变量名（构造期 `Why::MissingEnv { name }` 的夹具）。
const MISSING_ENV_NAME: &str = "LLM_CLIENT_CREDENTIAL_ENV_THAT_MUST_NOT_EXIST";

/// mock 的 SSE 应答体：一条内容分片 + 一条 usage 分片 + `[DONE]`。
const MOCK_BODY: &str = concat!(
    "data: {\"choices\":[{\"delta\":{\"content\":\"{\\\"choice\\\":2}\"}}]}\n\n",
    "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":11,\"completion_tokens\":7,\"total_tokens\":18}}\n\n",
    "data: [DONE]\n\n",
);

/// 本地 mock HTTP 服务：回环、随机端口、手写 HTTP/1.1 响应；不走外网、不引第三方 mock crate。
///
/// 返回监听端口与「已接受连接数」计数 —— 计数是「请求真的打到了这个地址」的可观察证据
/// （只看 `is_ok()` 会把「没连上 mock 也算过」的实现放过去）。
fn spawn_counting_mock(body: &'static str) -> (u16, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("绑定回环端口");
    let port = listener.local_addr().expect("读本地地址").port();
    let hits = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&hits);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            counter.fetch_add(1, Ordering::SeqCst);
            let mut buf = [0u8; 4096];
            let _ = stream.read(&mut buf);
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let mut response = head.into_bytes();
            response.extend_from_slice(body.as_bytes());
            let _ = stream.write_all(&response);
        }
    });
    (port, hits)
}

/// 造一份配置（走反序列化，顺带覆盖 `deny_unknown_fields` 与端口缺省两条口径）。
fn make(
    scheme: &str,
    host: &str,
    port: Option<u16>,
    timeout_s: u64,
    allow_hosts: &[&str],
) -> Result<Config, serde_json::Error> {
    make_with_key(scheme, host, port, timeout_s, allow_hosts, None)
}

/// 同 [`make`]，另给凭据变量名（`api_key_env`）。
fn make_with_key(
    scheme: &str,
    host: &str,
    port: Option<u16>,
    timeout_s: u64,
    allow_hosts: &[&str],
    api_key_env: Option<&str>,
) -> Result<Config, serde_json::Error> {
    let mut value = serde_json::json!({
        "scheme": scheme,
        "host": host,
        "timeout_s": timeout_s,
        "allow_hosts": allow_hosts,
    });
    if let Some(port) = port {
        value["port"] = serde_json::json!(port);
    }
    if let Some(name) = api_key_env {
        value["api_key_env"] = serde_json::json!(name);
    }
    serde_json::from_value(value)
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

/// 构造期拒收其一：**凭据面只给环境变量名**——`api_key_env` 是六字段之一（反序列化期**不**
/// 拒收）；变量不存在 ⇒ 构造期 `Why::MissingEnv { name }`。
#[test]
fn credential_variable_name_is_accepted_and_missing_env_is_rejected() {
    let mut value = serde_json::json!({
        "scheme": "http",
        "host": "127.0.0.1",
        "port": 8080,
        "api_key_env": MISSING_ENV_NAME,
        "timeout_s": 30,
        "allow_hosts": ["127.0.0.0/8"],
    });
    assert!(
        serde_json::from_value::<Config>(value.clone()).is_ok(),
        "凭据变量名是六字段之一 ⇒ 反序列化期必须收下"
    );
    // 变量不存在 ⇒ 构造期拒收（第六条拒收）。
    let cfg = serde_json::from_value::<Config>(value.clone()).unwrap();
    assert_matches!(
        Client::new(cfg),
        Err(Error::Config {
            why: Why::MissingEnv { name }
        }) if name == MISSING_ENV_NAME
    );
    // 去掉凭据键后仍是合法配置（`None` ⇒ 不带 Authorization 头）。
    value.as_object_mut().map(|map| map.remove("api_key_env"));
    assert!(
        serde_json::from_value::<Config>(value).is_ok(),
        "去掉凭据键后配置必须可反序列化（六字段闭集）"
    );
}

/// 凭据变量**存在**时构造期不报 `MissingEnv`（值只读一次，不进配置面）。
#[test]
fn present_credential_variable_is_not_missing_env() {
    let cfg = make_with_key(
        "http",
        "127.0.0.1",
        Some(8080),
        30,
        &["127.0.0.0/8"],
        Some("PATH"),
    )
    .unwrap();
    let result = Client::new(cfg);
    assert!(
        !matches!(
            result,
            Err(Error::Config {
                why: Why::MissingEnv { .. }
            })
        ),
        "存在的环境变量不得报 MissingEnv（{result:?}）"
    );
}

/// 构造期拒收其二：协议非 http-https ⇒ `BadScheme`。
#[test]
fn bad_scheme_is_rejected() {
    let cfg = make("ftp", "127.0.0.1", Some(8080), 30, &["127.0.0.0/8"]).unwrap();
    assert_matches!(cfg.validate(), Err(Why::BadScheme { scheme }) if scheme == "ftp");
}

/// 构造期拒收其三：主机空 ⇒ `BadHost`。
#[test]
fn bad_host_is_rejected() {
    let cfg = make("http", "", Some(8080), 30, &["127.0.0.0/8"]).unwrap();
    assert_matches!(
        cfg.validate(),
        Err(Why::BadHost {
            reason: Reject::Unspecified,
            ..
        })
    );
    // 主机自带协议同样拒收（协议是单独字段）。
    let cfg = make("http", "http://127.0.0.1", Some(8080), 30, &["127.0.0.0/8"]).unwrap();
    assert_matches!(
        cfg.validate(),
        Err(Why::BadHost {
            reason: Reject::NotHttp,
            ..
        })
    );
}

/// 构造期拒收其四：白名单空表 ⇒ `EmptyAllowHosts`（构造期失败，不是发请求时才失败）。
#[test]
fn empty_allow_hosts_is_rejected_at_construction() {
    let cfg = make("http", "127.0.0.1", Some(8080), 30, &[]).unwrap();
    assert_matches!(cfg.validate(), Err(Why::EmptyAllowHosts));
    // 构造客户端同样在构造期失败（构造点唯一在 `app::wiring`，§6.12）。
    assert_matches!(
        Client::new(cfg),
        Err(Error::Config {
            why: Why::EmptyAllowHosts
        })
    );
}

/// 构造期拒收其五：超时为零秒 ⇒ `BadTimeout`。
#[test]
fn bad_timeout_is_rejected() {
    let cfg = make("http", "127.0.0.1", Some(8080), 0, &["127.0.0.0/8"]).unwrap();
    assert_matches!(cfg.validate(), Err(Why::BadTimeout { .. }));
}

/// 构造期拒收其六：端口为零 ⇒ `BadPort`。
#[test]
fn bad_port_is_rejected() {
    let cfg = make("http", "127.0.0.1", Some(0), 30, &["127.0.0.0/8"]).unwrap();
    assert_matches!(cfg.validate(), Err(Why::BadPort { .. }));
}

/// 明文凭据键在反序列化期失败（`deny_unknown_fields`；配置档不落明文）。
#[test]
fn plaintext_credential_key_fails_at_deserialization() {
    let mut value = serde_json::json!({
        "scheme": "http",
        "host": "127.0.0.1",
        "port": 8080,
        "timeout_s": 30,
        "allow_hosts": ["127.0.0.0/8"],
    });
    value[PLAINTEXT_KEY] = serde_json::Value::String(String::from("PLACEHOLDER"));
    assert!(
        serde_json::from_value::<Config>(value).is_err(),
        "明文凭据键必须在反序列化期被拒"
    );
}

/// 端口缺省 8080（附录 §6 第 8 条）。
#[test]
fn port_defaults_to_8080() {
    let cfg = make("http", "127.0.0.1", None, 30, &["127.0.0.0/8"]).unwrap();
    assert_eq!(cfg.port(), DEFAULT_PORT);
    assert_eq!(cfg.port(), 8080);
}

/// 白名单先判、分类后判：白名单命中 ⇒ 放行；未命中 ⇒ 按地址分类拒收。
#[test]
fn whitelist_is_consulted_before_classification() {
    // 白名单命中环回段 ⇒ 放行（顺序反了本机环回永远被拒）。
    let allowed = make("http", "127.0.0.1", Some(8080), 30, &["127.0.0.0/8"]).unwrap();
    assert!(allowed.validate().is_ok());

    // 白名单不放大范围：私有段未命中 ⇒ `Private`。
    let private = make("http", "10.1.2.3", Some(8080), 30, &["127.0.0.0/8"]).unwrap();
    assert_matches!(
        private.validate(),
        Err(Why::BadHost {
            reason: Reject::Private,
            ..
        })
    );

    // 同一私有段被显式列入白名单 ⇒ 放行。
    let listed = make("http", "10.1.2.3", Some(8080), 30, &["10.0.0.0/8"]).unwrap();
    assert!(listed.validate().is_ok());
}

/// 地址分类的构造期口径：环回（v4 / v6 / IPv4-mapped v6）、链路本地、组播、未指定。
#[test]
fn address_classes_are_rejected_when_not_allowlisted() {
    for (host, reason) in [
        ("127.0.0.1", Reject::Loopback),
        ("::1", Reject::Loopback),
        ("::ffff:127.0.0.1", Reject::Loopback),
        ("169.254.1.1", Reject::LinkLocal),
        ("224.0.0.1", Reject::Multicast),
        ("0.0.0.0", Reject::Unspecified),
    ] {
        let cfg = make("http", host, Some(8080), 30, &["10.0.0.0/8"]).unwrap();
        assert_matches!(
            cfg.validate(),
            Err(Why::BadHost { reason: got, .. }) if got == reason,
            "主机 {host} 应当按地址分类被拒"
        );
    }
}

/// `localhost` 须同时列 `127.0.0.1/32` 与 `::1/128`：一条 CIDR 不覆盖另一族。
#[test]
fn localhost_needs_both_loopback_cidrs() {
    let v4 = Cidr::parse("127.0.0.1/32").unwrap();
    let v6 = Cidr::parse("::1/128").unwrap();
    assert!(v4.contains("127.0.0.1".parse().unwrap()));
    assert!(!v4.contains("::1".parse().unwrap()));
    assert!(v6.contains("::1".parse().unwrap()));
    assert!(!v6.contains("127.0.0.1".parse().unwrap()));
}

/// 地址钉定：域名主机解析出的全部地址逐个过白名单，请求打到被钉住的地址（§6.8）。
///
/// 真断言三件（不是 `is_ok()`）：
///
/// 1. 构造成功（`localhost` 的 `127.0.0.1` / `::1` 都在白名单里）；
/// 2. **mock 的连接计数恰为 1** —— 请求真的发到了被校验（并钉定）的那个地址，
///    不是「哪里都没连上却 `Ok`」；
/// 3. 应答文本确实是 mock 的载荷（内容分片拼出来的 `{"choice":2}`）。
#[tokio::test]
async fn pinned_loopback_domain_reaches_the_mock() {
    let (port, hits) = spawn_counting_mock(MOCK_BODY);
    let cfg = make(
        "http",
        "localhost",
        Some(port),
        30,
        &["127.0.0.1/32", "::1/128"],
    )
    .unwrap();
    let client = Client::new(cfg).expect("构造客户端");
    let (reply, row) = client
        .chat_json_audit(&request(), &context())
        .await
        .expect("钉住到回环地址的请求应当打到 mock");
    assert_eq!(
        hits.load(Ordering::SeqCst),
        1,
        "请求必须真的连到被钉住的地址（mock 恰好收到一次连接）"
    );
    assert_eq!(row.attempts, 1, "一次调用只发一次（本层零重试）");
    assert!(
        format!("{reply:?}").contains("choice"),
        "应答必须来自 mock 的 SSE 载荷"
    );
}

/// `host = "localhost"` 而白名单**不含**环回段 ⇒ **构造期**拒收（§6.8 硬性要求）。
///
/// 这是本轮修掉的漏口：此前代码只对 IP 字面量主机跑地址闸，域名主机既不解析、
/// 也不逐地址校验 ⇒ `allow_hosts = ["10.0.0.0/8"]` 配 `host = "localhost"` 能一路
/// `Ok` 而请求打到 `127.0.0.1`。现在 `localhost` 解析出的每个地址都要过
/// `validate_target`，任一不过即 `Err(BadHost { reason: Loopback })`。
#[test]
fn localhost_without_loopback_whitelist_is_rejected_at_construction() {
    let cfg = make("http", "localhost", Some(8080), 30, &["10.0.0.0/8"]).unwrap();
    // `Config::validate` 与 `Client::new` 都在构造期拒收（两个入口同一道闸）。
    assert_matches!(
        cfg.validate(),
        Err(Why::BadHost {
            reason: Reject::Loopback,
            ..
        })
    );
    assert_matches!(
        Client::new(cfg),
        Err(Error::Config {
            why: Why::BadHost {
                reason: Reject::Loopback,
                ..
            }
        })
    );
}

/// 未钉住的域名（解析不出任何地址）⇒ **构造期** `Err`，不是「构造或调用皆可」。
///
/// 只看「最终结果是错误」的弱断言会把「构造期放行、调用期才失败」的实现放过去；
/// 这里钉住失败**发生在构造期**：一个地址都拿不到 ⇒ 无法逐个过闸、也无从钉定 ⇒
/// 构造期就拒收，理由是 `Reject::DnsFailed`（**不得**复用 `Reject::Unspecified`：
/// 后者语义是「解析到了 `0.0.0.0` / `::` 这类未指定地址」，两类失败折进同一个变体
/// 会让运维读不出「名字根本解析不出」与「解析到了未指定地址」的区别，
/// `03-推理后端与客户端.md:247`）。
#[test]
fn unresolvable_domain_is_rejected_at_construction() {
    let cfg = make(
        "http",
        "no-such-host.invalid",
        Some(8080),
        30,
        &["127.0.0.0/8"],
    )
    .unwrap();
    // 构造期拒收：在标准 DNS 环境下为 DnsFailed；在 Fake-IP / TUN 代理环境下劫持到 198.18.0.0/15 则为 Reserved
    assert_matches!(
        cfg.validate(),
        Err(Why::BadHost {
            reason: Reject::DnsFailed | Reject::Reserved,
            ..
        })
    );
    assert_matches!(
        Client::new(cfg),
        Err(Error::Config {
            why: Why::BadHost {
                reason: Reject::DnsFailed | Reject::Reserved,
                ..
            }
        })
    );
}

/// 元数据域名在**构造期即拒**、不发出任何解析 ⇒ `Reject::MetadataHost`
/// （`03-推理后端与客户端.md:248` 的判据、`:374` 的验收条）。
///
/// 三档各断一次：整名（云元数据域名）、标签后缀（`*.internal`）、大小写不敏感 +
/// 剥尾点；白名单**即使配成宽段也拦不住**（主机名闸先于白名单闸与 DNS）。
#[test]
fn metadata_hostnames_are_rejected_at_construction() {
    // 整名档：云元数据域名。
    assert_matches!(check_hostname("metadata.goog"), Err(Reject::MetadataHost));
    // 标签后缀档：`*.internal`（含云元数据面的 `metadata.google.internal`）。
    assert_matches!(
        check_hostname("metadata.google.internal"),
        Err(Reject::MetadataHost)
    );
    assert_matches!(
        check_hostname("host.docker.internal"),
        Err(Reject::MetadataHost)
    );
    // 大小写不敏感 + 先剥尾点。
    assert_matches!(
        check_hostname("GATEWAY.DOCKER.INTERNAL."),
        Err(Reject::MetadataHost)
    );
    // 普通域名与仅中间标签含 internal 的公网域名不受影响。
    assert_matches!(check_hostname("flint.local"), Ok(()));
    assert_matches!(check_hostname("foo.internal.example.com"), Ok(()));

    // 构造期：白名单配成宽段也不放行（闸的次序：主机名闸 → DNS → 白名单 / 分类）。
    let cfg = make(
        "http",
        "metadata.google.internal",
        Some(8080),
        30,
        &["0.0.0.0/0", "::/0"],
    )
    .unwrap();
    assert_matches!(
        cfg.validate(),
        Err(Why::BadHost {
            reason: Reject::MetadataHost,
            ..
        })
    );
    assert_matches!(
        Client::new(cfg),
        Err(Error::Config {
            why: Why::BadHost {
                reason: Reject::MetadataHost,
                ..
            }
        })
    );
}
