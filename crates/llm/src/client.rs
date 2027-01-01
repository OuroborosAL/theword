//! 推理服务客户端封装：`Port` 的唯一实现（三出口）、`Config` 六字段闭集与构造期校验、
//! 调用审计行 `Row`、健康状态枚举 `Health`。
//!
//! 凭据读取点：**本 crate 唯一**（`std::env::var` 在 `rewrite/crates/` 下的命中集合恰为
//! `app/src/config.rs` 三处 + 本文件这一处）。本模块**只给环境变量名**（配置面声明的
//! `api_key_env`），值在**运行期读一次**；读不到 ⇒ 构造期 `Why::MissingEnv { name }`。
//!
//! - `Config` 的 `Deserialize` 手写（不走 derive）：`allow_hosts` 的元素按 `'addr/len'`
//!   文本经 `Cidr::parse` 解析，不复制第二份 CIDR 解析口径；
//! - `Row` 的 `attempts` / `salvaged` / `usage` 经 L1 `Reply` 的 serde 投影读出：L1
//!   `Reply` 九字段全私有、只暴露 `state()` 与 `obj()` 两个读取器；
//! - 选择出口的载荷形状未定：对象认 `choice` / `index` / `selected`，数组取首个非负整数，
//!   其余 ⇒ 无命中（`None`，不与 `Some(0)` 混淆）。

use core::fmt::Write as _;

use kernel::schema::chat_json::{Note, Reply, State, Usage};
use kernel::schema::consts::Model;
use kernel::schema::port::{Ctx, Kind, Loud, Port, Request};

use crate::error::{Error, Why};
use crate::transport::{Cidr, Reject, Transport};

/// 客户端缺省端口（定义点已迁入 `kernel::schema::tuning`，`RUST-FEATURES.md:47`-`:51`
/// 的「数值可调项单源」口径）。
///
/// 本处只做**路径再导出**：既有引用路径 `llm::client::DEFAULT_PORT` 不变，
/// 定义点与文档正文见 [`kernel::schema::tuning`]。
pub use kernel::schema::tuning::DEFAULT_PORT;

/// 端口缺省值（`serde(default = "...")` 的落点）。
fn default_port() -> u16 {
    DEFAULT_PORT
}

/// Per-generation throttle policy for one [`Client`].
///
/// The limiter is deliberately attached to the client/transport instance rather
/// than hidden behind a process-wide mutable global. Every generation request
/// using the same client shares the same concurrency, request-rate, and
/// estimated-token-rate budgets. A zero field disables that dimension.
///
/// Token accounting is conservative because the exact rendered prompt size is
/// known only by the inference tokenizer. The implementation reserves one token
/// per input character and a small per-message overhead before the request
/// starts (generation is uncapped on the wire); this may overestimate English
/// input but is suitably conservative for Chinese source text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ThrottleConfig {
    /// Maximum simultaneous generation requests. Zero disables this limit.
    pub max_inflight_requests: usize,
    /// Maximum generation-request starts per second. Zero disables this limit.
    pub max_requests_per_second: u32,
    /// Maximum conservatively estimated tokens reserved per second. Zero disables this limit.
    pub max_estimated_tokens_per_second: u32,
}

impl ThrottleConfig {
    /// Construct a throttle with all three dimensions enabled.
    #[must_use]
    pub const fn new(
        max_inflight_requests: usize,
        max_requests_per_second: u32,
        max_estimated_tokens_per_second: u32,
    ) -> Self {
        Self {
            max_inflight_requests,
            max_requests_per_second,
            max_estimated_tokens_per_second,
        }
    }

    /// Return a policy with every throttle dimension disabled.
    #[must_use]
    pub const fn unlimited() -> Self {
        Self {
            max_inflight_requests: 0,
            max_requests_per_second: 0,
            max_estimated_tokens_per_second: 0,
        }
    }
}

/// 推理服务客户端配置（**六字段闭集**，`specs-merged.md:1987`）。
///
/// 六字段对 `app::config` 侧是闭集：多一个键就是错键。`#[serde(deny_unknown_fields)]` 的
/// 语义由本类型手写的 `Deserialize` 承担（明文 `api_key` 键在反序列化期即失败）。
///
/// 字段可见性：`pub(crate)`——`transport` 需要读 `host` / `port` / `scheme` 拼 base URL，
/// 但不把它们暴露成 crate 的公开面。
///
/// 构造路径只有一条：反序列化（配置由 `app::config::load` 构造一次后按 `&` 借出）。
/// 字段全私有 ⇒ crate 外只能经反序列化造出配置；`allow_hosts` 的元素按 `'addr/len'`
/// 文本给出。
#[derive(Clone, Debug)]
pub struct Config {
    /// 协议（只允许 `http` / `https`）。
    pub(crate) scheme: String,
    /// 主机名或 IP 字面量。
    pub(crate) host: String,
    /// 端口（缺省 [`DEFAULT_PORT`]）。
    pub(crate) port: u16,
    /// 请求超时（秒）。
    pub(crate) timeout_s: u64,
    /// 主机白名单（CIDR 列表；空表是构造期失败）。
    pub(crate) allow_hosts: Vec<Cidr>,
    /// 凭据的**环境变量名**（`None` ⇒ 不带 `Authorization` 头）。
    ///
    /// 字段名即契约：这里存的是**名字**，不是值；值在构造期读一次（见
    /// [`Config::credential`]）。明文 `api_key` 字段不存在 ⇒ 配置面无从命名一个明文密钥。
    pub(crate) api_key_env: Option<String>,
}

/// `Config` 的反序列化原始视图：`deny_unknown_fields` 的落点。
///
/// `allow_hosts` 在原始视图里是**文本**数组（`'addr/len'`），解析在 `Config` 的
/// `Deserialize` 里经 `Cidr::parse` 统一做（不复制第二份 CIDR 解析口径）。
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    /// 协议。
    scheme: String,
    /// 主机名或 IP 字面量。
    host: String,
    /// 端口（缺省 [`DEFAULT_PORT`]）。
    #[serde(default = "default_port")]
    port: u16,
    /// 请求超时（秒）。
    timeout_s: u64,
    /// 主机白名单（`'addr/len'` 文本）。
    allow_hosts: Vec<String>,
    /// 凭据的环境变量名（缺省 `None` ⇒ 不带 `Authorization` 头）。
    #[serde(default)]
    api_key_env: Option<String>,
}

impl<'de> serde::Deserialize<'de> for Config {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let raw = <Raw as serde::Deserialize>::deserialize(deserializer)?;
        let mut allow_hosts = Vec::with_capacity(raw.allow_hosts.len());
        for item in raw.allow_hosts {
            // let-else 提前退出：不是 'addr/len' 形状 ⇒ 反序列化期即拒。
            let Some(cidr) = Cidr::parse(&item) else {
                return Err(serde::de::Error::custom(format!(
                    "allow_hosts 项不是 'addr/len' 形状：{item}"
                )));
            };
            allow_hosts.push(cidr);
        }
        Ok(Config {
            scheme: raw.scheme,
            host: raw.host,
            port: raw.port,
            timeout_s: raw.timeout_s,
            allow_hosts,
            api_key_env: raw.api_key_env,
        })
    }
}

impl Config {
    /// 构造期校验：五条**纯配置**拒收各一个变体（`specs-merged.md:1988`）。
    ///
    /// 顺序：协议 → 主机 → 白名单空表 → 超时 → 端口 → 主机地址。最后一项由
    /// [`crate::transport::check_host`] 承担：**解析 `host` 的全部地址、逐个过
    /// `validate_target`**（域名主机同样解析并逐地址校验）——本模块不复写第二份
    /// 分类口径（保留段的唯一定义处在 `transport`）。
    ///
    /// 白名单空表是**构造期**失败（`Why::EmptyAllowHosts`），不是发请求时才失败。
    pub fn validate(&self) -> Result<(), Why> {
        self.validate_static()?;
        // 主机闸：解析全部地址 + 逐个「白名单先判、分类后判」。
        // IP 字面量走零分配的单地址闸；域名主机才走解析路径。
        match self.host.parse::<std::net::IpAddr>() {
            Ok(ip) => crate::transport::check_ip(self, ip)?,
            Err(_) => {
                crate::transport::check_host(self)?;
            }
        }
        Ok(())
    }

    /// 纯配置校验（零 DNS、零 IO）：协议 / 主机字面 / 白名单非空 / 超时 / 端口。
    pub(crate) fn validate_static(&self) -> Result<(), Why> {
        // 协议白名单：只 http / https。
        if !matches!(self.scheme.as_str(), "http" | "https") {
            return Err(Why::BadScheme {
                scheme: self.scheme.clone(),
            });
        }
        // 主机空 ⇒ 未指定地址；主机自带协议 ⇒ 协议不是单独字段。
        if self.host.trim().is_empty() {
            return Err(Why::BadHost {
                host: self.host.clone(),
                reason: Reject::Unspecified,
            });
        }
        if self.host.contains("://") {
            return Err(Why::BadHost {
                host: self.host.clone(),
                reason: Reject::NotHttp,
            });
        }
        // 白名单空表 ⇒ 构造期失败。
        if self.allow_hosts.is_empty() {
            return Err(Why::EmptyAllowHosts);
        }
        // 超时为零秒 ⇒ 非法。
        if self.timeout_s == 0 {
            return Err(Why::BadTimeout {
                raw: self.timeout_s.to_string(),
            });
        }
        // 端口零 ⇒ 不可用（`u16` 的类型边界已挡住越界值，零是唯一的不可用端口）。
        if self.port == 0 {
            return Err(Why::BadPort {
                raw: self.port.to_string(),
            });
        }
        Ok(())
    }

    /// 凭据读取点（**本 crate 唯一**）：读 `api_key_env` 指向的环境变量**一次**，交出可用的
    /// `Authorization` 头值（`specs-merged.md:1939`）。
    pub(crate) fn credential(&self) -> Result<Option<String>, Why> {
        // let-else 提前退出：没有声明凭据变量 ⇒ 不带 Authorization 头。
        let Some(name) = self.api_key_env.as_deref() else {
            return Ok(None);
        };
        // 本 crate 唯一的 env 读取点（`rewrite/crates/` 下 `std::env::var` 的命中集合恰为
        // `app/src/config.rs` 三处 + 本处）。
        let raw = std::env::var(name).map_err(|_err| Why::MissingEnv {
            name: name.to_string(),
        })?;
        parse_credential(name, &raw).map(Some)
    }

    /// 端口（缺省 [`DEFAULT_PORT`]）。
    pub fn port(&self) -> u16 {
        self.port
    }
}

fn parse_credential(name: &str, raw: &str) -> Result<String, Why> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.bytes().any(|byte| byte < 0x20 || byte == 0x7f) {
        return Err(Why::MissingEnv {
            name: name.to_string(),
        });
    }
    Ok(format!("Bearer {trimmed}"))
}

#[cfg(test)]
mod credential_tests {
    use super::parse_credential;
    use crate::error::Why;

    #[test]
    fn empty_or_whitespace_credential_is_rejected() {
        assert_eq!(
            parse_credential("TEST_KEY", ""),
            Err(Why::MissingEnv {
                name: "TEST_KEY".to_string()
            })
        );
        assert_eq!(
            parse_credential("TEST_KEY", "   \n\t "),
            Err(Why::MissingEnv {
                name: "TEST_KEY".to_string()
            })
        );
    }

    #[test]
    fn valid_credential_is_trimmed_into_bearer_header() {
        let header = parse_credential("TEST_KEY", "  tok-123  ");
        assert_eq!(header.ok().as_deref(), Some("Bearer tok-123"));
    }
}

/// 调用审计行（四字段强类型；每次调用产出一条，`specs-merged.md:1989`）。
///
/// 审计行既不塞进 L1 `Reply` 的九字段闭集，也不给 `Client` 加第三个字段：它由 `*_audit`
/// 出口单独返回。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    /// 位点类别（取自请求的 `Request::kind`）。
    pub kind: Model,
    /// 本次调用实际发出的次数（含重试；`0` 表示一次都没发出去）。
    pub attempts: u32,
    /// 是否经抢救解析得到（剥围栏 / 抽 JSON 段 / 截断抢救）。
    pub salvaged: bool,
    /// 实发 usage。
    pub usage: Usage,
}

impl Row {
    /// 从一次调用的结果体投影派生审计行。
    fn of(kind: Model, view: Option<&Audit>) -> Row {
        Row {
            kind,
            attempts: view.map_or(0, |v| v.attempts),
            salvaged: view.is_some_and(|v| v.salvaged),
            usage: view.map_or_else(Usage::default, |v| v.usage),
        }
    }
}

/// L1 `Reply` 的只读投影（serde 视图）。
///
/// L1 `Reply` 的九字段全私有、只暴露 `state()` 与 `obj()` 两个读取器，而审计行需要
/// `attempts` / `salvaged` / `usage` 三项 ⇒ 本模块经 `Serialize` / `Deserialize` 投影读
/// 这几项。
#[derive(Debug, serde::Deserialize)]
struct Audit {
    /// 发送次数。
    attempts: u32,
    /// 是否经抢救解析。
    salvaged: bool,
    /// 原始文本。
    #[allow(dead_code)]
    text: String,
    /// 实发 usage。
    usage: Usage,
    /// 失败 / 降级说明。
    notes: Vec<Note>,
}

impl Audit {
    /// 投影一次调用结果；投影失败（形状与 L1 不符）⇒ `None`。
    fn of(reply: &Reply) -> Option<Self> {
        let value = serde_json::to_value(reply).ok()?;
        serde_json::from_value(value).ok()
    }
}

/// 健康状态枚举（**只留枚举定义**；`specs-merged.md:1989`）。
///
/// 健康快照的**唯一持有者是 `app::wiring`**（`watch` 收发端），本 crate 无快照类型、无采样
/// 任务。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Health {
    /// 未知（尚未采样）。
    Unknown,
    /// 健康。
    Ok,
    /// 不健康：连续失败次数。
    Unhealthy {
        /// 连续失败次数。
        consecutive: u8,
    },
}

/// 客户端封装：传输件、配置件及可选的结构化请求模型覆盖。
#[derive(Debug)]
pub struct Client {
    /// 传输件（端点、地址钉定、单次请求路径）。
    transport: Transport,
    /// 配置件（六字段闭集）。
    ///
    /// 当前配置件由 `Transport` 构造期消费；此处保留以支持客户端的配置生命周期。
    #[expect(
        dead_code,
        reason = "规格要求 Client 持配置件；crate 内暂无读取点，不许删规格字段"
    )]
    cfg: Config,
    /// Explicit model identifier used for structured requests, if configured.
    model_override: Option<String>,
}

impl Client {
    /// 构造：建一次 HTTP 客户端（rustls / 禁系统代理 / 禁重定向 / **地址钉定**）并装配
    /// 传输对象。
    ///
    /// 顺序：`cfg.validate_static()`（纯配置拒收，零 DNS）→ `build_http_client(&cfg)`
    /// （单次 DNS 解析、校验并钉定地址）→ `Transport::new_verified`（跳过重复 DNS）。
    pub fn new(cfg: Config) -> Result<Client, Error> {
        cfg.validate_static().map_err(|why| Error::Config { why })?;
        let http = crate::transport::build_http_client(&cfg)?;
        let transport = Transport::new_verified(&http, cfg.clone())?;
        Ok(Client {
            transport,
            cfg,
            model_override: None,
        })
    }

    /// Override the model identifier of structured requests for this client.
    #[must_use]
    pub fn with_model(mut self, model: String) -> Self {
        self.model_override = Some(model);
        self
    }

    /// Attach a generation throttle shared by every request made through this client.
    ///
    /// This consumes and returns the client so the policy is normally attached
    /// once at construction time, before the client is shared by reference.
    #[must_use]
    pub fn with_throttle(mut self, config: ThrottleConfig) -> Self {
        self.transport.set_throttle(config);
        self
    }

    /// Override the `reasoning_effort` field sent on `/v1/chat/completions`.
    ///
    /// Pass `None` (or an empty/blank string) to omit the field on the wire, or
    /// `Some("low" | "medium" | "high" | "xhigh" | "none")` to send it explicitly.
    /// Clients default to `Some("none")` when this setter is not called.
    #[must_use]
    pub fn with_reasoning_effort(mut self, effort: Option<String>) -> Self {
        self.transport.set_reasoning_effort(effort);
        self
    }

    /// Configured `reasoning_effort` value sent on `/v1/chat/completions`, if any.
    pub fn reasoning_effort(&self) -> Option<&str> {
        self.transport.reasoning_effort()
    }

    /// Attach an optional sampling `seed` sent on `/v1/chat/completions` when `Some`.
    #[must_use]
    pub fn with_seed(mut self, seed: Option<u64>) -> Self {
        self.transport.set_seed(seed);
        self
    }

    /// Configured sampling `seed` sent on `/v1/chat/completions`, if any.
    pub fn seed(&self) -> Option<u64> {
        self.transport.seed()
    }

    /// Attach an opt-in circuit breaker to fail fast during sustained upstream outages.
    #[must_use]
    pub fn with_circuit_breaker(mut self, config: crate::transport::CircuitConfig) -> Self {
        self.transport.set_circuit_breaker(config);
        self
    }

    /// Current circuit breaker state (`Closed` when disabled).
    pub fn circuit_state(&self) -> crate::transport::CircuitState {
        self.transport.circuit_state()
    }

    /// Enable collection of server-reported generation usage without retaining content.
    pub fn enable_usage_observation(&self) {
        if let Ok(mut events) = self.transport.usage_events.lock() {
            *events = Some(Vec::new());
        }
    }

    /// Take the collected per-generation observations since the previous take.
    pub fn take_usage_observations(&self) -> Vec<crate::transport::UsageEvent> {
        self.transport
            .usage_events
            .lock()
            .ok()
            .and_then(|mut events| events.as_mut().map(std::mem::take))
            .unwrap_or_default()
    }

    /// Enable bounded response excerpts. These can contain sensitive model output.
    pub fn enable_response_diagnostics(&self) {
        if let Ok(mut diagnostics) = self.transport.response_diagnostics.lock() {
            *diagnostics = Some(Vec::new());
        }
    }

    /// Take explicitly enabled response excerpts collected since the previous take.
    pub fn take_response_diagnostics(&self) -> Vec<crate::transport::ResponseDiagnostic> {
        self.transport
            .response_diagnostics
            .lock()
            .ok()
            .and_then(|mut diagnostics| diagnostics.as_mut().map(std::mem::take))
            .unwrap_or_default()
    }

    /// 取传输对象（`app::main` 的启动序经它探 `/health`，生成面经 [`Port`] 三出口）。
    pub fn transport(&self) -> &Transport {
        &self.transport
    }

    /// Count text using the configured model's tokenizer.
    pub async fn count_text_tokens(&self, model: &str, text: &str) -> Result<usize, Error> {
        self.transport
            .count_text(self.model_override.as_deref().unwrap_or(model), text)
            .await
    }

    /// Split input using the configured model's tokenizer.
    pub async fn split_tokens(
        &self,
        model: &str,
        text: &str,
        max_tokens: usize,
    ) -> Result<Vec<crate::transport::TokenChunk>, Error> {
        self.transport
            .split_tokens(
                self.model_override.as_deref().unwrap_or(model),
                text,
                max_tokens,
            )
            .await
    }

    /// Effective model name after applying the configured override.
    pub fn effective_model<'a>(&'a self, requested: &'a str) -> &'a str {
        self.model_override.as_deref().unwrap_or(requested)
    }

    /// Wire identity that changes the completion: override model, reasoning_effort, seed.
    #[must_use]
    pub fn reply_identity<'a>(
        &'a self,
        requested: &'a str,
    ) -> (&'a str, Option<&'a str>, Option<u64>) {
        (
            self.effective_model(requested),
            self.reasoning_effort(),
            self.seed(),
        )
    }

    fn apply_model_override<'a>(&self, req: &'a Request) -> std::borrow::Cow<'a, Request> {
        match &self.model_override {
            Some(model) => {
                let mut cloned = req.clone();
                cloned.model.clone_from(model);
                std::borrow::Cow::Owned(cloned)
            }
            None => std::borrow::Cow::Borrowed(req),
        }
    }

    /// 结构化出口（带审计行）：`Port` 的三出口由它派生。
    pub async fn chat_json_audit(
        &self,
        req: &Request,
        ctx: &Ctx<'_>,
    ) -> Result<(Reply, Row), Loud> {
        let selected = self.apply_model_override(req);
        let reply = crate::jsonsafe::chat_json(
            &self.transport,
            &selected,
            ctx,
            crate::jsonsafe::DEFAULT_RETRIES,
        )
        .await?;
        let view = Audit::of(&reply);
        let row = Row::of(req.kind, view.as_ref());
        Ok((reply, row))
    }

    /// 多轮结构化出口（带审计行）：有序消息一次性发出，输出走同一套自愈与校验。
    pub async fn chat_turns_audit(
        &self,
        turns: &crate::jsonsafe::Turns,
        ctx: &Ctx<'_>,
    ) -> Result<(Reply, Row), Loud> {
        let model = self.effective_model(&turns.model);
        let reply = crate::jsonsafe::chat_turns(
            &self.transport,
            turns,
            model,
            ctx,
            crate::jsonsafe::DEFAULT_RETRIES,
        )
        .await?;
        let view = Audit::of(&reply);
        let row = Row::of(ctx.kind, view.as_ref());
        Ok((reply, row))
    }

    /// 文本出口（带审计行）。
    ///
    /// 取结果体的原始文本；软失败（`Reply` 的 `Failed` 态）在本出口是 crate 外层的
    /// `Err(Loud)`（没有可交付的文本），硬失败由 `jsonsafe` 直接给出 `Err(Loud)`。
    pub async fn chat_text_audit(
        &self,
        req: &Request,
        ctx: &Ctx<'_>,
    ) -> Result<(String, Row), Loud> {
        let selected = self.apply_model_override(req);
        let reply = crate::jsonsafe::chat_json(
            &self.transport,
            &selected,
            ctx,
            crate::jsonsafe::DEFAULT_RETRIES,
        )
        .await?;
        let view = Audit::of(&reply);
        let row = Row::of(req.kind, view.as_ref());
        if reply.state() == State::Failed {
            return Err(failed_loud(view.as_ref()));
        }
        // 非 Failed 必须交付结果体原文；Audit 投影失败不得变成空成功。
        Ok((reply.text().to_string(), row))
    }

    /// 选择出口（带审计行）：无命中 ⇒ `Ok((None, ..))`，不与 `Some(0)` 混淆。
    ///
    /// 载荷形状规格未定（本模块只固定返回型 `Option<usize>` 与「无命中 ⇒ `None`」），本件按
    /// 最小口径落（见 [`select_index`]）。
    pub async fn chat_select_audit(
        &self,
        req: &Request,
        ctx: &Ctx<'_>,
    ) -> Result<(Option<usize>, Row), Loud> {
        let selected = self.apply_model_override(req);
        let reply = crate::jsonsafe::chat_json(
            &self.transport,
            &selected,
            ctx,
            crate::jsonsafe::DEFAULT_RETRIES,
        )
        .await?;
        let view = Audit::of(&reply);
        let row = Row::of(req.kind, view.as_ref());
        if reply.state() == State::Failed {
            return Err(failed_loud(view.as_ref()));
        }
        // 与 chat_json 同一份已校验/已抢救载荷；不回读可能含围栏或思考段的原文。
        let picked = reply.obj().and_then(|obj| select_index(obj.get()));
        Ok((picked, row))
    }
}

impl Port for Client {
    async fn chat_json(&self, req: &Request, ctx: &Ctx<'_>) -> Result<Reply, Loud> {
        Ok(self.chat_json_audit(req, ctx).await?.0)
    }

    async fn chat_text(&self, req: &Request, ctx: &Ctx<'_>) -> Result<String, Loud> {
        Ok(self.chat_text_audit(req, ctx).await?.0)
    }

    async fn chat_select(&self, req: &Request, ctx: &Ctx<'_>) -> Result<Option<usize>, Loud> {
        Ok(self.chat_select_audit(req, ctx).await?.0)
    }
}

/// 位点闭集完整性校验：入参漏配任一 `Model` 变体 ⇒ `Err(Error::IncompleteKindTable
/// { missing })`（`specs-merged.md:1989`）。
///
/// 缺项按 `Model::ALL` 的序报出。公开理由：验收是**集成测试**
/// `cargo test -p llm_client --test kind_table`，集成测试只能触达 `pub` 面 ⇒ 本件写
/// `pub`；它**不进** crate 根的 12 名再导出清单（消费方走
/// `llm::client::check_kind_table`）。
pub fn check_kind_table(configured: &[Model]) -> Result<(), Error> {
    let missing: Vec<Model> = Model::ALL
        .iter()
        .copied()
        .filter(|kind| !configured.contains(kind))
        .collect();
    if missing.is_empty() {
        Ok(())
    } else {
        Err(Error::IncompleteKindTable { missing })
    }
}

/// 选择出口的载荷解析：命中 ⇒ `Some(下标)`；无命中 ⇒ `None`（不与 `Some(0)` 混淆）。
///
/// 规格只固定返回型 `Option<usize>` 与「无命中 ⇒ `None`」，未固定载荷形状；本件按最小口径
/// 落：对象认 `choice` / `index` / `selected` 三个键（取第一个非负整数），数组取首个非负
/// 整数，其余 ⇒ 无命中。
fn select_index(text: &str) -> Option<usize> {
    let trimmed = crate::parse::strip_fence(text);
    // let-else 提前退出：不是 JSON ⇒ 无命中。
    let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed) else {
        return None;
    };
    match value {
        serde_json::Value::Object(map) => {
            for key in ["choice", "index", "selected"] {
                if let Some(found) = map.get(key)
                    && let Some(index) = as_index(found)
                {
                    return Some(index);
                }
            }
            None
        }
        serde_json::Value::Array(items) => items.iter().find_map(as_index),
        _ => None,
    }
}

/// 把一个 JSON 值读成非负下标；不是非负整数 ⇒ 无命中。
fn as_index(value: &serde_json::Value) -> Option<usize> {
    let raw = value.as_u64()?;
    usize::try_from(raw).ok()
}

/// 软失败（`Reply` 的 `Failed` 态）转成 crate 外层的 `Loud`。
fn failed_loud(view: Option<&Audit>) -> Loud {
    let mut note = String::new();
    let _ = write!(note, "结构化调用失败（state=failed）");
    if let Some(view) = view {
        for item in &view.notes {
            let _ = write!(note, "；{item:?}");
        }
    }
    Loud {
        kind: Kind::JsonCallError,
        note,
    }
}
