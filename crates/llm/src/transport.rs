//! 推理服务 HTTP 传输面：HTTP 客户端装配、端点路由、主机白名单与地址分类、请求体
//! 构造、SSE 流式解析、单次请求路径（发送 + 状态码 → 错误映射）。
//!
//! 对端是本项目自建的推理服务（独立进程 / 独立 cargo workspace，两者之间**只有 HTTP
//! wire**，`arch-flint.md` **D18** 锚点）。wire 面 = **兼容面 3**（`POST
//! /v1/chat/completions`、`GET /v1/models`、`GET /health`）+ **控制面 3**（`POST
//! <control>/models/load`、`POST <control>/models/unload`、`POST <control>/vram`）——
//! `arch-flint.md` **D15** 锚点（服务面端点闭集：兼容面 3 + 控制面 3，生成面只留一个
//! 生成端点）。
//!
//! 模块纪律（本 crate 通用，`02-crate与目标文件.md:13`-`:24`）：
//!
//! - **零重试**：本模块所有方法没有重试形参、内部也没有循环（§6.10）——重试是
//!   自愈层（`jsonsafe`）的独占权。
//! - **零模块级只读静态**：本 crate 的只读登记表为空（§4.0）。
//! - **零后台任务**：本模块不起任何常驻任务、不做定时采样（§11.7.14）。
//! - **可见性默认 `pub(crate)`**：只有 §1.3「传输」行点名的件、§11.7.8 的
//!   `map_status`、§6.8 的三道闸与 [`read_sse`] 是 `pub`；请求体拼装四件
//!   （`ChatBody` / `Message` / `StreamOptions` / `ResponseFormat`）与应答容器
//!   `RawReply` 一律 `pub(crate)`（§11.7.1 降级断言）。
//! - **闭集手写**：本 crate 的闭集（`Route` / `Reject` 与 `error::Why`）一律手写
//!   `enum`、全集也手写（`Route::ALL` / `Reject::ALL` / `Why::ALL`）——`kernel_schema`
//!   的 `wire_closed_set!` 宏路径不在 `LLM_CLIENT_ALLOWED_KERNEL_SCHEMA_CALLS` 六项
//!   白名单内（`rewrite/RUST-FEATURES.md:127` 判据第 5 行），调用它会让 `tools` 的
//!   依赖方向门禁失败（`arch-flint.md` **D17**）。
//!
//! 与 crate 内其它模块的关系（§2.4 B 表 S1 行：七个模块同层，无高低层差）：
//!
//! - `crate::client`（配置面 `Config`）、`crate::error`（错误面 `Error` / `Why`）
//!   与 `crate::parse`（文本容错原语）都是本 crate 内的件。
//! - `parse::strip_fence` 由上层自愈层（`jsonsafe`）在解析前统一剥除一次，
//!   本层原样返回聚合文本（不重复剥围栏）；**截断抢救也不在本层**——抢救出不出由
//!   `jsonsafe` 判（§11.7.10：抢救不出 ⇒ `state = Failed` + 非空 `notes`）。
//!
//! [`build_http_client`] 吃配置面，在**建 `reqwest::Client` 时**完成三步——
//! ① 解析 `host` 的**全部**地址（IP 字面量不解析，直接用本身）；
//! ② 逐个地址过 [`validate_target`]（白名单先判、分类后判），任一不过即
//!    `Err(Error::Config { why: Why::BadHost { .. } })`，**一个请求都不发出去**；
//! ③ 把**已校验**的 `SocketAddr` 经 `ClientBuilder::resolve_to_addrs` 钉进客户端，
//!    之后的请求不再走第二次未校验的 DNS（DNS rebinding 的两次结果可以不同）。
//!
//! 另有一道**主机名闸** [`check_hostname`]（与 IP 闸并列的最后防线，§6.8 主机名封禁行）：
//! 它在 DNS 解析**之前**判主机名，命中云元数据面 / 容器内网网关别名 ⇒ `Reject::MetadataHost`，
//! 构造期即拒、**不发出任何解析**。
//!
//! 特殊用途名（`localhost` 与 `*.localhost`）**显式**过同一道**地址**闸：它们解析出的地址
//! 必须全部在白名单里（`allow_hosts` 不含目标 ⇒ 构造期拒收），不靠「DNS 恰好返回环回」
//! 兜底（§6.8 双栈条：`rewrite/configs/strata.toml` 的 `[security].allow_hosts` 同时列
//! `127.0.0.1/32` 与 `::1/128`）。**取舍**：主机名闸**不**按名封禁 `localhost`——
//! 本机推理服务场景以该名解析出双栈地址（§6.8 双栈条），按名封禁会让那条规则成为死条文；
//! 环回段能否放行**只**由配置面的静态白名单决定（`M8.1.4`：唯一放行口是静态白名单）。
//!
//! `Transport::new` 保留 §11.7.6 的 `(client, cfg)` 签名，因此它对同一份 `host` 再跑一遍
//! 解析与逐地址校验，但**不**钉定（钉定需要建客户端，只有 [`build_http_client`] 能建）。
//!
//! 1. **`response_format` 的线上形状**：§6.5 只钉「可选、`None` 时整个键不出现」，
//!    未钉 JSON 形状。此处采用 OpenAI 兼容的
//!    `{"type":"json_schema","json_schema":{"name":"response","schema":...}}`。
//! 2. **`Config` 的字段可见性**：本模块要读 `scheme` / `host` / `port` /
//!    `timeout_s` 四项（§6.3 的 `Transport` 持 `cfg: crate::client::Config`），
//!    故 `client::Config` 的这四个字段须对 crate 内可见（`pub` 或 `pub(crate)`）；
//!    `client` 片若保持字段私有，须另给同名的 crate 内访问器。

use core::fmt::Write;
use std::collections::VecDeque;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use futures_util::Stream;
use futures_util::StreamExt;
use kernel::schema::chat_json::Usage;
use kernel::schema::tuning::{
    CONTROL_MODEL_LOAD_PATH, CONTROL_MODEL_UNLOAD_PATH, CONTROL_VRAM_PATH, HEAD,
    LLM_CLIENT_IDLE_TIMEOUT_S, LLM_CLIENT_PROBE_BUDGET_S, UNLOAD_BUDGET,
};
use serde::{Deserialize, Serialize};
use tokio::sync::{Mutex as TokioMutex, Notify};

use crate::client::Config;
use crate::error::{Error, Why};

/// 生成端点路径（兼容面三条里唯一的**生成**端点，§6.4 端点矩阵）。
///
/// 端点白名单是**闭集**：兼容面 3（`/v1/chat/completions` / `/v1/models` /
/// `/health`）+ 控制面 3（`arch-flint.md` **D15** 锚点）。生成面走独立的
/// `chat_completions` 方法，**不在** [`Route`] 里；本常量是它唯一的路径字面。
///
/// 可见性：模块内私有——生成面是 `pub(crate)` 面，它的路径字面不外扩（§11.7.1 的
/// 12 名根清单不含它）。
const CHAT_PATH: &str = "/v1/chat/completions";

/// 兼容面模型列表端点路径（`GET /v1/models`）。
///
/// 承载方法是 [`Transport::models`]，应答面是 [`Models`]（模型 id 与驻留状态）。
const MODELS_PATH: &str = "/v1/models";

/// 健康探针自身的预算（§6.6）：探针不吃生成档的预算。
pub const PROBE_BUDGET: Duration = Duration::from_secs(LLM_CLIENT_PROBE_BUDGET_S);

/// 流式分片空闲上限（§6.6）：**不**配成 `ClientBuilder::timeout`，只作分片级预算。
pub const IDLE_TIMEOUT: Duration = Duration::from_secs(LLM_CLIENT_IDLE_TIMEOUT_S);

/// 应答体字节上限（32 MiB）：流式与非流式均按增量字节计，防止失控应答耗尽内存。
pub const MAX_BODY_BYTES: usize = 32 * 1024 * 1024;

/// 熔断器打开态的哨兵 `body_head` 字面（供 `jsonsafe` 快速失败不重试）。
pub(crate) const CIRCUIT_OPEN_MARKER: &str = "circuit breaker open";

/// 熔断器配置（`failure_threshold == 0` 表示禁用）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CircuitConfig {
    /// 连续瞬态/服务端失败达到此阈值后熔断器打开（`0` = 禁用）。
    pub failure_threshold: u32,
    /// 打开态持续冷却时长，过后进入 `HalfOpen` 放行单次探测。
    pub cooldown: Duration,
}

impl CircuitConfig {
    /// 构造启用态熔断器配置。
    #[must_use]
    pub const fn new(failure_threshold: u32, cooldown: Duration) -> Self {
        Self {
            failure_threshold,
            cooldown,
        }
    }

    /// 构造禁用态配置（缺省行为，不影响既有调用）。
    #[must_use]
    pub const fn disabled() -> Self {
        Self {
            failure_threshold: 0,
            cooldown: Duration::ZERO,
        }
    }
}

/// 熔断器三态。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CircuitState {
    /// 正常放行。
    Closed,
    /// 快速失败，拒绝请求直至冷却到期。
    Open,
    /// 冷却到期，仅放行单次探测请求。
    HalfOpen,
}

#[derive(Debug)]
struct CircuitInner {
    state: CircuitState,
    consecutive_failures: u32,
    opened_at: Option<tokio::time::Instant>,
    probe_in_flight: bool,
}

/// 轻量并发安全三态熔断器（`Closed → Open → HalfOpen → Closed`）。
#[derive(Clone, Debug)]
pub struct CircuitBreaker {
    config: CircuitConfig,
    inner: std::sync::Arc<std::sync::Mutex<CircuitInner>>,
}

struct CircuitProbeGuard<'a> {
    breaker: &'a CircuitBreaker,
    armed: bool,
}

impl Drop for CircuitProbeGuard<'_> {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        let mut inner = self.breaker.lock();
        if inner.state == CircuitState::HalfOpen {
            inner.probe_in_flight = false;
        }
    }
}

impl CircuitBreaker {
    /// 创建熔断器实例（初始为 `Closed`）。
    #[must_use]
    pub fn new(config: CircuitConfig) -> Self {
        Self {
            config,
            inner: std::sync::Arc::new(std::sync::Mutex::new(CircuitInner {
                state: CircuitState::Closed,
                consecutive_failures: 0,
                opened_at: None,
                probe_in_flight: false,
            })),
        }
    }

    /// 创建禁用态熔断器。
    #[must_use]
    pub fn disabled() -> Self {
        Self::new(CircuitConfig::disabled())
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, CircuitInner> {
        match self.inner.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    /// 当前熔断状态（若已冷却到期，只读查询也反映 `HalfOpen`）。
    #[must_use]
    pub fn state(&self) -> CircuitState {
        if self.config.failure_threshold == 0 {
            return CircuitState::Closed;
        }
        let inner = self.lock();
        if inner.state == CircuitState::Open
            && let Some(opened_at) = inner.opened_at
            && opened_at.elapsed() >= self.config.cooldown
        {
            return CircuitState::HalfOpen;
        }
        inner.state
    }

    /// 请求前检查：打开态或探测占满时立即返回 `Err(Error::BadStatusRetry { status: 503, .. })`。
    pub fn check(&self) -> Result<(), Error> {
        if self.config.failure_threshold == 0 {
            return Ok(());
        }
        let mut inner = self.lock();
        match inner.state {
            CircuitState::Closed => Ok(()),
            CircuitState::Open => {
                if let Some(opened_at) = inner.opened_at {
                    let elapsed = opened_at.elapsed();
                    if elapsed >= self.config.cooldown {
                        inner.state = CircuitState::HalfOpen;
                        inner.probe_in_flight = true;
                        return Ok(());
                    }
                    let remain = self.config.cooldown.saturating_sub(elapsed);
                    let secs = remain.as_secs().max(1);
                    return Err(Error::BadStatusRetry {
                        status: 503,
                        retry_after_s: Some(secs),
                        body_head: CIRCUIT_OPEN_MARKER.to_owned(),
                    });
                }
                Err(Error::BadStatusRetry {
                    status: 503,
                    retry_after_s: None,
                    body_head: CIRCUIT_OPEN_MARKER.to_owned(),
                })
            }
            CircuitState::HalfOpen => {
                if inner.probe_in_flight {
                    return Err(Error::BadStatusRetry {
                        status: 503,
                        retry_after_s: Some(1),
                        body_head: CIRCUIT_OPEN_MARKER.to_owned(),
                    });
                }
                inner.probe_in_flight = true;
                Ok(())
            }
        }
    }

    fn acquire_probe_guard(&self) -> CircuitProbeGuard<'_> {
        CircuitProbeGuard {
            breaker: self,
            armed: self.config.failure_threshold > 0,
        }
    }

    /// 记录一次成功请求：重置计数并回到 `Closed`。
    pub fn record_success(&self) {
        if self.config.failure_threshold == 0 {
            return;
        }
        let mut inner = self.lock();
        inner.state = CircuitState::Closed;
        inner.consecutive_failures = 0;
        inner.opened_at = None;
        inner.probe_in_flight = false;
    }

    /// 记录一次可熔断失败：累计达阈值或探测失败时切至 `Open`。
    pub fn record_failure(&self) {
        if self.config.failure_threshold == 0 {
            return;
        }
        let now = tokio::time::Instant::now();
        let mut inner = self.lock();
        match inner.state {
            CircuitState::HalfOpen => {
                inner.state = CircuitState::Open;
                inner.opened_at = Some(now);
                inner.probe_in_flight = false;
            }
            CircuitState::Closed => {
                inner.consecutive_failures = inner.consecutive_failures.saturating_add(1);
                if inner.consecutive_failures >= self.config.failure_threshold {
                    inner.state = CircuitState::Open;
                    inner.opened_at = Some(now);
                    inner.probe_in_flight = false;
                }
            }
            CircuitState::Open => {
                inner.opened_at = Some(now);
                inner.probe_in_flight = false;
            }
        }
    }
}

fn should_trip_circuit(err: &Error) -> bool {
    match err {
        Error::BadStatusRetry { body_head, .. } => body_head != CIRCUIT_OPEN_MARKER,
        Error::BadStatus { status, .. } => *status >= 500,
        Error::StreamIdle { .. } | Error::QueueBudget { .. } | Error::Incomplete { .. } => true,
        Error::Transport(e) => e.is_timeout() || e.is_connect(),
        Error::StreamError { kind, code, .. } => {
            kind.contains("server_error") || code == "internal_error"
        }
        _ => false,
    }
}

/// 端点路径的编译期单源（§11.7.3）。
///
/// `path()` 返回 `&'static str` 常量——调用方不得自传路径（`Url::join` 对绝对 URL 会
/// 整段替换 `base`，是「白名单校验过 `base` 却仍能把请求发去别处」的唯一入口，§6.4）。
/// 三条控制面路径的字面在 `kernel::schema::tuning`（定义点唯一），本模块只 `use`。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Route {
    /// `GET /health`：启动探活与健康检查（只读观测面）。
    Health,
    /// `POST <control>/models/load`：装入 / 重配驻留（控制面写端点）。
    ModelLoad,
    /// `POST <control>/models/unload`：卸载模型实例（按**实例 id** 卸，控制面写端点）。
    ModelUnload,
    /// `POST <control>/vram`：调整显存保留量（控制面写端点）。
    Vram,
}

impl Route {
    /// 端点闭集的全集（生成面与兼容面模型列表面不在其中）。
    pub const ALL: [Route; 4] = [
        Route::Health,
        Route::ModelLoad,
        Route::ModelUnload,
        Route::Vram,
    ];

    /// 端点路径（`&'static str`）。
    ///
    /// `Health => "/health"`；三个控制变体 ⇒ `kernel::schema::tuning` 的三条完整路径常量
    /// （前缀字面**只**在那一处）。
    pub const fn path(self) -> &'static str {
        match self {
            Route::Health => "/health",
            Route::ModelLoad => CONTROL_MODEL_LOAD_PATH,
            Route::ModelUnload => CONTROL_MODEL_UNLOAD_PATH,
            Route::Vram => CONTROL_VRAM_PATH,
        }
    }
}

/// 主机白名单项：自建 CIDR（不引 `ipnet`，§6.3）。
///
/// 字段私有 ⇒ 只能用 [`Cidr::parse`] 构造（`allow_hosts` 的配置面是
/// `"addr/len"` 文本，§6.8）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cidr {
    /// 网络地址（掩码位之外的部分在比较时被清零）。
    base: IpAddr,
    /// 前缀长度（位）：IPv4 ≤ 32、IPv6 ≤ 128。
    len: u8,
}

impl Cidr {
    /// 自 `"addr/len"` 文本解析；`len` 越出地址族位数 ⇒ `None`。
    ///
    /// 文本形状与配置面一致（`allow_hosts = ["127.0.0.0/8"]`）：`client::Config`
    /// 的反序列化对本型调 [`Cidr::parse`]（不在本型上另挂 `Deserialize`，§3 的
    /// derive 清单只有 `Clone, Copy, Debug, PartialEq, Eq`）。
    pub fn parse(s: &str) -> Option<Cidr> {
        let (addr, len) = s.split_once('/')?;
        let base: IpAddr = addr.parse().ok()?;
        let len: u8 = len.parse().ok()?;
        let max = match base {
            IpAddr::V4(_) => 32u8,
            IpAddr::V6(_) => 128u8,
        };
        if len > max {
            return None;
        }
        Some(Cidr { base, len })
    }

    /// 本白名单项是否覆盖 `ip`。
    ///
    /// IPv4-mapped v6（`::ffff:127.0.0.1`）先归一到 IPv4 再比（§6.8 的 mapped
    /// 口径在此与 [`classify`] 同源）；mapped 的网络地址归一时前缀长度同步减 96
    /// （`::ffff:127.0.0.0/104` ⇒ `127.0.0.0/8`）。
    pub fn contains(&self, ip: IpAddr) -> bool {
        let (base, len) = match self.base {
            IpAddr::V4(v4) => (IpAddr::V4(v4), self.len),
            IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
                Some(v4) => (IpAddr::V4(v4), self.len.saturating_sub(96)),
                None => (IpAddr::V6(v6), self.len),
            },
        };
        match (base, canonical(ip)) {
            (IpAddr::V4(base), IpAddr::V4(ip)) => {
                let mask = mask4(len);
                (u32::from(base) & mask) == (u32::from(ip) & mask)
            }
            (IpAddr::V6(base), IpAddr::V6(ip)) => {
                let mask = mask6(len);
                (u128::from(base) & mask) == (u128::from(ip) & mask)
            }
            _ => false,
        }
    }
}

/// 主机拒绝原因（**九**变体闭集，§1.9 / `03-推理后端与客户端.md:90`）。
///
/// 定义点在本模块：`lib.rs` 再导出它，`error` 模块以 `use` 取用、不复制第二份
/// （§4.0 闭集唯一）。
///
/// **手写闭集**（`rewrite/RUST-FEATURES.md:127` 判据第 5 行：`wire_closed_set!` 宏路径
/// 不在依赖方向白名单内 ⇒ 强制手写；`arch-flint.md` **D17**）：手写 `enum` + 手写
/// [`Reject::ALL`] + 字面单一源（[`Reject::as_str`]），变体与全集一一对应，**不加**
/// `#[non_exhaustive]`（crate 内闭集）。
///
/// 前七个是**地址类**（由 [`classify`] / [`check_scheme`] 产出），后两个分别由
/// **解析失败路径**（[`check_host`]）与**主机名闸**（[`check_hostname`]）产出
/// ——二者**不经** [`classify`]（`03-推理后端与客户端.md:374` 的判据同款分层）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reject {
    /// 协议不是 `http` / `https`（`file://` / `ftp://` / `unix://` 等）。
    NotHttp,
    /// 环回地址（`127.0.0.0/8`、`::1`）。
    Loopback,
    /// 私有段（RFC1918、IPv6 唯一本地地址）。
    Private,
    /// 链路本地段（`169.254.0.0/16`、`fe80::/10`；云元数据地址也落此段）。
    LinkLocal,
    /// 保留段（见 [`v4_reserved`] 的前缀表）。
    Reserved,
    /// 未指定地址（`0.0.0.0`、`::`）。
    Unspecified,
    /// 组播地址。
    Multicast,
    /// 主机名解析不出任何地址（DNS 失败 / 名字不存在）。
    ///
    /// 与 [`Reject::Unspecified`] 分开：后者语义是「解析到了 `0.0.0.0` / `::` 这类
    /// 未指定地址」，把两类失败折进同一个变体会让运维读不出「名字根本解析不出」与
    /// 「解析到了未指定地址」的区别（`03-推理后端与客户端.md:247`：「解析失败是独立的
    /// 硬失败……**不得**复用 `Reject::Unspecified`」）。
    DnsFailed,
    /// 主机名命中封禁名单（云元数据面 / 容器内网网关别名）。
    ///
    /// 由 [`check_hostname`] 在 **DNS 解析之前**产出 ⇒ 构造期即拒、**不发出任何解析**
    /// （`03-推理后端与客户端.md:248`、`:374`）。
    MetadataHost,
}

impl Reject {
    /// 变体全集（手写闭集：全集也手写，理由见类型文档）。
    pub const ALL: [Reject; 9] = [
        Reject::NotHttp,
        Reject::Loopback,
        Reject::Private,
        Reject::LinkLocal,
        Reject::Reserved,
        Reject::Unspecified,
        Reject::Multicast,
        Reject::DnsFailed,
        Reject::MetadataHost,
    ];

    /// 变体标签（字面单一源：本闭集的出声字面只在此处出现一次）。
    pub const fn as_str(&self) -> &'static str {
        match self {
            Reject::NotHttp => "not_http",
            Reject::Loopback => "loopback",
            Reject::Private => "private",
            Reject::LinkLocal => "link_local",
            Reject::Reserved => "reserved",
            Reject::Unspecified => "unspecified",
            Reject::Multicast => "multicast",
            Reject::DnsFailed => "dns_failed",
            Reject::MetadataHost => "metadata_host",
        }
    }
}

/// 传输对象：三个字段全部私有 ⇒ 构造完成后「发到哪个主机」不可改（§6.3）。
///
/// 字段：`client`（连接池）、`base`（基址 URL）、`cfg`（配置面，只读）。
#[derive(Clone, Debug)]
pub struct Transport {
    client: reqwest::Client,
    base: reqwest::Url,
    cfg: Config,
    pub(crate) usage_events: std::sync::Arc<std::sync::Mutex<Option<Vec<UsageEvent>>>>,
    pub(crate) response_diagnostics:
        std::sync::Arc<std::sync::Mutex<Option<Vec<ResponseDiagnostic>>>>,
    throttle: Throttle,
    circuit: CircuitBreaker,
    reasoning_effort: Option<String>,
    seed: Option<u64>,
}

/// Explicitly enabled, bounded response excerpt. It may contain sensitive model output.
#[derive(Clone, Debug, serde::Serialize)]
pub struct ResponseDiagnostic {
    /// P1 category, or other for unrelated requests.
    pub category: &'static str,
    /// At most 4096 Unicode characters of model response content.
    pub excerpt: String,
    /// The model response exceeded the retained excerpt.
    pub truncated: bool,
}

/// Request scheduling priority for [`Throttle`] inflight queueing.
///
/// When waiters are queued, [`Priority::Critical`] is woken before
/// [`Priority::Normal`], which is woken before [`Priority::Background`].
/// Within the same priority bucket, ordering is strictly FIFO.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Priority {
    /// Main-line turn execution and critical judge calls.
    Critical = 0,
    /// Default priority (preserves FIFO ordering when uncontended).
    #[default]
    Normal = 1,
    /// Background reflection, evolution, or batch tasks.
    Background = 2,
}

impl Priority {
    const fn bucket(self) -> usize {
        match self {
            Self::Critical => 0,
            Self::Normal => 1,
            Self::Background => 2,
        }
    }
}

#[derive(Debug)]
struct PriorityWaiter {
    id: u64,
    granted: std::sync::Arc<AtomicBool>,
    notify: std::sync::Arc<Notify>,
}

#[derive(Debug)]
struct PriorityGateState {
    available: usize,
    next_id: u64,
    waiters: [VecDeque<PriorityWaiter>; 3],
}

#[derive(Debug)]
struct PriorityGate {
    inner: std::sync::Mutex<PriorityGateState>,
}

impl PriorityGate {
    fn new(max_inflight: usize) -> Self {
        Self {
            inner: std::sync::Mutex::new(PriorityGateState {
                available: max_inflight,
                next_id: 0,
                waiters: [VecDeque::new(), VecDeque::new(), VecDeque::new()],
            }),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, PriorityGateState> {
        match self.inner.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    fn release_locked(state: &mut PriorityGateState) {
        for queue in &mut state.waiters {
            if let Some(waiter) = queue.pop_front() {
                waiter.granted.store(true, Ordering::Release);
                waiter.notify.notify_one();
                return;
            }
        }
        state.available = state.available.saturating_add(1);
    }

    fn release_one(&self) {
        let mut state = self.lock();
        Self::release_locked(&mut state);
    }

    async fn acquire(self: &std::sync::Arc<Self>, priority: Priority) -> PriorityPermit {
        let (id, granted, notify) = {
            let mut state = self.lock();
            if state.available > 0 {
                state.available -= 1;
                return PriorityPermit {
                    gate: std::sync::Arc::clone(self),
                };
            }
            let id = state.next_id;
            state.next_id = state.next_id.wrapping_add(1);
            let granted = std::sync::Arc::new(AtomicBool::new(false));
            let notify = std::sync::Arc::new(Notify::new());
            if let Some(queue) = state.waiters.get_mut(priority.bucket()) {
                queue.push_back(PriorityWaiter {
                    id,
                    granted: std::sync::Arc::clone(&granted),
                    notify: std::sync::Arc::clone(&notify),
                });
            }
            (id, granted, notify)
        };
        let mut drop_guard = WaiterDropGuard {
            gate: self,
            priority,
            id,
            granted: std::sync::Arc::clone(&granted),
            armed: true,
        };
        loop {
            let notified = notify.notified();
            if granted.load(Ordering::Acquire) {
                drop_guard.armed = false;
                return PriorityPermit {
                    gate: std::sync::Arc::clone(self),
                };
            }
            notified.await;
        }
    }
}

#[derive(Debug)]
struct PriorityPermit {
    gate: std::sync::Arc<PriorityGate>,
}

impl Drop for PriorityPermit {
    fn drop(&mut self) {
        self.gate.release_one();
    }
}

struct WaiterDropGuard<'a> {
    gate: &'a PriorityGate,
    priority: Priority,
    id: u64,
    granted: std::sync::Arc<AtomicBool>,
    armed: bool,
}

impl Drop for WaiterDropGuard<'_> {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        let mut state = self.gate.lock();
        if self.granted.load(Ordering::Acquire) {
            PriorityGate::release_locked(&mut state);
            return;
        }
        if let Some(queue) = state.waiters.get_mut(self.priority.bucket()) {
            queue.retain(|w| w.id != self.id);
        }
    }
}

#[derive(Clone, Debug)]
struct Throttle {
    inflight_gate: Option<std::sync::Arc<PriorityGate>>,
    request_interval: Option<Duration>,
    token_rate: Option<f64>,
    state: std::sync::Arc<TokioMutex<ThrottleState>>,
}

#[derive(Debug)]
struct ThrottleState {
    next_request_at: tokio::time::Instant,
    tokens: f64,
    tokens_updated_at: tokio::time::Instant,
}

#[derive(Debug)]
struct ThrottlePermit {
    _inflight: Option<PriorityPermit>,
}

/// Drop guard that rolls back a throttle reservation if `acquire()` is cancelled
/// while sleeping outside the mutex.
struct ReservationGuard<'a> {
    state: &'a std::sync::Arc<TokioMutex<ThrottleState>>,
    prev_next_request_at: Option<(tokio::time::Instant, tokio::time::Instant)>,
    reserved_tokens: Option<(f64, f64)>,
    armed: bool,
}

impl Drop for ReservationGuard<'_> {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        let Ok(mut state) = self.state.try_lock() else {
            return;
        };
        if let Some((prev, assigned)) = self.prev_next_request_at
            && state.next_request_at == assigned
        {
            state.next_request_at = prev;
        }
        if let Some((cost, capacity)) = self.reserved_tokens {
            state.tokens = (state.tokens + cost).min(capacity);
        }
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "token bucket rate math accepts IEEE-754 f64 rounding for counts > 2^53"
)]
const fn u64_to_f64(value: u64) -> f64 {
    value as f64
}

impl Throttle {
    fn new(config: crate::client::ThrottleConfig) -> Self {
        let now = tokio::time::Instant::now();
        let inflight_gate = (config.max_inflight_requests > 0)
            .then(|| std::sync::Arc::new(PriorityGate::new(config.max_inflight_requests)));
        let request_interval = (config.max_requests_per_second > 0)
            .then(|| Duration::from_secs_f64(1.0 / f64::from(config.max_requests_per_second)));
        let token_rate = (config.max_estimated_tokens_per_second > 0)
            .then(|| f64::from(config.max_estimated_tokens_per_second));
        let initial_tokens = token_rate.unwrap_or(0.0);
        Self {
            inflight_gate,
            request_interval,
            token_rate,
            state: std::sync::Arc::new(TokioMutex::new(ThrottleState {
                next_request_at: now,
                tokens: initial_tokens,
                tokens_updated_at: now,
            })),
        }
    }

    fn disabled() -> Self {
        Self::new(crate::client::ThrottleConfig::unlimited())
    }

    async fn acquire(&self, estimated_tokens: u64) -> Result<ThrottlePermit, Error> {
        self.acquire_with_priority(estimated_tokens, Priority::Normal)
            .await
    }

    async fn acquire_with_priority(
        &self,
        estimated_tokens: u64,
        priority: Priority,
    ) -> Result<ThrottlePermit, Error> {
        let inflight = match &self.inflight_gate {
            Some(gate) => Some(gate.acquire(priority).await),
            None => None,
        };
        if self.request_interval.is_none() && self.token_rate.is_none() {
            return Ok(ThrottlePermit {
                _inflight: inflight,
            });
        }
        let mut guard = ReservationGuard {
            state: &self.state,
            prev_next_request_at: None,
            reserved_tokens: None,
            armed: true,
        };
        let wait = {
            let mut state = self.state.lock().await;
            let now = tokio::time::Instant::now();
            let mut wait = Duration::ZERO;
            if let Some(interval) = self.request_interval {
                let prev = state.next_request_at;
                if prev > now {
                    wait = wait.max(prev.duration_since(now));
                }
                let assigned = prev.max(now) + interval;
                state.next_request_at = assigned;
                guard.prev_next_request_at = Some((prev, assigned));
            }
            if let Some(rate) = self.token_rate {
                let cost = u64_to_f64(estimated_tokens);
                let capacity = rate.max(cost);
                refill_tokens(&mut state, now, rate, capacity);
                if state.tokens < cost {
                    wait = wait.max(Duration::from_secs_f64((cost - state.tokens) / rate));
                }
                state.tokens -= cost;
                guard.reserved_tokens = Some((cost, capacity));
            }
            wait
        };
        // Release the mutex before sleeping so concurrent callers do not serialize behind us.
        if !wait.is_zero() {
            tokio::time::sleep(wait).await;
        }
        guard.armed = false;
        Ok(ThrottlePermit {
            _inflight: inflight,
        })
    }
}

fn refill_tokens(state: &mut ThrottleState, now: tokio::time::Instant, rate: f64, capacity: f64) {
    let elapsed = now
        .saturating_duration_since(state.tokens_updated_at)
        .as_secs_f64();
    if elapsed > 0.0 {
        state.tokens = (state.tokens + elapsed * rate).min(capacity);
        state.tokens_updated_at = now;
    }
}

fn estimated_chat_tokens(body: &ChatBody) -> u64 {
    let input = body
        .messages
        .iter()
        .map(|message| {
            u64::try_from(message.role.chars().count() + message.content.chars().count() + 4)
                .unwrap_or(u64::MAX)
        })
        .fold(0u64, u64::saturating_add);
    // Generation is uncapped on the wire (ruling 2026-12-19: max_new is not a
    // thing) — the estimate covers input only; tiered KV absorbs output growth.
    input
}

/// Per-generation server-reported usage and completion state; no content is retained.
#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct UsageEvent {
    /// Whether the server provided a usage object.
    pub usage_present: bool,
    /// Server-reported prompt tokens.
    pub prompt_tokens: u32,
    /// Server-reported generated tokens.
    pub completion_tokens: u32,
    /// Whether the stream ended with a done marker.
    pub saw_done: bool,
    /// Whether generation ended at its length limit.
    pub incomplete: bool,
    /// Measured time-to-first-non-empty-content-token in milliseconds (streaming only).
    pub ttft_ms: Option<u64>,
    /// Measured end-to-end request duration in milliseconds.
    pub total_ms: u64,
    /// Number of retries executed before this response (`0` = first attempt).
    pub retries: u32,
    /// Whether JSON truncation salvage produced the accepted payload.
    pub salvaged: bool,
    /// Whether incremental `rep::Guard` aborted this stream.
    pub rep_tripped: bool,
}

/// 兼容面观测端点 `GET /health` 的应答面（§11.7.7 / §6.4 / M8.3.1）。
///
/// 服务端形状是 `{"status":"ok","loaded":true,"model":"<模型 id>","max_context":<int>}`
/// （`03-推理后端与客户端.md:118`-`:121`），客户端**取三个字段**：`loaded`（模型是否
/// 已装入）+ `model`（当前驻留的模型 id）+ `max_context`（服务**实际可达**的上下文
/// 窗口 token 数）；其余字段（`status` 等）靠 serde 的默认行为忽略。
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Health {
    /// 服务端是否已装入模型（控制面写端点同口径：装入完成才为 `true`）。
    #[serde(default)]
    pub loaded: bool,
    /// 当前驻留的模型 id（服务端未给出 ⇒ `None`）。
    #[serde(default)]
    pub model: Option<String>,
    /// 服务实际可达的上下文窗口 token 数（服务端未给出 ⇒ `None`）。
    #[serde(default)]
    pub max_context: Option<u32>,
}

/// 控制面 `POST <control>/vram` 的**应答体**（`refactor-spec-v2/specs/llm_client.md:94`：
/// `transport::Vram` —— `reserve_mib: Option<u64>` 三态 + 服务端显存占用读数；`vram` 是写
/// 端点）。
///
/// 字段口径与推理侧一致（`rewrite/flint_engine/src/server/control.rs:37`-`:41` 的
/// `VramInfo`）：`reserve_mib` = 服务端**当前**的保留量，`requested_reserve_mib` = 本次请求
/// 携带的原值（`null` = 长回到启动时的保留量）。多余键靠 `#[serde(default)]` 忽略。
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Vram {
    /// 服务端当前的显存保留量（`None` = 长回启动时的保留量）。
    #[serde(default)]
    pub reserve_mib: Option<u64>,
    /// 本次请求携带的 `reserve_mib`（`None` = 长回）。
    #[serde(default)]
    pub requested_reserve_mib: Option<u64>,
}

/// 兼容面 `GET /v1/models` 的**应答面**（模型 id 与驻留状态）。
///
/// 字段口径与推理侧一致（推理侧 `rewrite/flint_engine/src/server/openai.rs:356`-`:392` 的
/// `Models` / `ModelEntry` / `ModelStatus` / `ModelMeta`；本模块按单词化纪律落 `Models` /
/// `Entry` / `Status` / `Meta`）：`data` 数组每条给 `id`（模型 id）+ `status.value`（驻留状态：
/// `loaded` / `not_loaded`）+ `meta.n_ctx`（服务**实际可达**的上下文窗口 token 数）。`object` 等多余键忽略。
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Models {
    /// 模型条目（服务端 `data` 数组）。
    #[serde(default)]
    pub data: Vec<Entry>,
}

/// `/v1/models` 的一条模型条目（模型 id + 驻留状态 + 可达窗口）。
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Entry {
    /// 模型 id。
    pub id: String,
    /// 驻留状态。
    pub status: Status,
    /// 元信息（可达上下文窗口）。
    pub meta: Meta,
}

/// 模型驻留状态（`loaded` / `not_loaded`）。
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Status {
    /// 状态值。
    #[serde(default)]
    pub value: String,
}

/// 模型元信息（服务实际可达的上下文窗口 token 数）。
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Meta {
    /// 可达上下文窗口 token 数（缺省 ⇒ 0，不伪造）。
    #[serde(default)]
    pub n_ctx: u64,
}

/// 一条对话消息（请求体拼装件，§6.5）。
#[derive(Clone, Debug, Serialize)]
pub(crate) struct Message {
    /// 角色（`system` / `user` / `assistant`）。
    pub(crate) role: String,
    /// 消息正文。
    pub(crate) content: String,
}

/// 流式请求的 `stream_options`（§6.5）：只在 `stream == true` 时发。
#[derive(Clone, Debug, Serialize)]
pub(crate) struct StreamOptions {
    /// 是否在流末附带 `usage`。
    pub(crate) include_usage: bool,
}

/// 结构化输出的 `response_format`（§6.5）：可选，`None` 时整个键不出现。
#[derive(Clone, Debug, Serialize)]
pub(crate) struct ResponseFormat {
    #[serde(rename = "type")]
    pub(crate) kind: &'static str,
    pub(crate) json_schema: ResponseSchema,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct ResponseSchema {
    pub(crate) name: &'static str,
    /// Raw JSON schema text preserving author key order (so `llguidance` never
    /// alphabetizes `aliases` ahead of `awareness` via `serde_json::Value`'s `BTreeMap`).
    pub(crate) schema: Box<serde_json::value::RawValue>,
}

/// 生成请求体（序列化方向；无 `grammar` / `gbnf` / 任何路径类字段，§6.5）。
#[derive(Clone, Debug, Serialize)]
pub(crate) struct ChatBody {
    /// 模型名（由配置面填入，位点不得各自填）。
    pub(crate) model: String,
    /// 消息列表。
    pub(crate) messages: Vec<Message>,
    /// 采样温度。
    pub(crate) temperature: f64,
    /// 采样 `top_p`（`None` ⇒ **整个键不出现** ⇒ 服务端缺省 0.95）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) top_p: Option<f64>,
    /// 采样 `top_k`（`None` ⇒ **整个键不出现** ⇒ 服务端缺省 20）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) top_k: Option<u32>,
    /// 是否流式（必填字段，不 derive `Default`）。
    pub(crate) stream: bool,
    /// 流式选项（`None` 时整个键不出现）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) stream_options: Option<StreamOptions>,
    /// 结构化输出格式（`None` 时整个键不出现）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) response_format: Option<ResponseFormat>,
    /// 思考档控制（`None` 时整个键不出现 ⇒ 服务端缺省）。
    /// 由 `Client::with_reasoning_effort` 配置；未配置时默认 `"none"`。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) reasoning_effort: Option<String>,
    /// 可选采样种子（`None` 时整个键不出现，保持既有线协议完全兼容）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) seed: Option<u64>,
}

impl ChatBody {
    /// 流式请求体构造器：产物含 `"stream": true` 与 `stream_options`（§6.5 不变量 ①）。
    ///
    /// 采样面：`top_p` / `top_k` 留 `None` ⇒ **整个键不出现** ⇒ 服务端按缺省采样
    /// （`arch-flint.md` **D11**）。
    pub(crate) fn streaming(model: String, messages: Vec<Message>, temperature: f64) -> ChatBody {
        ChatBody {
            model,
            messages,
            temperature,
            top_p: None,
            top_k: None,
            stream: true,
            stream_options: Some(StreamOptions {
                include_usage: true,
            }),
            response_format: None,
            reasoning_effort: Some("none".to_owned()),
            seed: None,
        }
    }

    /// 非流式请求体构造器：产物含 `"stream": false` 且**不含** `stream_options`。
    #[expect(
        dead_code,
        reason = "规格 §6.5 要求两个构造器；非流式出口尚未落地，调用点随后续片引入"
    )]
    pub(crate) fn plain(model: String, messages: Vec<Message>, temperature: f64) -> ChatBody {
        ChatBody {
            model,
            messages,
            temperature,
            top_p: None,
            top_k: None,
            stream: false,
            stream_options: None,
            response_format: None,
            reasoning_effort: Some("none".to_owned()),
            seed: None,
        }
    }
}

/// 单次请求的原始应答容器（`pub(crate)`，出不了 crate；§6.3 / §11.7.1）。
#[derive(Clone, Debug)]
pub(crate) struct RawReply {
    /// 聚合后的文本（流式为增量拼接，非流式为应答正文）。
    pub(crate) text: String,
    /// 实发 token 计数（缺失的槽落 0，不伪造）。
    pub(crate) usage: Usage,
    pub(crate) usage_present: bool,
    /// 是否见到 `[DONE]`（完整性判据，§6.10 纪律 ③）。
    pub(crate) saw_done: bool,
    /// 入站 reasoning 的**字符计数**（三别名全读、按序取首个非空；**只计数不回退**——
    /// reasoning 不进正文、不作内容回退，见 [`REASONING_ALIASES`]）。
    pub(crate) reasoning_chars: u32,
    /// Server terminated generation because of a length limit.
    pub(crate) incomplete: bool,
    /// Measured time-to-first-non-empty-content-token in milliseconds (streaming only).
    pub(crate) ttft_ms: Option<u64>,
    /// Measured end-to-end request duration in milliseconds.
    pub(crate) total_ms: u64,
}

/// 建一次 HTTP 客户端：rustls 后端、禁系统代理、禁重定向、**地址钉定**（§11.7.6 / §6.8）。
///
/// 全仓唯一能构造 `reqwest::Client` 的地方（§1.6 边界 1）。TLS 后端由依赖面
/// 保证（工作区 `reqwest` 是 `default-features = false` + `rustls-tls`，不含
/// `native-tls` / `openssl`）；系统代理用 `no_proxy()` 关掉；重定向用
/// `Policy::none()` 建客户端时一次性关掉（§6.7：不存在「某个调用点忘了设」的
/// 漏口）。
///
/// 0. **主机名闸** [`check_hostname`]（域名主机才走；IP 字面量不过闸）：命中封禁名 ⇒
///    `Err(Error::Config { why: Why::BadHost { reason: Reject::MetadataHost } })`，
///    **不发出任何解析**；
/// 1. 解析 `cfg.host` 的**全部**地址（IP 字面量不解析，直接用本身）；
/// 2. **逐个**过 [`validate_target`]（白名单先判、分类后判）——任一不过即
///    `Err(Error::Config { why: Why::BadHost { .. } })`，请求一次都不发出；
/// 3. 把**已校验**的 `SocketAddr` 经 `ClientBuilder::resolve_to_addrs` 钉进客户端
///    ⇒ 之后的请求不再走第二次未校验的 DNS（DNS rebinding 的两次结果可以不同）。
///
/// 因此 `Config { host: "localhost", allow_hosts: ["10.0.0.0/8"] }` 在**构造期**就被拒
/// （`localhost` 解析出的 `127.0.0.1` / `::1` 都落 `Reject::Loopback`）：白名单不含
/// 目标 ⇒ 拒收，不靠「域名不做解析」蒙混过关。`localhost` 要放行必须同时列
/// `127.0.0.1/32` 与 `::1/128`（§6.8 双栈条）。
///
/// **不**设置 `ClientBuilder::timeout`：该档是「整次请求的总期限」，与「分片
/// 空闲」不是同一件事；90 s 空闲档由 `tokio::time::timeout` 逐次包住 I/O 等待
/// 承担（§6.6 不变量 2）。
///
/// 变量名没声明（`api_key_env` 为 `None`）⇒ **不带** `Authorization` 头。
/// env 读取点的分布不变：`std::env::var` 在 `rewrite/crates/` 下的命中集合恰为
/// `app/src/config.rs` 三处 + `llm_client/src/client.rs` 一处（`03-推理后端与客户端.md:350`）。
pub fn build_http_client(cfg: &Config) -> Result<reqwest::Client, Error> {
    let mut builder = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none());
    // 凭据头：命中即追加（`default_headers` ⇒ 每个请求都带，§6.8 凭据条）。
    if let Some(value) = cfg.credential().map_err(|why| Error::Config { why })? {
        let mut headers = reqwest::header::HeaderMap::new();
        headers.insert(reqwest::header::AUTHORIZATION, value);
        builder = builder.default_headers(headers);
    }
    // IP 字面量主机不经过 DNS ⇒ 无「二次解析」可言：直接过闸、不钉定。
    match cfg.host.parse::<IpAddr>() {
        Ok(ip) => check_ip(cfg, ip).map_err(|why| Error::Config { why })?,
        Err(_) => {
            // 主机名闸（`check_host` 头部，**先于 DNS**）：命中封禁名 ⇒ 构造期即拒，
            // **不发出任何解析**。
            let verified = check_host(cfg).map_err(|why| Error::Config { why })?;
            builder = builder.resolve_to_addrs(&cfg.host, &verified);
        }
    }
    builder.build().map_err(Error::Transport)
}

/// 单个地址过闸：**白名单先判、分类后判**（§6.8），失败 ⇒ `Why::BadHost`。
///
/// IP 字面量主机在构造期走本函数（零分配，热路径的配置成功面即此路径）；域名主机
/// 在 [`check_host`] 里对**每一个**解析出的地址各调一次。
pub(crate) fn check_ip(cfg: &Config, ip: IpAddr) -> Result<(), Why> {
    validate_target(ip, &cfg.allow_hosts).map_err(|reason| Why::BadHost {
        host: cfg.host.clone(),
        reason,
    })
}

/// 域名主机的地址闸：解析 `host` 的**全部**地址、逐个过 [`check_ip`]（§6.8
/// 「解析全部地址 → 逐个 `validate_target`」），返回**已校验**的地址供钉定。
///
/// 双栈主机同时给出 `::1` 与 `127.0.0.1`，一个都不漏——漏一个就等于留一个未校验
/// 的地址可被 `Client` 二次解析用上（DNS rebinding）。
///
/// 解析不出任何地址（DNS 失败 / 主机名不存在 / 解析结果为空）⇒ `Err(Why::BadHost {
/// reason: Reject::DnsFailed })`：**解析失败是独立的硬失败**，**不得**复用
/// `Reject::Unspecified`（后者语义是「解析到了 `0.0.0.0` / `::` 这类未指定地址」——
/// 把两类失败折进同一个变体会让运维读不出「名字根本解析不出」与「解析到了未指定
/// 地址」的区别，`03-推理后端与客户端.md:247`）。语义与「构造期不给出发请求的
/// 机会」一致（登记口径，非绕行）。
pub(crate) fn check_host(cfg: &Config) -> Result<Vec<SocketAddr>, Why> {
    // 主机名闸（与 IP 闸并列的最后防线）**先于 DNS**：命中封禁名 ⇒ 构造期即拒、
    // **不发出任何解析**（`03-推理后端与客户端.md:248`、`:374`）。
    check_hostname(&cfg.host).map_err(|reason| Why::BadHost {
        host: cfg.host.clone(),
        reason,
    })?;
    let addrs: Vec<SocketAddr> = (cfg.host.as_str(), cfg.port)
        .to_socket_addrs()
        .map_err(|_err| Why::BadHost {
            host: cfg.host.clone(),
            reason: Reject::DnsFailed,
        })?
        .collect();
    if addrs.is_empty() {
        return Err(Why::BadHost {
            host: cfg.host.clone(),
            reason: Reject::DnsFailed,
        });
    }
    for addr in &addrs {
        check_ip(cfg, addr.ip())?;
    }
    Ok(addrs)
}

/// 主机名闸（与 IP 闸并列的**最后防线**，§6.8 主机名封禁行）。
///
/// 命中云元数据面 / 容器内网网关别名的主机名 ⇒ `Err(Reject::MetadataHost)`；它在
/// **DNS 解析之前**判 ⇒ 构造期即拒、**不发出任何解析**
/// （`03-推理后端与客户端.md:248`、`:374` 的判据「元数据域名在构造期即拒、不发出
/// 任何解析」）。
///
/// 判据细则（逐字照 §6.8 主机名封禁行）：**大小写不敏感、先剥尾点**。
///
/// **取舍（`localhost` / `*.localhost` 不按名封禁）**：本机推理服务场景以该名解析出
/// 双栈地址，§6.8 双栈条（`03-推理后端与客户端.md:258`）要求 `allow_hosts` 同时列
/// `127.0.0.1/32` 与 `::1/128`——按名封禁会让那条规则成为死条文。环回段能否放行
/// **只**由配置面的**静态白名单**决定（`M8.1.4`：「默认拒绝 localhost / 环回 / 私有 /
/// 链路本地 / 保留段，**唯一放行口**是配置面那条**静态**白名单」）；白名单不含目标
/// ⇒ 环回地址被**地址闸**拒收（`Reject::Loopback`），请求一个都发不出去。
pub fn check_hostname(host: &str) -> Result<(), Reject> {
    // 先剥尾点（`example.internal.` ≡ `example.internal`），再转小写。
    let lowered = host.trim().trim_end_matches('.').to_ascii_lowercase();
    // ① 整名命中：云元数据域名 + 以字面形态给出的元数据地址。
    if METADATA_HOSTS.iter().any(|blocked| lowered == *blocked) {
        return Err(Reject::MetadataHost);
    }
    // ② 尾标签命中：`*.internal` / `*.intranet`（容器 / 内网网关别名；云元数据面
    //    的 `metadata.google.internal` 也落这一档）。只检查末标签，避免误杀
    //    `foo.internal.example.com` 这类子域名。
    if let Some(last_label) = lowered.split('.').next_back()
        && matches!(last_label, "internal" | "intranet")
    {
        return Err(Reject::MetadataHost);
    }
    Ok(())
}

/// 主机名闸的整名封禁名单（字面单一源：§6.8 主机名封禁行的名单只在此处出现一次）。
///
/// 条目：云元数据域名（`metadata.goog`）+ 以字面形态给出的元数据地址
/// （`03-推理后端与客户端.md:248`）。其余条目（`*.internal` / `*.intranet` 一族）
/// 由 [`check_hostname`] 的标签后缀档覆盖，不在本表重复。
const METADATA_HOSTS: [&str; 4] = [
    "metadata.goog",
    "169.254.169.254",
    "fd00:ec2::254",
    "100.100.100.200",
];

/// A contiguous source range measured by the inference tokenizer.
#[derive(Clone, Debug, Deserialize)]
pub struct TokenChunk {
    /// Inclusive Unicode scalar offset.
    pub start: usize,
    /// Exclusive Unicode scalar offset.
    pub end: usize,
    /// Token count for this source range.
    pub tokens: usize,
}

#[derive(Deserialize)]
struct TokenSplitResponse {
    chunks: Vec<TokenChunk>,
}

impl Transport {
    pub(crate) async fn count_text(&self, model: &str, text: &str) -> Result<usize, Error> {
        let url = self.join("/v1/tokenize/text-count")?;
        let body = serde_json::json!({"model": model, "text": text});
        let (status, payload) = self
            .post(url, &body, Duration::from_secs(self.cfg.timeout_s))
            .await?;
        let value: serde_json::Value = decode_json(&payload).ok_or_else(|| Error::BadStatus {
            status,
            body_head: body_head(&payload),
        })?;
        value
            .get("tokens")
            .and_then(|v| v.as_u64())
            .and_then(|v| usize::try_from(v).ok())
            .ok_or_else(|| Error::BadStatus {
                status,
                body_head: "invalid text token count".into(),
            })
    }
    /// Count the rendered prompt using the inference worker's tokenizer.
    pub(crate) async fn count_chat(&self, body: &ChatBody) -> Result<usize, Error> {
        let url = self.join("/v1/tokenize/count")?;
        let body = serde_json::to_value(body).map_err(|_| Error::BadStatus {
            status: 0,
            body_head: "invalid count request".into(),
        })?;
        let (status, payload) = self
            .post(url, &body, Duration::from_secs(self.cfg.timeout_s))
            .await?;
        let value: serde_json::Value = decode_json(&payload).ok_or_else(|| Error::BadStatus {
            status,
            body_head: body_head(&payload),
        })?;
        value
            .get("prompt_tokens")
            .and_then(|v| v.as_u64())
            .and_then(|v| usize::try_from(v).ok())
            .ok_or_else(|| Error::BadStatus {
                status,
                body_head: "invalid token count".into(),
            })
    }

    /// Split text into contiguous Unicode scalar ranges bounded by model tokens.
    pub async fn split_tokens(
        &self,
        model: &str,
        text: &str,
        max_tokens: usize,
    ) -> Result<Vec<TokenChunk>, Error> {
        let url = self.join("/v1/tokenize/split")?;
        let body = serde_json::json!({"model": model, "text": text, "max_tokens": max_tokens});
        let (status, payload) = self
            .post(url, &body, Duration::from_secs(self.cfg.timeout_s))
            .await?;
        let response: TokenSplitResponse =
            decode_json(&payload).ok_or_else(|| Error::BadStatus {
                status,
                body_head: body_head(&payload),
            })?;
        let mut next = 0;
        let text_len = text.chars().count();
        for chunk in &response.chunks {
            if chunk.start != next
                || chunk.end <= chunk.start
                || chunk.tokens > max_tokens
                || chunk.end > text_len
            {
                return Err(Error::BadStatus {
                    status,
                    body_head: "invalid token split".into(),
                });
            }
            next = chunk.end;
        }
        if next != text_len {
            return Err(Error::BadStatus {
                status,
                body_head: "incomplete token split".into(),
            });
        }
        Ok(response.chunks)
    }
    /// 装配传输对象：`Client` 由调用方在构造期建一次并按 `&` 传入（§11.7.6）。
    ///
    /// 构造期做三道闸：协议闸（[`check_scheme`]，只 `http` / `https`）、主机闸
    /// （[`check_host`] / [`check_ip`]：解析 `host` 的**全部**地址后逐个走 [`validate_target`]，
    /// 白名单先判、分类后判，§6.8）与端口闸（`Config::validate` 已判零端口）。
    ///
    /// 地址**钉定**在 [`build_http_client`]（建客户端时才能 `resolve_to_addrs`）；
    /// 本构造器拿的是已建好的 `&reqwest::Client`，故只复跑校验、不重复钉定。因此
    /// `Transport::new` 只有在客户端由同一份配置经 [`build_http_client`] 建出时才与
    /// 钉定口径一致——这是唯一装配点（`Client::new`）的实际做法。
    pub fn new(client: &reqwest::Client, cfg: Config) -> Result<Transport, Error> {
        let base = base_url(&cfg)?;
        check_scheme(&base).map_err(|_reject| Error::Config {
            why: Why::BadScheme {
                scheme: cfg.scheme.clone(),
            },
        })?;
        // 主机闸：解析全部地址 → 逐个 validate_target（域名主机也在此校验，不再是
        // 「只对 IP 字面量生效」的构造期粗闸）。
        match cfg.host.parse::<IpAddr>() {
            Ok(ip) => check_ip(&cfg, ip).map_err(|why| Error::Config { why })?,
            Err(_) => {
                // 主机名闸在 `check_host` 头部（先于 DNS）：命中封禁名 ⇒ 构造期即拒。
                check_host(&cfg).map_err(|why| Error::Config { why })?;
            }
        }
        Ok(Transport {
            client: client.clone(),
            base,
            cfg,
            usage_events: std::sync::Arc::new(std::sync::Mutex::new(None)),
            response_diagnostics: std::sync::Arc::new(std::sync::Mutex::new(None)),
            throttle: Throttle::disabled(),
            circuit: CircuitBreaker::disabled(),
            reasoning_effort: Some("none".to_owned()),
            seed: None,
        })
    }

    /// 供 [`crate::client::Client::new`] 复用已经完成 DNS 解析与地址钉定的客户端，
    /// 避免在构造期重复做阻塞 DNS 查询。
    pub(crate) fn new_verified(client: &reqwest::Client, cfg: Config) -> Result<Transport, Error> {
        let base = base_url(&cfg)?;
        check_scheme(&base).map_err(|_reject| Error::Config {
            why: Why::BadScheme {
                scheme: cfg.scheme.clone(),
            },
        })?;
        Ok(Transport {
            client: client.clone(),
            base,
            cfg,
            usage_events: std::sync::Arc::new(std::sync::Mutex::new(None)),
            response_diagnostics: std::sync::Arc::new(std::sync::Mutex::new(None)),
            throttle: Throttle::disabled(),
            circuit: CircuitBreaker::disabled(),
            reasoning_effort: Some("none".to_owned()),
            seed: None,
        })
    }

    pub(crate) fn set_throttle(&mut self, config: crate::client::ThrottleConfig) {
        self.throttle = Throttle::new(config);
    }

    pub(crate) fn set_circuit_breaker(&mut self, config: CircuitConfig) {
        self.circuit = CircuitBreaker::new(config);
    }

    pub(crate) fn circuit_state(&self) -> CircuitState {
        self.circuit.state()
    }

    pub(crate) fn set_reasoning_effort(&mut self, effort: Option<String>) {
        self.reasoning_effort = effort.filter(|value| !value.trim().is_empty());
    }

    pub(crate) fn reasoning_effort(&self) -> Option<&str> {
        self.reasoning_effort.as_deref()
    }

    pub(crate) fn set_seed(&mut self, seed: Option<u64>) {
        self.seed = seed;
    }

    pub(crate) fn seed(&self) -> Option<u64> {
        self.seed
    }

    /// Configured request timeout in seconds.
    pub(crate) fn timeout_s(&self) -> u64 {
        self.cfg.timeout_s
    }

    /// 启动探活（`GET /health`，§11.7.7）。
    ///
    /// 预算用 [`PROBE_BUDGET`]（探针不吃生成档的预算，§6.6 不变量 3）。启动期的
    /// **就绪预算**（拉起推理进程到 `/health` 首次应答）是另一档，落在进程编排侧
    /// （`kernel::schema::tuning::LLM_CLIENT_READY_BUDGET_S`），与本方法的运行期探针
    /// 预算不是同一个数。
    pub async fn health(&self) -> Result<Health, Error> {
        let url = self.join(Route::Health.path())?;
        let (status, body) = self.get(url, PROBE_BUDGET).await?;
        decode_json(&body).ok_or_else(|| Error::BadStatus {
            status,
            body_head: body_head(&body),
        })
    }

    /// 兼容面：模型列表（`GET /v1/models`）。
    ///
    /// 只读观测面 ⇒ 预算取 [`PROBE_BUDGET`]（与 `/health` 同档，探针不吃生成档的预算）。
    /// 应答面是 [`Models`]（模型 id + 驻留状态 + 可达窗口）。
    ///
    /// 本模块**不重试**（`03-推理后端与客户端.md` §6.10）：失败原样上抛。
    pub async fn models(&self) -> Result<Models, Error> {
        let url = self.join(MODELS_PATH)?;
        let (status, body) = self.get(url, PROBE_BUDGET).await?;
        decode_json(&body).ok_or_else(|| Error::BadStatus {
            status,
            body_head: body_head(&body),
        })
    }

    /// 控制面：装入 / 重配驻留（`POST <control>/models/load`）。
    ///
    /// 请求体：`{"model": "<id>", "context_length": <可选>}`（推理侧
    /// `rewrite/flint_engine/src/server/control.rs:66`-`:83` 的 `LoadRequest`：`model` 必填、
    /// `context_length` 可选）。`context_length` 为 `None` ⇒ 发 `null`，服务端按「未给」
    /// 处理（不覆盖既有可达窗口）。
    ///
    /// 本模块**不重试**（§6.10）：失败原样上抛。
    pub async fn model_load(
        &self,
        model: &str,
        context_length: Option<u64>,
    ) -> Result<Health, Error> {
        let url = self.join(Route::ModelLoad.path())?;
        let body = serde_json::json!({ "model": model, "context_length": context_length });
        let budget = Duration::from_secs(self.cfg.timeout_s);
        let (status, payload) = self.post(url, &body, budget).await?;
        decode_json(&payload).ok_or_else(|| Error::BadStatus {
            status,
            body_head: body_head(&payload),
        })
    }

    /// 控制面：卸载模型实例（`POST <control>/models/unload`）。
    ///
    /// 请求体：`{"instance_id": "<id>"}`（推理侧 `rewrite/flint_engine/src/server/
    /// control.rs:97`-`:115` 的 `UnloadRequest`：`instance_id` 必填）。
    ///
    /// 本模块**不重试**（`rewrite/RUST-FEATURES.md:99` 的 §6.10 条）：失败原样上抛。
    pub async fn model_unload(&self, instance_id: &str) -> Result<Health, Error> {
        let url = self.join(Route::ModelUnload.path())?;
        let body = serde_json::json!({ "instance_id": instance_id });
        let (status, payload) = self
            .post(url, &body, Duration::from_secs(UNLOAD_BUDGET))
            .await?;
        decode_json(&payload).ok_or_else(|| Error::BadStatus {
            status,
            body_head: body_head(&payload),
        })
    }

    /// 控制面：调整显存保留量（`POST <control>/vram`）。
    ///
    /// 实参 `None` = **长回**（回启动时的保留量）；采样用 `None`（只观测，不改保留量）。
    /// 等待上限取配置面的 `timeout_s`（写端点不吃探针档的预算）。
    ///
    /// 本模块**不重试**（`rewrite/RUST-FEATURES.md:99` 的 §6.10 条）：失败原样上抛。
    pub async fn vram_reserve(&self, reserve_mib: Option<u64>) -> Result<Vram, Error> {
        let url = self.join(Route::Vram.path())?;
        let body = serde_json::json!({ "reserve_mib": reserve_mib });
        let budget = Duration::from_secs(self.cfg.timeout_s);
        let (status, payload) = self.post(url, &body, budget).await?;
        decode_json(&payload).ok_or_else(|| Error::BadStatus {
            status,
            body_head: body_head(&payload),
        })
    }

    /// 生成面（`POST /v1/chat/completions`）——**唯一生成端点**（§6.4）。
    ///
    /// 与 [`Route`] 不交叉：观测端点归 `Route`，生成面是独立方法。`timeout`
    /// 是本次调用的总预算（§6.6 的「显式」一档）；首字前用总预算、首字后另加
    /// [`IDLE_TIMEOUT`] 的分片空闲档，两段预算的切换点是「首个非空
    /// `delta.content`」。
    ///
    /// 本模块**不重试**：失败原样上抛（§6.10）。
    pub(crate) async fn chat_completions(
        &self,
        body: &ChatBody,
        timeout: Duration,
    ) -> Result<RawReply, Error> {
        self.circuit.check()?;
        let mut probe_guard = self.circuit.acquire_probe_guard();
        let result = self.chat_completions_inner(body, timeout).await;
        match &result {
            Ok(_) => {
                probe_guard.armed = false;
                self.circuit.record_success();
            }
            Err(err) => {
                probe_guard.armed = false;
                if should_trip_circuit(err) {
                    self.circuit.record_failure();
                }
            }
        }
        result
    }

    async fn chat_completions_inner(
        &self,
        body: &ChatBody,
        timeout: Duration,
    ) -> Result<RawReply, Error> {
        let acquire_started = tokio::time::Instant::now();
        let acquisition = self.throttle.acquire(estimated_chat_tokens(body));
        let _permit = tokio::time::timeout(timeout, acquisition)
            .await
            .map_err(|_elapsed| Error::QueueBudget {
                waited_ms: millis(timeout),
            })??;
        let waited = acquire_started.elapsed();
        let timeout = timeout.saturating_sub(waited);
        if timeout.is_zero() {
            return Err(Error::QueueBudget {
                waited_ms: millis(waited),
            });
        }
        let url = self.join(CHAT_PATH)?;
        let started = tokio::time::Instant::now();
        // `RequestBuilder::json` 不返回 `Result`：序列化失败在 `.send()` 处表现为
        // `reqwest::Error`（`Error::Transport`）。
        let request = self.client.post(url).json(body);
        let response = tokio::time::timeout(timeout, request.send())
            .await
            .map_err(|_elapsed| Error::QueueBudget {
                waited_ms: millis(timeout),
            })?
            .map_err(Error::Transport)?;
        let status = response.status().as_u16();
        let retry_after_s = retry_after_s(&response);
        let remaining = timeout.saturating_sub(started.elapsed());
        if !(200..300).contains(&status) {
            // 错误体也要包 I/O 预算与字节上限（§6.6 不变量 1）。
            let payload = read_limited_bytes(response, remaining, MAX_BODY_BYTES).await?;
            return Err(map_status(status, retry_after_s, &payload));
        }
        if body.stream {
            let chunks = response
                .bytes_stream()
                .map(|item| item.map(|bytes| bytes.to_vec()).map_err(Error::Transport));
            let outcome =
                read_sse_inner(chunks, remaining, IDLE_TIMEOUT, MAX_BODY_BYTES, started).await?;
            let reply = aggregate_parsed(outcome.chunks, outcome.ttft_ms, outcome.total_ms);
            tracing::debug!(
                saw_done = reply.saw_done,
                chars = reply.text.chars().count(),
                reasoning_chars = reply.reasoning_chars,
                ttft_ms = ?reply.ttft_ms,
                total_ms = reply.total_ms,
                "流式生成完成"
            );
            Ok(reply)
        } else {
            let payload = read_limited_bytes(response, remaining, MAX_BODY_BYTES).await?;
            let total_ms = millis(started.elapsed());
            let usage = usage_of_body(&payload);
            let raw = String::from_utf8_lossy(&payload).into_owned();
            let reasoning_chars = reasoning_chars_of_message(&raw);
            let incomplete = finish_reason_is_length(raw.as_bytes());
            let Some(text) = content_of(&raw) else {
                return Err(Error::BadStatus {
                    status,
                    body_head: body_head(&payload),
                });
            };
            let reply = RawReply {
                text,
                usage,
                usage_present: usage_of_payload(&payload).is_some(),
                saw_done: true,
                reasoning_chars,
                incomplete,
                ttft_ms: None,
                total_ms,
            };
            tracing::debug!(
                saw_done = reply.saw_done,
                chars = reply.text.chars().count(),
                reasoning_chars = reply.reasoning_chars,
                total_ms = reply.total_ms,
                "非流式生成完成"
            );
            Ok(reply)
        }
    }

    /// 基址 + 端点路径（§6.4：路径一律经 `base.join(..)`，不拼字符串）。
    fn join(&self, path: &str) -> Result<reqwest::Url, Error> {
        self.base.join(path).map_err(|_err| Error::Config {
            why: Why::BadScheme {
                scheme: self.cfg.scheme.clone(),
            },
        })
    }

    /// `GET` + 预算 + 状态码映射。
    async fn get(&self, url: reqwest::Url, budget: Duration) -> Result<(u16, Vec<u8>), Error> {
        let request = self.client.get(url);
        let response = tokio::time::timeout(budget, request.send())
            .await
            .map_err(|_elapsed| Error::QueueBudget {
                waited_ms: millis(budget),
            })?
            .map_err(Error::Transport)?;
        self.read_body(response, budget).await
    }

    /// `POST` + JSON 请求体 + 预算 + 状态码映射（控制面写端点专用）。
    async fn post(
        &self,
        url: reqwest::Url,
        body: &serde_json::Value,
        budget: Duration,
    ) -> Result<(u16, Vec<u8>), Error> {
        let request = self.client.post(url).json(body);
        let response = tokio::time::timeout(budget, request.send())
            .await
            .map_err(|_elapsed| Error::QueueBudget {
                waited_ms: millis(budget),
            })?
            .map_err(Error::Transport)?;
        self.read_body(response, budget).await
    }

    /// 读应答体并做状态码映射（`2xx` ⇒ 原样上抛，其余 ⇒ [`map_status`]）。
    async fn read_body(
        &self,
        response: reqwest::Response,
        budget: Duration,
    ) -> Result<(u16, Vec<u8>), Error> {
        let status = response.status().as_u16();
        let retry_after_s = retry_after_s(&response);
        let body = read_limited_bytes(response, budget, MAX_BODY_BYTES).await?;
        if !(200..300).contains(&status) {
            return Err(map_status(status, retry_after_s, &body));
        }
        Ok((status, body))
    }
}

/// 增量读取 HTTP 应答体，强制 `budget` 与 `limit` 字节上限。
async fn read_limited_bytes(
    response: reqwest::Response,
    budget: Duration,
    limit: usize,
) -> Result<Vec<u8>, Error> {
    let limit_u64 = u64::try_from(limit).unwrap_or(u64::MAX);
    if let Some(len) = response.content_length()
        && len > limit_u64
    {
        return Err(Error::BodyTooLarge { limit: limit_u64 });
    }
    let deadline = tokio::time::Instant::now() + budget;
    let mut stream = response.bytes_stream();
    let mut out = Vec::new();
    while let Some(item) = tokio::time::timeout_at(deadline, stream.next())
        .await
        .map_err(|_elapsed| Error::QueueBudget {
            waited_ms: millis(budget),
        })?
    {
        let chunk = item.map_err(Error::Transport)?;
        let next_len = out.len().saturating_add(chunk.len());
        if next_len > limit {
            return Err(Error::BodyTooLarge { limit: limit_u64 });
        }
        out.extend_from_slice(&chunk);
    }
    Ok(out)
}

/// 从应答头取 `Retry-After` 的秒数（delta-seconds 形态）。
///
/// 只认 delta-seconds（`Retry-After: 7`）；HTTP-date 形态**不解析** ⇒ `None`
/// （本项目的推理服务回的是 delta-seconds；日期形态需要「当前时刻」基准，传输层
/// 不读墙钟，见 §6.6 不变量 5 的单调钟收敛口径）。
fn retry_after_s(response: &reqwest::Response) -> Option<u64> {
    response
        .headers()
        .get(reqwest::header::RETRY_AFTER)
        .and_then(|value| value.to_str().ok())
        .and_then(|text| text.trim().parse::<u64>().ok())
}

/// SSE 流的读取面：逐块喂入、按 `\n` 切行、按两段预算切档（§6.10）。
///
/// 四条纪律的落点：
///
/// ① **按 `\n` 切行、不按块切**：行缓冲累积字节，一行可跨两块、一块可含多行；
///    坏块（JSON 坏）跳过不中断流（纪律 ④）。
/// ② **`data:` 前缀在字节层判定**：`strip_prefix(b"data:")` + `trim_ascii()`，
///    不先转 `String`。
/// ③ **`[DONE]` 是完整性判据**：未见 `[DONE]` 就收流 ⇒ `Err(Error::Incomplete
///    { got })`，`got` 携带已收字节数。
/// ④ **两段预算**：切换点是「首个非空 `delta.content`」——之前用 `queue` 档
///    （超时 ⇒ `QueueBudget`），之后用 `idle` 档（超时 ⇒ `StreamIdle`）。
///
/// 公开理由：§4.1 的 `--test sse_stream` 验收要求从**集成测试**断言这四条纪律，
/// 而请求体拼装四件按 §11.7.1 必须是 `pub(crate)` ⇒ 集成测试无法经
/// `chat_completions` 触达流式读取。本函数只吃字节（`Vec<u8>`）与公开错误变体，
/// 不暴露任何请求体件；与 notes 第 6 条同族（内部面写 `pub`、不进 crate 根的
/// 12 名再导出清单）。
/// 单次解析后的 SSE 数据载荷（避免在 `read_sse` 与 `aggregate` 间重复 JSON 解析）。
struct ParsedChunk {
    delta: Option<String>,
    reasoning_chars: u32,
    usage: Option<Usage>,
    finish_reason_length: bool,
}

fn parse_sse_chunk(payload: &[u8]) -> Result<Option<ParsedChunk>, Error> {
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(payload) else {
        return Ok(None);
    };
    if let Some(error_val) = value.get("error") {
        if let Some(error) = error_val.as_object() {
            let field = |key: &str| {
                error
                    .get(key)
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or_default()
                    .to_owned()
            };
            return Err(Error::StreamError {
                code: field("code"),
                kind: field("type"),
                message: field("message"),
            });
        }
        if let Some(message) = error_val.as_str() {
            return Err(Error::StreamError {
                code: "stream_error".to_owned(),
                kind: "stream_error".to_owned(),
                message: message.to_owned(),
            });
        }
    }
    let choice0 = value.get("choices").and_then(|choices| choices.get(0));
    let finish_reason_length = choice0
        .and_then(|choice| choice.get("finish_reason"))
        .and_then(serde_json::Value::as_str)
        == Some("length");
    let delta_obj = choice0.and_then(|choice| choice.get("delta"));
    let delta = delta_obj
        .and_then(|d| d.get("content"))
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned);
    let reasoning_chars = delta_obj.and_then(reasoning_in).map_or(0, char_count);
    let usage = value.get("usage").map(|u| Usage {
        prompt_tokens: count_of(u.get("prompt_tokens")),
        completion_tokens: count_of(u.get("completion_tokens")),
        total_tokens: count_of(u.get("total_tokens")),
    });
    Ok(Some(ParsedChunk {
        delta,
        reasoning_chars,
        usage,
        finish_reason_length,
    }))
}

struct SseOutcome {
    payloads: Vec<Vec<u8>>,
    chunks: Vec<ParsedChunk>,
    ttft_ms: Option<u64>,
    total_ms: u64,
}

async fn read_sse_inner<S>(
    stream: S,
    queue: Duration,
    idle: Duration,
    max_bytes: usize,
    started: tokio::time::Instant,
) -> Result<SseOutcome, Error>
where
    S: Stream<Item = Result<Vec<u8>, Error>>,
{
    let limit_u64 = u64::try_from(max_bytes).unwrap_or(u64::MAX);
    let mut sse = Sse::new();
    let mut stream = std::pin::pin!(stream);
    let mut payloads: Vec<Vec<u8>> = Vec::new();
    let mut parsed_chunks: Vec<ParsedChunk> = Vec::new();
    let mut content_seen = false;
    let mut ttft_ms: Option<u64> = None;
    let mut content_acc = String::new();
    let mut rep_guard = crate::rep::Guard::new(None);
    // 绝对排队截止时间：空增量/保活评论不得重置首字前的排队预算。
    let queue_deadline = tokio::time::Instant::now() + queue;
    loop {
        let item = if content_seen {
            tokio::time::timeout(idle, stream.next()).await
        } else {
            tokio::time::timeout_at(queue_deadline, stream.next()).await
        };
        let Ok(item) = item else {
            return Err(if content_seen {
                Error::StreamIdle {
                    idle_ms: millis(idle),
                }
            } else {
                Error::QueueBudget {
                    waited_ms: millis(queue),
                }
            });
        };
        let Some(item) = item else {
            break;
        };
        let chunk = item?;
        if sse
            .got
            .saturating_add(u64::try_from(chunk.len()).unwrap_or(u64::MAX))
            > limit_u64
        {
            return Err(Error::BodyTooLarge { limit: limit_u64 });
        }
        let emitted = sse.push(&chunk);
        handle_sse_payloads(
            emitted,
            &mut payloads,
            &mut parsed_chunks,
            &mut content_seen,
            &mut ttft_ms,
            started,
            &mut content_acc,
            &mut rep_guard,
        )?;
        if sse.saw_done {
            break;
        }
    }
    let trailing = sse.finish_trailing()?;
    handle_sse_payloads(
        trailing,
        &mut payloads,
        &mut parsed_chunks,
        &mut content_seen,
        &mut ttft_ms,
        started,
        &mut content_acc,
        &mut rep_guard,
    )?;
    sse.ensure_done()?;
    Ok(SseOutcome {
        payloads,
        chunks: parsed_chunks,
        ttft_ms,
        total_ms: millis(started.elapsed()),
    })
}

#[expect(
    clippy::too_many_arguments,
    reason = "SSE frame accumulator keeps timing, parsed chunks, and repetition guard together"
)]
fn handle_sse_payloads(
    emitted: Vec<Vec<u8>>,
    payloads: &mut Vec<Vec<u8>>,
    parsed_chunks: &mut Vec<ParsedChunk>,
    content_seen: &mut bool,
    ttft_ms: &mut Option<u64>,
    started: tokio::time::Instant,
    content_acc: &mut String,
    rep_guard: &mut crate::rep::Guard,
) -> Result<(), Error> {
    for payload in emitted {
        if let Some(parsed) = parse_sse_chunk(&payload)? {
            if let Some(delta) = parsed.delta.as_deref()
                && !delta.is_empty()
            {
                if !*content_seen {
                    *content_seen = true;
                    *ttft_ms = Some(millis(started.elapsed()));
                }
                content_acc.push_str(delta);
                if let Some(window) = rep_guard.check(content_acc) {
                    return Err(Error::StreamError {
                        code: "repetition_loop".to_owned(),
                        kind: "client_abort".to_owned(),
                        message: format!("repetition loop detected in response tail: {window}"),
                    });
                }
            }
            parsed_chunks.push(parsed);
        }
        payloads.push(payload);
    }
    Ok(())
}

/// 读取 SSE 字节流，返回按 `\n` 切出且已剥 `data:` 前缀的数据载荷列表。
///
/// 执行四条纪律：跨块切行、`data:` 字节层判定、`[DONE]` 完整性核验（兼容 EOF 无换行）、
/// 以及绝对 `queue_deadline` + 首字后 `idle` 两段预算，并强制 [`MAX_BODY_BYTES`] 与
/// 增量复读熔断。
pub async fn read_sse<S>(stream: S, queue: Duration, idle: Duration) -> Result<Vec<Vec<u8>>, Error>
where
    S: Stream<Item = Result<Vec<u8>, Error>>,
{
    Ok(read_sse_inner(
        stream,
        queue,
        idle,
        MAX_BODY_BYTES,
        tokio::time::Instant::now(),
    )
    .await?
    .payloads)
}

/// SSE 行缓冲（§6.10 纪律 ①②③）。
///
/// 累积字节 + 只扫描新增区段的游标 + 每批 `drain(..consumed)`（纪律 ①）。
struct Sse {
    /// 未消费的字节（行首的半行 + 尚未扫描的新字节）。
    buf: Vec<u8>,
    /// 扫描游标：`buf` 中已扫描过的位置（其前无未处理的换行）。
    scan: usize,
    /// 已收字节数（`Incomplete { got }` 的载荷）。
    got: u64,
    /// 是否见到 `[DONE]`（完整性判据，纪律 ③）。
    saw_done: bool,
}

impl Sse {
    /// 空缓冲。
    fn new() -> Sse {
        Sse {
            buf: Vec::new(),
            scan: 0,
            got: 0,
            saw_done: false,
        }
    }

    /// 喂入一块字节，返回本次完成的 SSE 载荷（已剥 `data:` 前缀）。
    fn push(&mut self, chunk: &[u8]) -> Vec<Vec<u8>> {
        self.got = self
            .got
            .saturating_add(u64::try_from(chunk.len()).unwrap_or(u64::MAX));
        self.buf.extend_from_slice(chunk);
        let mut payloads: Vec<Vec<u8>> = Vec::new();
        let mut line_start = 0usize;
        let mut pos = self.scan;
        while pos < self.buf.len() {
            let Some(offset) = self.buf[pos..].iter().position(|byte| *byte == b'\n') else {
                break;
            };
            let end = pos + offset;
            // 先取出行判定结果（owned），再改本结构的其它字段：不把 `self.buf` 的
            // 借用带进 match 臂。
            let line = sse_payload(&self.buf[line_start..end]);
            match line {
                Line::Data(payload) => payloads.push(payload),
                Line::Done => {
                    self.saw_done = true;
                    line_start = end + 1;
                    break;
                }
                Line::Skip => {}
            }
            line_start = end + 1;
            pos = line_start;
        }
        if line_start > 0 {
            self.buf.drain(..line_start);
        }
        self.scan = self.buf.len();
        payloads
    }

    /// 流末冲刷未以 `\n` 结尾的残留行（兼容 EOF 紧跟 `data: [DONE]` 无换行）。
    fn finish_trailing(&mut self) -> Result<Vec<Vec<u8>>, Error> {
        if self.saw_done || self.buf.is_empty() {
            return Ok(Vec::new());
        }
        let line = sse_payload(&self.buf);
        self.buf.clear();
        self.scan = 0;
        match line {
            Line::Data(payload) => Ok(vec![payload]),
            Line::Done => {
                self.saw_done = true;
                Ok(Vec::new())
            }
            Line::Skip => Ok(Vec::new()),
        }
    }

    /// 收流结束：未见 `[DONE]` ⇒ `Err(Error::Incomplete { got })`（纪律 ③）。
    fn ensure_done(self) -> Result<(), Error> {
        if self.saw_done {
            Ok(())
        } else {
            Err(Error::Incomplete { got: self.got })
        }
    }
}

/// 一条 SSE 行的判定结果：数据 / 完整性标记 / 跳过，三变体可判别。
enum Line {
    /// 一条数据载荷（已剥 `data:` 前缀）。
    Data(Vec<u8>),
    /// 完整性标记 `[DONE]`。
    Done,
    /// 非数据行（空行、注释行、`event:` 行等）。
    Skip,
}

/// SSE 行的字节层判定：只认 `data:` 前缀；`[DONE]` 另作完整性判据（纪律 ②③）。
fn sse_payload(line: &[u8]) -> Line {
    let line = match line.strip_suffix(b"\r") {
        Some(trimmed) => trimmed,
        None => line,
    };
    let Some(rest) = line.strip_prefix(b"data:") else {
        return Line::Skip;
    };
    let payload = rest.trim_ascii();
    if payload.is_empty() {
        return Line::Skip;
    }
    if payload == b"[DONE]".as_slice() {
        return Line::Done;
    }
    Line::Data(payload.to_vec())
}

/// 状态码 → 错误变体的穷举映射（§11.7.8 / §6.9 / `M8.1.3`）。
///
/// `502` 也走 `BadStatus`：本函数**不**把 `502` 变别的变体，由 `jsonsafe::chat_json`
/// 依 `status == 502` 包成 `Reply::failed`（`Ok` 而非 `Err`，§11.7.10）。
///
/// **503 单列的取舍**：`03-推理后端与客户端.md` §6.9 的表把 `503` 同时列在「其余非
/// 2xx ⇒ `BadStatus`」行与「503 + `Retry-After` ⇒ `BadStatusRetry`」行（同一节两行
/// 打架）。本实现按**行内判据**取后者：「503 带 `Retry-After: 7` ⇒ 变体携带
/// `retry_after_s = Some(7)`」「503 无头 ⇒ `None`」⇒ 503 一律落 `BadStatusRetry`，
/// 无头时 `retry_after_s` 为 `None`（`03-推理后端与客户端.md:285`）。丢掉这个头 =
/// 丢掉「等多久再发」的唯一机器可读信号。
pub fn map_status(status: u16, retry_after_s: Option<u64>, body: &[u8]) -> Error {
    match (status, retry_after_s) {
        (401, _) => Error::Unauthorized(body_head(body)),
        (404, _) => Error::UnknownModel(body_head(body)),
        // 429 / 503：服务端限流或队列忙（带头时携带秒数，无头时为 `None`）。
        (429 | 503, _) => Error::BadStatusRetry {
            status,
            retry_after_s,
            body_head: body_head(body),
        },
        // 409 细化：带 `Retry-After` ⇒ `BadStatusRetry`（信号不丢）；不带 ⇒ 落 `_` 臂。
        (409, Some(secs)) => Error::BadStatusRetry {
            status,
            retry_after_s: Some(secs),
            body_head: body_head(body),
        },
        _ => Error::BadStatus {
            status,
            body_head: body_head(body),
        },
    }
}

/// 协议白名单：只允许 `http` / `https`；其余 ⇒ `Reject::NotHttp`（§11.7.4）。
///
/// `Url::parse` 对 `file://` / `ftp://` / `unix://` 都解析成功，故 scheme 闸必须
/// 独立存在（§6.8）。
pub fn check_scheme(url: &reqwest::Url) -> Result<(), Reject> {
    match url.scheme() {
        "http" | "https" => Ok(()),
        _ => Err(Reject::NotHttp),
    }
}

/// 地址分类（§6.8）。
///
/// 拒绝环回 / 私有 / 链路本地 / 保留 / 未指定 / 组播；IPv4-mapped v6 先归一到
/// IPv4 再判（`::ffff:127.0.0.1` 的 `is_loopback()` 为 false，只判 v6 谓词会漏掉
/// 一个环回地址，§6.8）。
pub fn classify(ip: IpAddr) -> Result<(), Reject> {
    let ip = canonical(ip);
    match ip {
        IpAddr::V4(v4) => {
            if v4.is_loopback() {
                return Err(Reject::Loopback);
            }
            if v4.is_private() {
                return Err(Reject::Private);
            }
            if v4.is_link_local() {
                return Err(Reject::LinkLocal);
            }
            if v4.is_unspecified() {
                return Err(Reject::Unspecified);
            }
            if v4.is_multicast() {
                return Err(Reject::Multicast);
            }
            if v4_reserved(v4) {
                return Err(Reject::Reserved);
            }
            Ok(())
        }
        IpAddr::V6(v6) => {
            if v6.is_loopback() {
                return Err(Reject::Loopback);
            }
            if v6.is_unique_local() {
                return Err(Reject::Private);
            }
            if v6.is_unicast_link_local() {
                return Err(Reject::LinkLocal);
            }
            if v6.is_unspecified() {
                return Err(Reject::Unspecified);
            }
            if v6.is_multicast() {
                return Err(Reject::Multicast);
            }
            Ok(())
        }
    }
}

/// 保留段前缀表（本 crate 内保留段的唯一定义处，§6.8）。
///
/// 前缀：`0.0.0.0/8`、`100.64.0.0/10`、`192.0.0.0/24`、`192.0.2.0/24`、
/// `198.18.0.0/15`、`198.51.100.0/24`、`203.0.113.0/24`、`240.0.0.0/4`。
/// 云元数据地址 `169.254.169.254` 由链路本地判据覆盖，不单列。
pub const fn v4_reserved(v4: Ipv4Addr) -> bool {
    let o = v4.octets();
    // 0.0.0.0/8
    if o[0] == 0 {
        return true;
    }
    // 100.64.0.0/10
    if o[0] == 100 && (o[1] & 0b1100_0000) == 0b0100_0000 {
        return true;
    }
    // 192.0.0.0/24
    if o[0] == 192 && o[1] == 0 && o[2] == 0 {
        return true;
    }
    // 192.0.2.0/24
    if o[0] == 192 && o[1] == 0 && o[2] == 2 {
        return true;
    }
    // 198.18.0.0/15
    if o[0] == 198 && (o[1] == 18 || o[1] == 19) {
        return true;
    }
    // 198.51.100.0/24
    if o[0] == 198 && o[1] == 51 && o[2] == 100 {
        return true;
    }
    // 203.0.113.0/24
    if o[0] == 203 && o[1] == 0 && o[2] == 113 {
        return true;
    }
    // 240.0.0.0/4
    if o[0] >= 240 {
        return true;
    }
    false
}

/// 白名单放行：**白名单先判、分类后判**（顺序反了则本机环回永远被拒，§6.8）。
pub fn validate_target(ip: IpAddr, allow: &[Cidr]) -> Result<(), Reject> {
    if allow.iter().any(|cidr| cidr.contains(ip)) {
        return Ok(());
    }
    classify(ip)
}

/// 基址 URL：`<scheme>://<host>:<port>/`（IPv6 字面量加方括号）。
///
/// 拼装进已有 `String`（`core::fmt::Write` + `write!`），不产生中间 `String`。
fn base_url(cfg: &Config) -> Result<reqwest::Url, Error> {
    let mut text = String::with_capacity(64);
    // `write!` 进已有 `String`：写入永不失败，失败面只在外层 `Url::parse`。
    match cfg.host.parse::<Ipv6Addr>() {
        Ok(v6) => {
            let _ = write!(text, "{}://[{v6}]:{}/", cfg.scheme, cfg.port);
        }
        Err(_) => {
            let _ = write!(text, "{}://{}:{}/", cfg.scheme, cfg.host, cfg.port);
        }
    }
    reqwest::Url::parse(&text).map_err(|_err| Error::Config {
        why: Why::BadScheme {
            scheme: cfg.scheme.clone(),
        },
    })
}

/// 应答正文的头部（冷路径错误载荷，§6.9）。
fn body_head(body: &[u8]) -> String {
    let end = body.len().min(HEAD);
    let head = body.get(..end).unwrap_or(&[]);
    String::from_utf8_lossy(head).into_owned()
}

/// 毫秒数（超时载荷的整数口径）。
fn millis(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

/// 解析 JSON 应答（观测端点）；解析不出 ⇒ `None`（调用方映射成 `BadStatus`）。
fn decode_json<T: for<'de> Deserialize<'de>>(body: &[u8]) -> Option<T> {
    serde_json::from_slice(body).ok()
}

/// 聚合单次解析后的流式载荷：文本按增量拼接，`usage` 取最后一条带 `usage` 的载荷，
/// reasoning **只计数不回退**（三别名全读，见 [`REASONING_ALIASES`]）。
fn aggregate_parsed(chunks: Vec<ParsedChunk>, ttft_ms: Option<u64>, total_ms: u64) -> RawReply {
    let mut text = String::new();
    let mut usage = Usage::default();
    let mut usage_present = false;
    let mut reasoning_chars: u32 = 0;
    let mut incomplete = false;
    for chunk in chunks {
        incomplete |= chunk.finish_reason_length;
        if let Some(delta) = chunk.delta
            && !delta.is_empty()
        {
            text.push_str(&delta);
        }
        reasoning_chars = reasoning_chars.saturating_add(chunk.reasoning_chars);
        if let Some(seen) = chunk.usage {
            usage = seen;
            usage_present = true;
        }
    }
    RawReply {
        text,
        usage,
        usage_present,
        saw_done: true,
        reasoning_chars,
        incomplete,
        ttft_ms,
        total_ms,
    }
}

fn finish_reason_is_length(payload: &[u8]) -> bool {
    serde_json::from_slice::<serde_json::Value>(payload)
        .ok()
        .and_then(|value| {
            value
                .get("choices")?
                .get(0)?
                .get("finish_reason")?
                .as_str()
                .map(str::to_owned)
        })
        .is_some_and(|reason| reason == "length")
}

/// 入站 reasoning 的三个别名（字面单一源）。
///
/// 本表次序即读取次序。
const REASONING_ALIASES: [&str; 3] = ["reasoning_content", "reasoning", "reasoning_text"];

/// 取一个容器（`delta` / `message`）下的 reasoning 文本：三别名全读、按
/// [`REASONING_ALIASES`] 的次序取**首个非空**。
fn reasoning_in(container: &serde_json::Value) -> Option<&str> {
    REASONING_ALIASES
        .iter()
        .filter_map(|alias| container.get(*alias).and_then(serde_json::Value::as_str))
        .find(|text| !text.is_empty())
}

/// 非流式应答里的 reasoning 字符数（`choices[0].message` 下的三别名）。
fn reasoning_chars_of_message(raw: &str) -> u32 {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(raw) else {
        return 0;
    };
    let Some(message) = value
        .get("choices")
        .and_then(|choices| choices.get(0))
        .and_then(|first| first.get("message"))
    else {
        return 0;
    };
    reasoning_in(message).map_or(0, char_count)
}

/// 字符计数（`u32` 口径，越界落 `u32::MAX`，不用 `as` 截断——F17）。
fn char_count(text: &str) -> u32 {
    u32::try_from(text.chars().count()).unwrap_or(u32::MAX)
}

/// 取非流式应答里的模型文本（`choices[0].message.content`）。
///
/// 取不到 ⇒ `None`（调用方回退到应答正文本身）。
fn content_of(raw: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(raw).ok()?;
    let content = value
        .get("choices")?
        .get(0)?
        .get("message")?
        .get("content")?
        .as_str()?;
    Some(content.to_string())
}

/// 取一条 SSE 载荷里的 `usage`（`include_usage` 时服务端在流末附上）。
fn usage_of_payload(payload: &[u8]) -> Option<Usage> {
    let value: serde_json::Value = serde_json::from_slice(payload).ok()?;
    value.get("usage").map(|usage| Usage {
        prompt_tokens: count_of(usage.get("prompt_tokens")),
        completion_tokens: count_of(usage.get("completion_tokens")),
        total_tokens: count_of(usage.get("total_tokens")),
    })
}

/// 取非流式应答正文里的 `usage`（缺失的槽落 0，不伪造）。
fn usage_of_body(body: &[u8]) -> Usage {
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(body) else {
        return Usage::default();
    };
    let Some(usage) = value.get("usage") else {
        return Usage::default();
    };
    Usage {
        prompt_tokens: count_of(usage.get("prompt_tokens")),
        completion_tokens: count_of(usage.get("completion_tokens")),
        total_tokens: count_of(usage.get("total_tokens")),
    }
}

/// 一个 token 计数（缺失或越界 ⇒ 0）。
fn count_of(value: Option<&serde_json::Value>) -> u32 {
    value
        .and_then(|value| value.as_u64())
        .and_then(|count| u32::try_from(count).ok())
        .unwrap_or(0)
}

/// 地址归一：IPv4-mapped v6（`::ffff:a.b.c.d`）⇒ `a.b.c.d`（§6.8）。
fn canonical(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V4(v4) => IpAddr::V4(v4),
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => IpAddr::V4(v4),
            None => IpAddr::V6(v6),
        },
    }
}

/// IPv4 掩码：`len = 0` ⇒ 全零（`/0` 覆盖一切）；`len ≥ 32` ⇒ 全一（逐位相等）。
fn mask4(len: u8) -> u32 {
    if len == 0 {
        return 0;
    }
    if len >= 32 {
        return u32::MAX;
    }
    u32::MAX << (32 - u32::from(len))
}

/// IPv6 掩码：`len = 0` ⇒ 全零（`/0` 覆盖一切）；`len ≥ 128` ⇒ 全一（逐位相等）。
fn mask6(len: u8) -> u128 {
    if len == 0 {
        return 0;
    }
    if len >= 128 {
        return u128::MAX;
    }
    u128::MAX << (128 - u32::from(len))
}

#[cfg(test)]
mod throttle_tests {
    use super::{ChatBody, Message, Throttle, Transport, estimated_chat_tokens};
    use crate::client::ThrottleConfig;

    #[tokio::test]
    async fn inflight_limit_blocks_until_permit_is_released()
    -> Result<(), Box<dyn std::error::Error>> {
        let throttle = Throttle::new(ThrottleConfig::new(1, 0, 0));
        let first = throttle.acquire(1).await?;
        let blocked =
            tokio::time::timeout(std::time::Duration::from_millis(25), throttle.acquire(1)).await;
        assert!(blocked.is_err());
        drop(first);
        tokio::time::timeout(std::time::Duration::from_millis(100), throttle.acquire(1)).await??;
        Ok(())
    }

    #[tokio::test]
    async fn request_rate_spaces_generation_starts() -> Result<(), Box<dyn std::error::Error>> {
        let throttle = Throttle::new(ThrottleConfig::new(0, 20, 0));
        throttle.acquire(1).await?;
        let started = tokio::time::Instant::now();
        throttle.acquire(1).await?;
        assert!(started.elapsed() >= std::time::Duration::from_millis(35));
        Ok(())
    }

    #[tokio::test]
    async fn token_rate_reserves_estimated_tokens() -> Result<(), Box<dyn std::error::Error>> {
        let throttle = Throttle::new(ThrottleConfig::new(0, 0, 1000));
        throttle.acquire(1000).await?;
        let started = tokio::time::Instant::now();
        throttle.acquire(1000).await?;
        assert!(started.elapsed() >= std::time::Duration::from_millis(750));
        Ok(())
    }

    #[tokio::test]
    async fn chat_completions_applies_request_spacing_at_egress()
    -> Result<(), Box<dyn std::error::Error>> {
        use std::io::{Read, Write};
        use std::sync::{Arc, Mutex};

        let listener = std::net::TcpListener::bind(("127.0.0.1", 0))?;
        let port = listener.local_addr()?.port();
        let arrivals: Arc<Mutex<Vec<std::time::Instant>>> = Arc::new(Mutex::new(Vec::new()));
        let server_arrivals = Arc::clone(&arrivals);
        let server = std::thread::spawn(move || {
            for _ in 0..2 {
                let Ok((mut stream, _)) = listener.accept() else {
                    return;
                };
                if let Ok(mut arrivals) = server_arrivals.lock() {
                    arrivals.push(std::time::Instant::now());
                }
                let mut buffer = [0u8; 8192];
                let _read = stream.read(&mut buffer);
                let payload = concat!(
                    "data: {\"choices\":[{\"delta\":{\"content\":\"ok\"}}]}\n\n",
                    "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":1,\"completion_tokens\":1,\"total_tokens\":2}}\n\n",
                    "data: [DONE]\n\n"
                );
                let response = format!(
                    "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
                    payload.len(),
                    payload
                );
                let _write = stream.write_all(response.as_bytes());
            }
        });

        let cfg: crate::client::Config = serde_json::from_value(serde_json::json!({
            "scheme": "http",
            "host": "127.0.0.1",
            "port": port,
            "timeout_s": 5u64,
            "allow_hosts": ["127.0.0.0/8"],
        }))?;
        let http = crate::transport::build_http_client(&cfg)?;
        let mut transport = Transport::new(&http, cfg)?;
        transport.set_throttle(ThrottleConfig::new(0, 20, 0));
        let body = ChatBody::streaming(
            "model".into(),
            vec![Message {
                role: "user".into(),
                content: "x".into(),
            }],
            0.0,
        );
        transport
            .chat_completions(&body, std::time::Duration::from_secs(2))
            .await?;
        transport
            .chat_completions(&body, std::time::Duration::from_secs(2))
            .await?;
        server
            .join()
            .map_err(|_panic| std::io::Error::other("mock server panicked"))?;
        let arrivals = arrivals
            .lock()
            .map_err(|_poison| std::io::Error::other("arrival log poisoned"))?;
        assert_eq!(arrivals.len(), 2);
        assert!(arrivals[1].duration_since(arrivals[0]) >= std::time::Duration::from_millis(35));
        Ok(())
    }

    #[tokio::test]
    async fn cancelled_acquire_rolls_back_next_request_at() -> Result<(), Box<dyn std::error::Error>>
    {
        let throttle = Throttle::new(ThrottleConfig::new(0, 2, 0));
        // First request consumes slot immediately (500ms interval).
        throttle.acquire(1).await?;
        let after_first = throttle.state.lock().await.next_request_at;
        // Second request reserves next slot (+500ms) and is cancelled during sleep.
        let cancelled =
            tokio::time::timeout(std::time::Duration::from_millis(20), throttle.acquire(1)).await;
        assert!(cancelled.is_err());
        let after_cancel = throttle.state.lock().await.next_request_at;
        assert_eq!(after_cancel, after_first);
        Ok(())
    }

    #[test]
    fn token_estimate_counts_input_chars_only() {
        let body = super::ChatBody::streaming(
            "model".into(),
            vec![
                super::Message {
                    role: "system".into(),
                    content: "abcd".into(),
                },
                super::Message {
                    role: "user".into(),
                    content: "林青".into(),
                },
            ],
            0.0,
        );
        // 生成无帽后估值只含输入（输出不再预留）。
        assert_eq!(estimated_chat_tokens(&body), (6 + 4 + 4) + (4 + 2 + 4));
    }

    #[test]
    fn seed_serializes_when_some_and_omits_when_none() {
        let mut body = super::ChatBody::streaming(
            "model".into(),
            vec![super::Message {
                role: "user".into(),
                content: "hi".into(),
            }],
            0.0,
        );
        let without = serde_json::to_value(&body).unwrap_or(serde_json::Value::Null);
        assert!(without.get("seed").is_none());

        body.seed = Some(42);
        let with_seed = serde_json::to_value(&body).unwrap_or(serde_json::Value::Null);
        assert_eq!(
            with_seed.get("seed").and_then(serde_json::Value::as_u64),
            Some(42)
        );
    }

    #[tokio::test]
    async fn circuit_breaker_transitions_closed_open_half_open_closed() {
        use super::{CIRCUIT_OPEN_MARKER, CircuitBreaker, CircuitConfig, CircuitState};
        use crate::error::Error;
        use std::time::Duration;

        let breaker = CircuitBreaker::new(CircuitConfig::new(2, Duration::from_millis(40)));
        assert_eq!(breaker.state(), CircuitState::Closed);
        assert!(breaker.check().is_ok());

        // 1st failure keeps Closed; 2nd failure trips Open.
        breaker.record_failure();
        assert_eq!(breaker.state(), CircuitState::Closed);
        breaker.record_failure();
        assert_eq!(breaker.state(), CircuitState::Open);

        // Open state fails fast with synthetic 503 marker.
        let err = breaker.check().err();
        assert!(matches!(
            err,
            Some(Error::BadStatusRetry { status: 503, body_head, .. }) if body_head == CIRCUIT_OPEN_MARKER
        ));

        // After cooldown, transitions to HalfOpen allowing exactly one probe.
        tokio::time::sleep(Duration::from_millis(60)).await;
        assert_eq!(breaker.state(), CircuitState::HalfOpen);
        assert!(breaker.check().is_ok());
        assert_eq!(breaker.state(), CircuitState::HalfOpen);
        // Second concurrent probe fails fast while first probe is in flight.
        assert!(breaker.check().is_err());

        // Dropping probe guard releases in-flight flag without wedging HalfOpen.
        let guard = breaker.acquire_probe_guard();
        drop(guard);
        assert!(breaker.check().is_ok());

        // Probe failure re-opens circuit.
        breaker.record_failure();
        assert_eq!(breaker.state(), CircuitState::Open);

        // Wait cooldown again, probe succeeds -> returns Closed.
        tokio::time::sleep(Duration::from_millis(60)).await;
        assert!(breaker.check().is_ok());
        breaker.record_success();
        assert_eq!(breaker.state(), CircuitState::Closed);
        assert!(breaker.check().is_ok());
    }

    #[tokio::test]
    async fn priority_queue_wakes_critical_before_normal_and_background()
    -> Result<(), Box<dyn std::error::Error>> {
        use super::Priority;
        use std::sync::{Arc, Mutex};

        let throttle = Arc::new(Throttle::new(ThrottleConfig::new(1, 0, 0)));
        let holder = throttle.acquire_with_priority(1, Priority::Normal).await?;
        let order: Arc<Mutex<Vec<Priority>>> = Arc::new(Mutex::new(Vec::new()));

        let spawn_waiter = |prio: Priority, gate: Arc<Throttle>, log: Arc<Mutex<Vec<Priority>>>| {
            tokio::spawn(async move {
                let permit = gate.acquire_with_priority(1, prio).await;
                if permit.is_ok()
                    && let Ok(mut guard) = log.lock()
                {
                    guard.push(prio);
                }
                tokio::task::yield_now().await;
                drop(permit);
            })
        };

        let bg = spawn_waiter(
            Priority::Background,
            Arc::clone(&throttle),
            Arc::clone(&order),
        );
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        let norm = spawn_waiter(Priority::Normal, Arc::clone(&throttle), Arc::clone(&order));
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        let crit = spawn_waiter(
            Priority::Critical,
            Arc::clone(&throttle),
            Arc::clone(&order),
        );
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;

        drop(holder);
        crit.await?;
        norm.await?;
        bg.await?;

        let seen = order
            .lock()
            .map_err(|_p| std::io::Error::other("order mutex poisoned"))?
            .clone();
        assert_eq!(
            seen,
            vec![Priority::Critical, Priority::Normal, Priority::Background]
        );
        Ok(())
    }

    #[tokio::test]
    async fn priority_waiter_cancellation_does_not_leak_permit()
    -> Result<(), Box<dyn std::error::Error>> {
        use super::Priority;

        let throttle = Throttle::new(ThrottleConfig::new(1, 0, 0));
        let holder = throttle
            .acquire_with_priority(1, Priority::Critical)
            .await?;

        // Queue a waiter and cancel it while waiting.
        let cancelled = tokio::time::timeout(
            std::time::Duration::from_millis(15),
            throttle.acquire_with_priority(1, Priority::Background),
        )
        .await;
        assert!(cancelled.is_err());

        // Release holder; a subsequent Normal waiter must acquire cleanly.
        drop(holder);
        let next = tokio::time::timeout(
            std::time::Duration::from_millis(100),
            throttle.acquire_with_priority(1, Priority::Normal),
        )
        .await??;
        drop(next);
        Ok(())
    }
}
