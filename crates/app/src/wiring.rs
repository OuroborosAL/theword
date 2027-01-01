//! `app::wiring`：组合根（L7）——端口注入、两本账的按域构造、decon 产物转交、升华生产
//! 调用点、多世界装配与随机源登记、**推理服务进程的拉起 / 等就绪 / 探活 / 卸载 / 终止**。
//!
//! ## 依赖面（本模块的 `use` 面即依赖面）
//!
//! ## 三条结构纪律
//!
//! ## 实现期定夺点（规格未定，已按最小实现落并在此登记）

use std::path::{Path, PathBuf};
use std::process::{Child, Command as Process};
use std::time::Duration;

use kernel::schema::consts::Domain;
use kernel::schema::material_pack::Persona;
use kernel::schema::port::{Ask, Ctx, Kind, Loud, Pending, Port, Request, Sink};
use llm::client::{Client, Config, Health};
use llm::transport::Transport;
use world::asm::world::{Card, Row, Spec, World};
use world::mech::config::Snapshot;

use crate::config::Inference;

/// 随机源登记的位点名（`refactor-spec-v2/10-能力-画面组合根与门禁.md:393` 逐字）：跨世界
/// 去重按「种子 + 位点」判。
const SITE: &str = "app::wiring";

/// 地点表装配件（本条为待定口径，见模块头注「实现期定夺点」第 1 条）。
const PLACES_FILE: &str = "places.yaml";

/// 角色卡表装配件（待定口径同 [`PLACES_FILE`]）。
pub(crate) const CARDS_FILE: &str = "cards.yaml";

/// 书载光线观察行表装配件（待定口径同 [`PLACES_FILE`]）。
const LIGHT_FILE: &str = "light_obs.yaml";

/// 世界背景文件名（随 `run_dir` 走）。
pub(crate) const AF_WORLD_FILE: &str = "af_world.yaml";

/// 导出素材包文件名（随 `run_dir` 走）。
const MATERIAL_PACK_FILE: &str = "material_pack.json";

/// 本地 newtype：把 `Client` 实现成判定端口（本地类型 ⇒ 合法）。
///
/// 字段私有：外部只能经 [`Asker::client`] 借出 `&Client`，或经 `Ask` 提问。
#[derive(Debug)]
pub struct Asker {
    /// 被包装的推理客户端（本模块是它的唯一构造点）。
    inner: Client,
    /// Optional wire model id mirrored from `with_model` for cache-key fidelity.
    model_override: Option<String>,
    /// Optional JSONL judge cache (`world::mech::llmcache::Cache`), locked only around sync ops.
    cache: Option<std::sync::Arc<std::sync::Mutex<world::mech::llmcache::Cache>>>,
}

impl Asker {
    /// 借出内部客户端（`Transport` 的唯一取法）。
    #[must_use]
    pub fn client(&self) -> &Client {
        &self.inner
    }

    /// 取出自上次提取以来的 LLM 传输层观测事件（无正文载荷）。
    pub fn take_usage_observations(&self) -> Vec<llm::transport::UsageEvent> {
        self.inner.take_usage_observations()
    }

    /// 当前客户端熔断器状态。
    #[must_use]
    pub fn circuit_state(&self) -> llm::transport::CircuitState {
        self.inner.circuit_state()
    }

    /// Override wire model id for all downstream requests sent through this port.
    #[must_use]
    pub fn with_model(mut self, model: String) -> Self {
        self.model_override = Some(model.clone());
        self.inner = self.inner.with_model(model);
        self
    }

    /// Override wire `reasoning_effort` (`None` omits the field on the wire).
    #[must_use]
    pub fn with_reasoning_effort(mut self, effort: Option<String>) -> Self {
        self.inner = self.inner.with_reasoning_effort(effort);
        self
    }

    /// Attach an optional sampling `seed` sent on `/v1/chat/completions` when `Some`.
    #[must_use]
    pub fn with_seed(mut self, seed: Option<u64>) -> Self {
        self.inner = self.inner.with_seed(seed);
        self
    }

    /// Attach a persistent JSONL judge cache (`world::mech::llmcache::Cache`) to avoid repeat calls.
    ///
    /// # Errors
    ///
    /// Returns `world::mech::Error` if the cache file header is corrupt or cannot be opened.
    pub fn with_judge_cache(mut self, path: &Path) -> Result<Self, world::mech::Error> {
        self.attach_judge_cache(path)?;
        Ok(self)
    }

    /// Attach a persistent JSONL judge cache in place.
    ///
    /// # Errors
    ///
    /// Returns `world::mech::Error` if the cache file header is corrupt or cannot be opened.
    pub fn attach_judge_cache(&mut self, path: &Path) -> Result<(), world::mech::Error> {
        let mut cache = world::mech::llmcache::Cache::open(path)?;
        let corrupt = cache.drain_corrupt();
        if !corrupt.is_empty() {
            tracing::debug!(path = %path.display(), lines = ?corrupt, "skipped corrupt judge cache lines");
        }
        self.cache = Some(std::sync::Arc::new(std::sync::Mutex::new(cache)));
        Ok(())
    }

    /// Build canonical `kernel::schema::cache::Parts` matching the wire request.
    fn cache_parts(&self, req: &Request) -> kernel::schema::cache::Parts {
        let (model, effort, seed) = self.inner.reply_identity(&req.model);
        kernel::schema::cache::Parts {
            model: model.to_string(),
            kind: req.kind.as_str().to_string(),
            system: req.system.clone(),
            user: req.user.clone(),
            schema_json: req.schema_json.clone().unwrap_or_default(),
            temperature: req.temperature,
            reasoning_effort: effort.unwrap_or("").to_string(),
            seed,
        }
    }

    /// Wire identity used by the judge cache and cassette hash.
    #[must_use]
    pub fn wire_identity(&self) -> llm::cassette::WireIdentity {
        llm::cassette::WireIdentity {
            model: self.model_override.clone(),
            reasoning_effort: self.inner.reasoning_effort().map(str::to_owned),
            seed: self.inner.seed(),
            captured: true,
        }
    }
}

/// 判定端口的唯一实现点之一：把请求交给 `Client` 的结构化出口，回程裁成判定返回面。
///
/// 错误经 `llm_client` 侧手写的 `From<Error> for Loud` 在 `Port::chat_json` 边界上转成
/// `Loud` 交回调用方；本件不重复做映射。
///
/// 返回型是 L1 的 `Pending<'a> = Pin<Box<dyn Future<..> + Send + 'a>>`：`Ask` 被 `&dyn Ask`
/// 消费（`World::new` 的 `llm: &'a dyn Ask`），必须对象安全，故 impl 侧装箱返回——这与
/// 「trait 的**异步方法**用 RPITIT」不冲突（`Ask` 声明的不是 `async fn`，而是返回 `Pending`
/// 的普通方法；`rewrite/RUST-FEATURES.md:76`-`:90`）。
impl Ask for Asker {
    fn ask<'a>(&'a self, req: &'a Request) -> Pending<'a> {
        Box::pin(async move {
            // 判定域固定为故事生成域：`Ask` 只服务世界侧的判定步，解构域不提问。运行目录不
            // 出现在判定请求里（`Ctx.run_dir = None`）。
            let ctx = Ctx {
                kind: req.kind,
                domain: Domain::Storygen,
                run_dir: None,
            };
            let parts = self.cache.as_ref().map(|_| self.cache_parts(req));
            if let (Some(cache), Some(parts)) = (&self.cache, &parts) {
                let guard = match cache.lock() {
                    Ok(guard) => guard,
                    Err(poisoned) => poisoned.into_inner(),
                };
                let circuit_open = matches!(
                    self.circuit_state(),
                    llm::transport::CircuitState::Open | llm::transport::CircuitState::HalfOpen
                );
                if !circuit_open && let Some(cached) = guard.lookup(parts) {
                    return Ok(kernel::schema::port::Reply { text: cached });
                }
            }
            match Port::chat_json(&self.inner, req, &ctx).await {
                Ok(reply) => {
                    if reply.state() == kernel::schema::chat_json::State::Failed {
                        let note = "structured reply failed".to_string();
                        if let (Some(cache), Some(parts)) = (&self.cache, &parts) {
                            let mut guard = match cache.lock() {
                                Ok(guard) => guard,
                                Err(poisoned) => poisoned.into_inner(),
                            };
                            if let Err(err) = guard.record_failed(req.kind.as_str(), parts, &note) {
                                eprintln!("app: wiring: judge cache failed write failed: {err}");
                            }
                        }
                        return Err(Loud {
                            kind: Kind::JsonCallError,
                            note,
                        });
                    }
                    // 优先取客户端已剥围栏/已抢救的 JSON 载荷；空态/无载荷时退回原文。
                    let candidate = reply
                        .obj()
                        .map(serde_json::value::RawValue::get)
                        .unwrap_or_else(|| reply.text());
                    let (text, loop_window) = sanitize_reply_text(candidate);
                    if let Some(window) = loop_window {
                        let note = format!("repetition loop detected in response tail: {window}");
                        eprintln!("app: wiring: rep::Guard tripped: {note}");
                        if let (Some(cache), Some(parts)) = (&self.cache, &parts) {
                            let mut guard = match cache.lock() {
                                Ok(guard) => guard,
                                Err(poisoned) => poisoned.into_inner(),
                            };
                            if let Err(err) = guard.record_failed(req.kind.as_str(), parts, &note) {
                                eprintln!("app: wiring: judge cache failed write failed: {err}");
                            }
                        }
                        return Err(Loud {
                            kind: Kind::JsonCallError,
                            note,
                        });
                    }
                    if let (Some(cache), Some(parts)) = (&self.cache, &parts) {
                        let mut guard = match cache.lock() {
                            Ok(guard) => guard,
                            Err(poisoned) => poisoned.into_inner(),
                        };
                        if let Err(err) = guard.record_ok(req.kind.as_str(), parts, &text) {
                            eprintln!("app: wiring: judge cache ok write failed: {err}");
                        }
                    }
                    Ok(kernel::schema::port::Reply { text })
                }
                Err(loud) => {
                    if let (Some(cache), Some(parts)) = (&self.cache, &parts) {
                        let mut guard = match cache.lock() {
                            Ok(guard) => guard,
                            Err(poisoned) => poisoned.into_inner(),
                        };
                        if let Err(err) = guard.record_failed(req.kind.as_str(), parts, &loud.note)
                        {
                            eprintln!("app: wiring: judge cache failed write failed: {err}");
                        }
                    }
                    Err(loud)
                }
            }
        })
    }
}

impl Ask for &Asker {
    fn ask<'a>(&'a self, req: &'a Request) -> Pending<'a> {
        (**self).ask(req)
    }
}

/// 轻量录制/回放 `Ask` 装饰器（封装 `llm::cassette::Cassette`）。
///
/// - `Record` 模式：转发底层 `Ask`，按确定性请求哈希记录 `Ok(reply)` / `Err(note)`；
/// - `Replay` 模式：零网络、严格按顺序与请求哈希回放历史响应（绝不调用底层 `inner`）；
/// - `Off` 模式：直接透传底层 `Ask`。
#[derive(Debug)]
pub struct CassetteAsk<A> {
    inner: A,
    cassette: llm::cassette::Cassette,
}

/// 可选磁带线上身份源：默认未捕获；[`Asker`] 交出覆盖模型与 effort / seed。
pub trait CassetteWireSource {
    /// 已捕获的线上身份；非 `Asker` 端口返回 `None`。
    fn cassette_wire_source(&self) -> Option<llm::cassette::WireIdentity> {
        None
    }
}

impl CassetteWireSource for Asker {
    fn cassette_wire_source(&self) -> Option<llm::cassette::WireIdentity> {
        Some(self.wire_identity())
    }
}

impl CassetteWireSource for &Asker {
    fn cassette_wire_source(&self) -> Option<llm::cassette::WireIdentity> {
        Some(self.wire_identity())
    }
}

impl CassetteWireSource for &mut Asker {
    fn cassette_wire_source(&self) -> Option<llm::cassette::WireIdentity> {
        Some(self.wire_identity())
    }
}

impl<A> CassetteAsk<A> {
    /// 以录制模式包装底层端口。
    #[must_use]
    pub fn record(inner: A, cassette: llm::cassette::Cassette) -> Self
    where
        A: CassetteWireSource,
    {
        if let Some(wire) = inner.cassette_wire_source() {
            cassette.set_wire_identity(wire);
        }
        Self { inner, cassette }
    }

    /// 以回放模式包装占位端口。
    #[must_use]
    pub fn replay(inner: A, cassette: llm::cassette::Cassette) -> Self {
        Self { inner, cassette }
    }

    /// 从 JSONL 磁带文件加载并构造回放端口。
    ///
    /// # Errors
    ///
    /// 读取或解析磁带文件失败时返回 `llm::cassette::CassetteError`。
    pub fn from_replay_file(inner: A, path: &Path) -> Result<Self, llm::cassette::CassetteError> {
        let cassette = llm::cassette::Cassette::load_jsonl(path)?;
        Ok(Self { inner, cassette })
    }

    /// 借出底层 `Cassette` 句柄（供查询模式/条数/游标）。
    #[must_use]
    pub fn cassette(&self) -> &llm::cassette::Cassette {
        &self.cassette
    }

    /// 将录制内容原子写入 JSONL 文件。
    ///
    /// # Errors
    ///
    /// 写盘失败时返回 `llm::cassette::CassetteError`。
    pub fn save_jsonl(&self, path: &Path) -> Result<(), llm::cassette::CassetteError> {
        self.cassette.save_jsonl(path)
    }

    /// 计算请求的确定性 64-bit FNV-1a 十六进制哈希（未捕获线上身份时用 `req.model`）。
    #[must_use]
    pub fn request_hash(req: &Request) -> String {
        Self::request_hash_with(req, &llm::cassette::WireIdentity::default())
    }

    /// 按线上身份计算请求哈希：覆盖模型优先于 `req.model`，并纳入 effort / seed。
    #[must_use]
    pub fn request_hash_with(req: &Request, wire: &llm::cassette::WireIdentity) -> String {
        let model = wire.model.as_deref().unwrap_or(req.model.as_str());
        let (effort, seed) = if wire.captured {
            (wire.reasoning_effort.as_deref(), wire.seed)
        } else {
            (None, None)
        };
        llm::cassette::hash_wire_request(
            model,
            req.kind.as_str(),
            &req.system,
            &req.user,
            req.schema_json.as_deref(),
            req.temperature,
            effort,
            seed,
        )
    }

    fn request_hash_now(&self, req: &Request) -> String {
        Self::request_hash_with(req, &self.cassette.wire_identity())
    }
}

impl<A: Ask> Ask for CassetteAsk<A> {
    fn ask<'a>(&'a self, req: &'a Request) -> Pending<'a> {
        Box::pin(async move {
            match self.cassette.mode() {
                llm::cassette::CassetteMode::Off => self.inner.ask(req).await,
                llm::cassette::CassetteMode::Record => {
                    let req_hash = self.request_hash_now(req);
                    match self.inner.ask(req).await {
                        Ok(reply) => {
                            if let Err(err) =
                                self.cassette.record_reply(&req_hash, reply.text.as_str())
                            {
                                tracing::warn!(error = %err, "cassette failed to record reply");
                            }
                            Ok(reply)
                        }
                        Err(loud) => {
                            if let Err(err) =
                                self.cassette.record_error(&req_hash, loud.note.as_str())
                            {
                                tracing::warn!(error = %err, "cassette failed to record error");
                            }
                            Err(loud)
                        }
                    }
                }
                llm::cassette::CassetteMode::Replay => {
                    let req_hash = self.request_hash_now(req);
                    match self.cassette.replay(&req_hash) {
                        Ok(Ok(text)) => Ok(kernel::schema::port::Reply { text }),
                        Ok(Err(note)) => Err(Loud {
                            kind: Kind::JsonCallError,
                            note,
                        }),
                        Err(err) => Err(Loud {
                            kind: Kind::JsonCallError,
                            note: format!("cassette replay error: {err}"),
                        }),
                    }
                }
            }
        })
    }
}

/// 构造判定端口（默认启用 5 次/30s 熔断器与无正文 `UsageEvent` 观测）。
pub fn llm_ask_port(cfg: &Config) -> Result<Asker, llm::error::Error> {
    Client::new(cfg.clone()).map(|client| {
        let inner = client.with_circuit_breaker(llm::transport::CircuitConfig::new(
            5,
            Duration::from_secs(30),
        ));
        inner.enable_usage_observation();
        Asker {
            inner,
            model_override: None,
            cache: None,
        }
    })
}

/// 若 `judge_cache.jsonl` 体积超过 `max_cache_mb`（MiB；`0` = 不限），则轮转为 `<path>.bak`（覆盖旧 `.bak`）。
///
/// 返回 `Ok(true)` 表示已轮转；`Ok(false)` 表示未达上限或文件不存在。
///
/// # Errors
///
/// 读取元数据、清理旧 `.bak` 或重命名失败时返回 `std::io::Error`。
pub fn rotate_judge_cache_if_oversized(
    path: &Path,
    max_cache_mb: u64,
) -> Result<bool, std::io::Error> {
    if max_cache_mb == 0 || !path.is_file() {
        return Ok(false);
    }
    let limit_bytes = max_cache_mb.saturating_mul(1024 * 1024);
    let len = std::fs::metadata(path)?.len();
    if len <= limit_bytes {
        return Ok(false);
    }
    let mut bak_name = path
        .file_name()
        .map(|s| s.to_os_string())
        .unwrap_or_default();
    bak_name.push(".bak");
    let bak_path = path.with_file_name(bak_name);
    if bak_path.exists() {
        std::fs::remove_file(&bak_path)?;
    }
    std::fs::rename(path, &bak_path)?;
    tracing::info!(
        path = %path.display(),
        backup = %bak_path.display(),
        size_bytes = len,
        limit_bytes,
        "rotated oversized judge cache"
    );
    Ok(true)
}

/// decon 域那本降级账（cap 缺省 `LEDGER_TAIL_CAP`）。
#[must_use]
pub fn decon_ledger() -> kernel::schema::port::Ledger {
    kernel::schema::port::Ledger::new()
}

/// 降级出口的严格度开关：`DEGRADE_STRICT` 的**唯一注入点**。
///
/// 本件**不持账本**：出口的 `sink` 形参由调用方给（世界域那本在 `World.sink`，decon 域那本由
/// [`decon_ledger`] 造），故「一次调用只写一本账」的口径不受影响，也不构造第三本账。
#[derive(Debug)]
pub struct Gate {
    /// 严格模式：`true` ⇒ 走 `mind::adapter::degrade::strict`。
    strict: bool,
}

impl Gate {
    /// 由启动期读数构造（调用点把 `config::degrade_strict()` 的结果原样传进来）。
    #[must_use]
    pub fn new(strict: bool) -> Self {
        Self { strict }
    }

    /// 严格度读数（诊断面只读出口，供调用方在日志 / 测试里核对注入是否生效）。
    #[must_use]
    pub fn strict(&self) -> bool {
        self.strict
    }

    /// 按注入的严格度选出口：两态都把 `kind` / `ctx` / `note` 三键记进同一本账。
    ///
    /// - `strict == false` ⇒ `mind::adapter::degrade::degrade_with`：记一笔、恒 `Ok(())`。
    /// - `strict == true` ⇒ `mind::adapter::degrade::strict`：先出声再 `Sink::fail`，
    ///   把该笔 [`Loud`] 原样上抛。
    ///
    /// 两态记账的三键逐字相同，差别只在返回型——故调用方按 `Err` 是否出现判别。
    ///
    /// # Errors
    ///
    /// 严格态下恒返回 [`Sink::fail`] 给出的 [`Loud`]；非严格态不产出错误。
    pub fn gate(
        &self,
        sink: &mut dyn Sink,
        kind: Kind,
        ctx: Ctx<'_>,
        note: &str,
    ) -> Result<(), Loud> {
        if self.strict {
            mind::adapter::degrade::strict(sink, kind, ctx, note)
        } else {
            mind::adapter::degrade::degrade_with(sink, kind, ctx, note)
        }
    }
}

/// 响应文本清洗：先剥除 `<think>...</think>`（含截断思考段），再剥除 Markdown 代码围栏，
/// 最后运行复读熔断检测。
///
/// 返回 `(清洗后文本, 命中的复读尾窗)`；`None` 表示未触发复读熔断。
#[must_use]
pub fn sanitize_reply_text(text: &str) -> (String, Option<String>) {
    let without_think = llm::rep::strip_think(text);
    let cleaned = llm::parse::strip_fence(without_think.trim()).to_string();
    // 完整应答按尾窗长度立即检测（流式缺省 1500 字会放过短复读死循环）。
    let mut guard = llm::rep::Guard::new(Some(kernel::schema::tuning::REP_WINDOW));
    let tripped = guard.check(&cleaned);
    (cleaned, tripped)
}

pub use crate::pipeline::{
    AgentEval, augment_persona_from_psyche, evolve_persona_jung, persona_axis_templates,
    project_agent_eval,
};

/// 建卡期世界观常态基线推导（`Model::BaselineDerive`；结果由 `pipeline::save_world_baseline` 持久化）。
pub async fn derive_world_baseline(
    port: &dyn Ask,
    era: &str,
    sink: &mut dyn Sink,
) -> mind::sim::worldmodel::Baseline {
    mind::sim::worldmodel::adapt_baseline(port, era, sink).await
}

/// 多世界并存的构造面：三字段固定（§11.15.8 签名块，
/// `refactor-spec-v2/10-能力-画面组合根与门禁.md:384`-`:388`；`Args` 不加第四字段，端口走
/// [`build_world`] 的形参）。
#[derive(Debug)]
pub struct Args {
    /// 运行目录（三流件与状态仓、装配件的落点）。
    pub run_dir: PathBuf,
    /// 随机总账的种子（负数 ⇒ [`Error::Config`]，见 [`build_world`]）。
    pub seed: i64,
    /// 八段业务配置的装配期快照（按值传进 `Spec`）。
    pub config: Snapshot,
}

/// 装配一个 owned `World`（端口走形参）。
///
/// - `af_world_path` = `run_dir/af_world.yaml`；缺档由 `World::new` 以 `Worldview` 拒收。
/// - `run_dir` = `&args.run_dir`（不存在则先 `create_dir_all`；建不出 ⇒ `Io`）。
/// - `seed` = `args.seed` 转 `u64`；负数 ⇒ `Error::Config(world::mech::config::Error::BadValue
///   { key: "seed", why: world::mech::Config::OutOfRange { key: "seed" } })`。
/// - `llm` = 形参（无内置假 LLM）。
/// - `places` / `cards` / `light_obs` = 由 `run_dir` 下的装配件读出（文件名口径见模块头注）；
///   空表由 `World::new` 的 `EmptyPlaces` / `NoCards` 拒收（`TooManyCards` 已于 2026-12-15 撤销）。
/// - `cfg` = `args.config.clone()`（`Snapshot: Clone`，按值传入）。
///
/// 随机源登记：先以 `Registry::register(args.seed, SITE)` 登记一次，失败面折 `Error::Seed`
/// （`SeedReuse` 的归属是 `kernel::engine::rng_book::Error`，不在本枚举新增变体）。
///
/// 生命周期口径：规格签名块逐字写 `<'a>` + `llm: &'a dyn Ask`（`'a` 只出现在这一个入参上，
/// 语义上与省略等价）；保留字面形式以免与规格签名块失配，故就地豁免 `needless_lifetimes`。
#[expect(
    clippy::needless_lifetimes,
    reason = "specs/app.md §3 逐字写 build_world<'a>(args: &Args, llm: &'a dyn Ask)"
)]
pub fn build_world<'a>(args: &Args, llm: &'a dyn Ask) -> Result<World, Error> {
    let mut registry = kernel::engine::rng_book::Registry::default();
    build_world_with_registry(args, llm, &mut registry)
}

/// 装配一个 owned `World`，并使用调用方持有的共享 [`Registry`](kernel::engine::rng_book::Registry)
/// 拦截跨世界同 `seed` 复用。
pub fn build_world_with_registry(
    args: &Args,
    llm: &dyn Ask,
    registry: &mut kernel::engine::rng_book::Registry,
) -> Result<World, Error> {
    std::fs::create_dir_all(&args.run_dir)
        .map_err(|_| Error::Assemble(world::asm::world::Error::Io))?;
    // let-else：负数种子不是合法 u64（不用 `as` 截断，`rewrite/RUST-FEATURES.md:171`）。
    let Ok(seed) = u64::try_from(args.seed) else {
        return Err(seed_out_of_range());
    };
    // 装配期登记一次：同 seed 二次登记时 `register` 自身即 `Err(SeedReuse { .. })`，
    // 经 `#[from]` 折进 `Error::Seed`（不新增变体）。
    registry.register(args.seed, SITE)?;

    let places = load_places(&args.run_dir)?;
    let (cards, opening_assets, opening_factions, opening_items) =
        load_cards_with_extras(&args.run_dir)?;
    let light = load_light(&args.run_dir)?;
    let af_world_path = args.run_dir.join(AF_WORLD_FILE);

    let spec = Spec {
        af_world_path: &af_world_path,
        run_dir: &args.run_dir,
        seed,
        llm,
        places: &places,
        cards: &cards,
        light_obs: light.as_deref(),
        cfg: args.config.clone(),
    };
    let opening: Vec<(String, i64, i64, i64)> = opening_assets
        .into_iter()
        .map(|(name, assets)| (name, assets.money, assets.food, assets.material))
        .collect();
    // 开局入账走装配事务：失败时 `World` 清掉本次流件，重试不会命中 Reentrant。
    let mut world = World::new_with_opening_assets(&spec, &opening).map_err(Error::Assemble)?;
    for (name, faction) in opening_factions {
        world.set_agent_faction(&name, &faction);
    }
    world.seed_faction_stances();
    for item in opening_items {
        world
            .create_item(
                &item.id,
                &item.name,
                Some(item.owner.as_str()),
                item.location.as_deref(),
                false,
                &item.tags,
            )
            .map_err(Error::Assemble)?;
    }
    Ok(world)
}

/// 负数种子的失败面。
fn seed_out_of_range() -> Error {
    Error::Config(world::mech::config::Error::BadValue {
        key: "seed",
        why: world::mech::Config::OutOfRange { key: "seed" },
    })
}

/// 地点表：缺档 ⇒ 空表（交给装配入口以 `EmptyPlaces` 拒收）。
fn load_places(dir: &Path) -> Result<Vec<String>, Error> {
    let Some(raw) = read_optional(dir, PLACES_FILE)? else {
        return Ok(Vec::new());
    };
    yaml_serde::from_str::<Vec<String>>(&raw)
        .map_err(|_| Error::Assemble(world::asm::world::Error::Worldview))
}

/// 角色卡表：缺档 ⇒ 空表（交给装配入口以 `NoCards` 拒收）。
fn load_cards(dir: &Path) -> Result<Vec<Card>, Error> {
    Ok(load_cards_with_extras(dir)?.0)
}

/// `load_cards_with_extras` 返回的三元组别名（消除 `clippy::type_complexity`）。
type LoadedCards = (
    Vec<Card>,
    Vec<(String, OpeningAssets)>,
    Vec<(String, String)>,
    Vec<OpeningItem>,
);

/// 读取角色卡表及可选开局资产与阵营（`cards.yaml` 的 `assets` / `faction`）。
fn load_cards_with_extras(dir: &Path) -> Result<LoadedCards, Error> {
    let Some(raw) = read_optional(dir, CARDS_FILE)? else {
        return Ok((Vec::new(), Vec::new(), Vec::new(), Vec::new()));
    };
    let actors: Vec<Actor> = yaml_serde::from_str(&raw)
        .map_err(|_| Error::Assemble(world::asm::world::Error::Worldview))?;
    let mut cards = Vec::with_capacity(actors.len());
    let mut opening = Vec::new();
    let mut factions = Vec::new();
    let mut items = Vec::new();
    for actor in actors {
        if let Some(assets) = actor.assets {
            if assets.money < 0 || assets.food < 0 || assets.material < 0 {
                return Err(Error::Config(world::mech::config::Error::BadValue {
                    key: "cards.assets",
                    why: world::mech::Config::OutOfRange {
                        key: "cards.assets",
                    },
                }));
            }
            if assets.money > 0 || assets.food > 0 || assets.material > 0 {
                opening.push((actor.name.clone(), assets));
            }
        }
        if let Some(faction) = actor.faction
            && !faction.trim().is_empty()
        {
            factions.push((actor.name.clone(), faction));
        }
        for (idx, raw_item) in actor.items.into_iter().enumerate() {
            let name = raw_item.name.trim().to_string();
            if name.is_empty() {
                continue;
            }
            let id = raw_item
                .id
                .as_deref()
                .map(str::trim)
                .filter(|id| !id.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| format!("{}-{idx}", actor.name));
            items.push(OpeningItem {
                id,
                name,
                owner: actor.name.clone(),
                location: raw_item.location.or_else(|| actor.location.clone()),
                tags: raw_item.tags,
            });
        }
        cards.push(Card {
            name: actor.name,
            persona: actor.persona,
            location: actor.location,
        });
    }
    Ok((cards, opening, factions, items))
}

/// 书载光线观察行表：缺档 ⇒ `None`（= 零行）；在档则整表交出，逐行校验由装配入口做。
fn load_light(dir: &Path) -> Result<Option<Vec<Row>>, Error> {
    let Some(raw) = read_optional(dir, LIGHT_FILE)? else {
        return Ok(None);
    };
    let rows: Vec<Light> = yaml_serde::from_str(&raw)
        .map_err(|_| Error::Assemble(world::asm::world::Error::Worldview))?;
    Ok(Some(
        rows.into_iter()
            .map(|row| Row {
                text: row.text,
                char_start: row.char_start,
            })
            .collect(),
    ))
}

/// 读一份可选装配件：不在档 ⇒ `Ok(None)`；在档但读不出（含非 UTF-8，严格解码）⇒ `Io`。
fn read_optional(dir: &Path, name: &str) -> Result<Option<String>, Error> {
    let path = dir.join(name);
    if !path.is_file() {
        return Ok(None);
    }
    std::fs::read_to_string(&path)
        .map(Some)
        .map_err(|_| Error::Assemble(world::asm::world::Error::Io))
}

/// 角色卡装配件的行形（`{name, persona, location?}`；待定口径见模块头注第 1 条）。
#[derive(Debug, serde::Deserialize)]
struct Actor {
    /// 角色名。
    name: String,
    /// 画像面（L1 的八字段闭集）。
    persona: Persona,
    /// 初始落位（可选）：证据推导或作者指定；缺席即不落位。
    #[serde(default)]
    location: Option<String>,
    /// 开局资产（可选）：`{ money, food, material }`，建档后经 `economy::Deps::transact("import", ...)` 入账。
    #[serde(default)]
    assets: Option<OpeningAssets>,
    /// 所属阵营（可选）：用于社交信任度同阵营加成/异阵营摩擦。
    #[serde(default)]
    faction: Option<String>,
    /// 开局具名物品（可选）。
    #[serde(default)]
    items: Vec<CardItem>,
}

/// 角色卡上的一件开局物品。
#[derive(Debug, Default, serde::Deserialize)]
struct CardItem {
    /// 物品 id；缺席时由角色名与序号生成。
    #[serde(default)]
    id: Option<String>,
    /// 物品名。
    #[serde(default)]
    name: String,
    /// 初始地点；缺席时跟随角色落位。
    #[serde(default)]
    location: Option<String>,
    /// 标签。
    #[serde(default)]
    tags: Vec<String>,
}

/// 装配期要写入世界的开局物品。
struct OpeningItem {
    id: String,
    name: String,
    owner: String,
    location: Option<String>,
    tags: Vec<String>,
}

/// 角色卡可选开局资产配置。
#[derive(Debug, Default, serde::Deserialize)]
struct OpeningAssets {
    /// 初始现金。
    #[serde(default)]
    money: i64,
    /// 初始粮食。
    #[serde(default)]
    food: i64,
    /// 初始物料。
    #[serde(default)]
    material: i64,
}

/// 光线观察装配件的行形（`{text, char_start}`；`world::asm::world::Row` 自身不带
/// `Deserialize`，故本件做一层投影，不另立跨 crate 的第二份行型）。
#[derive(Debug, serde::Deserialize)]
struct Light {
    /// 书载光线观察文本（闭集 `{"天黑", "天亮"}` 的校验在装配入口）。
    text: String,
    /// 该行在原文中的起始字符位。
    char_start: usize,
}

/// 组合根的错误面：三个既有 `#[from]` 变体（`refactor-spec-v2/01-契约与错误面.md:236` 逐字）
/// **外加**三个**进程面**变体（`refactor-spec-v2/specs/app.md:66` 的 F9 条：进程编排用例以
/// `support::assert_matches!` 断言 `Spawn` / `NotReady` / `Stop`）。
///
/// 三个既有变体各自承载一个真实因果：装配面失败（`world_asm`）、随机源登记失败
/// （`kernel::engine::rng_book`）、配置面失败（`world::mech::config`）。**既有三变体一字不改**，
/// 也不塞入 novel / kernel_store 的错误（它们由被调 crate 的类型直接承载）。禁 `Other(String)`
/// 兜底。
///
/// 增补的三个进程面变体：`Spawn`（拉起阶段 IO 失败）、`NotReady`（就绪预算耗尽）、`Stop`
/// （终止阶段 IO 失败）。三者都是**启动期 / 关闭期**的失败 ⇒ 退出码走 `Exit::Failure`
/// （`Class::Runtime` ⇒ 1），不进 `Exit::Config`。它们与「把 `llm_client` 传输失败塞进本
/// 枚举」是两件事——控制面卸载的失败由被调 crate 的 `llm::error::Error` 直接承载
/// （见 [`unload_models`]）。
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// 世界装配面失败（`world::asm::world::Error` 的八个单元变体原样承载）。
    #[error("world assembly failed: {0}")]
    Assemble(#[from] world::asm::world::Error),
    /// 随机源登记失败（同 seed 二次登记 ⇒ `SeedReuse { seed, first_site }`）。
    #[error("random source registration failed: {0}")]
    Seed(#[from] kernel::engine::rng_book::Error),
    /// 配置面失败（负数种子也折进这里，见 [`build_world`]）。
    #[error("config face rejected: {0}")]
    Config(#[from] world::mech::config::Error),
    /// 拉起推理服务进程失败（程序不存在 / 不可执行 / 无权限）。
    #[error("spawn inference service failed: {source}")]
    Spawn {
        /// `spawn` 阶段的原始 IO 错误。
        source: std::io::Error,
    },
    /// 就绪预算耗尽仍未收到 `/health` 的成功应答。
    #[error("inference service not ready after {elapsed_s}s")]
    NotReady {
        /// 预算耗尽时的已耗秒数。
        elapsed_s: u64,
    },
    /// 终止推理服务进程失败（`kill` / `wait` 阶段的 IO 失败）。
    #[error("stop inference service failed: {source}")]
    Stop {
        /// `kill` / `wait` 阶段的原始 IO 错误。
        source: std::io::Error,
    },
}

// —— 进程编排面（启动三段 / 关闭三段；调用点在 `app::main`，见 `refactor-spec-v2/specs/app.md:104`）——

/// 探针节奏常量（健康探针采样间隔 / 连续失败阈值 / 显存采样间隔）、**两档预算**
/// （启动期就绪预算 / 运行期单次探针预算）与**控制面卸载预算**的定义点都在
/// `kernel::schema::tuning`（`refactor-spec-v2/02-crate与目标文件.md:17`「数值可调项单源」）。
///
/// 本处只做**路径再导出**：既有引用路径 `app::wiring::HEALTH_PROBE_INTERVAL_S` 等不变，
/// 定义点与文档正文见 [`kernel::schema::tuning`]。
///
/// 三档预算**不得互相顶替**（`arch-flint.md` **R11** 锚点）：[`LLM_CLIENT_READY_BUDGET_S`] 是
/// **启动期就绪预算**（等 `/health` 首次应答），[`LLM_CLIENT_PROBE_BUDGET_S`] 是**运行期单次
/// 健康探针**的预算（客户端侧），[`UNLOAD_BUDGET`] 是**控制面卸载**的等待上限。
pub use kernel::schema::tuning::{
    HEALTH_FAIL_STREAK, HEALTH_PROBE_INTERVAL_S, LLM_CLIENT_PROBE_BUDGET_S,
    LLM_CLIENT_READY_BUDGET_S, UNLOAD_BUDGET, VRAM_PROBE_INTERVAL_S,
};

/// 拉起推理服务进程（M9 · 启动序第①段）。
///
/// # Errors
///
/// `spawn` 阶段的 IO 失败（程序不存在 / 不可执行 / 无权限）⇒ `Error::Spawn`。
pub fn spawn_inference(spec: &Inference) -> Result<Child, Error> {
    let mut cmd = Process::new(&spec.program);
    cmd.args(&spec.args);
    cmd.spawn().map_err(|source| Error::Spawn { source })
}

/// 启动期就绪轮询间隔：短于运行期健康探针的 [`HEALTH_PROBE_INTERVAL_S`]。
const READY_POLL_INTERVAL: Duration = Duration::from_millis(250);

/// 等 `/health` 就绪（M9 · 启动序第②段）。
///
/// 成功条件：`/health` 解码成功且 `loaded == true`。若应答带 `model`，本入口不核对模型 id
/// （模型核对走 [`await_inference_ready`]）。
///
/// # Errors
///
/// 预算耗尽仍未就绪 ⇒ `Error::NotReady`（载荷是已耗秒数）。
pub async fn await_ready(t: &Transport, budget: Duration) -> Result<(), Error> {
    await_ready_inner(t, budget, None, None).await
}

/// 等推理子进程就绪：核对 `loaded` 与可选 `model`，并在子进程提前退出时立刻失败。
///
/// # Errors
///
/// 预算耗尽、模型未装入、模型 id 不符或子进程已退出 ⇒ `Error::NotReady`。
pub async fn await_inference_ready(
    t: &Transport,
    budget: Duration,
    expected_model: &str,
    child: &mut Child,
) -> Result<(), Error> {
    await_ready_inner(t, budget, Some(expected_model), Some(child)).await
}

/// 就绪等待内核：短间隔轮询，失败不睡运行期 30s 探针周期。
async fn await_ready_inner(
    t: &Transport,
    budget: Duration,
    expected_model: Option<&str>,
    mut child: Option<&mut Child>,
) -> Result<(), Error> {
    let started = std::time::Instant::now();
    loop {
        if let Some(proc) = child.as_deref_mut()
            && child_exited(proc)
        {
            return Err(Error::NotReady {
                elapsed_s: started.elapsed().as_secs(),
            });
        }
        if let Ok(health) = t.health().await
            && health_is_ready(&health, expected_model)
        {
            return Ok(());
        }
        let elapsed = started.elapsed();
        if elapsed >= budget {
            return Err(Error::NotReady {
                elapsed_s: elapsed.as_secs(),
            });
        }
        let remaining = budget - elapsed;
        let nap = READY_POLL_INTERVAL.min(remaining);
        tokio::time::sleep(nap).await;
    }
}

/// `/health` 是否表示模型已装入；若给出期望模型且应答带 `model`，二者必须一致。
fn health_is_ready(health: &llm::transport::Health, expected_model: Option<&str>) -> bool {
    if !health.loaded {
        return false;
    }
    match (expected_model, health.model.as_deref()) {
        (Some(want), Some(got)) => want == got,
        _ => true,
    }
}

/// 子进程是否已退出（查询失败按仍在运行处理，交给后续 `/health` 与预算收口）。
fn child_exited(child: &mut Child) -> bool {
    matches!(child.try_wait(), Ok(Some(_)))
}

/// 核对 `strata.toml` 客户端端点/模型与 `inference.toml` 拉起参数。
///
/// `inference.args` 里若出现 `--host` / `--port` / `--model`（含 `--flag=value`），必须与
/// strata 的 host、port、`[model].name` 一致；未出现的旗标不强制。
///
/// # Errors
///
/// 读不到 `strata.toml` 的 host，或已出现的旗标与 strata 不一致。
pub fn cross_check_strata_and_inference(
    config_dir: &Path,
    strata: &llm::client::Config,
    model_name: &str,
    spec: &Inference,
) -> Result<(), String> {
    let host = strata_client_host(config_dir)?;
    if let Some(got) = inference_flag_value(&spec.args, "--host")
        && got != host
    {
        return Err(format!(
            "inference --host {got} disagrees with strata host {host}"
        ));
    }
    if let Some(got) = inference_flag_value(&spec.args, "--port") {
        let parsed: u16 = got
            .parse()
            .map_err(|_| format!("inference --port {got} is not a valid port"))?;
        if parsed != strata.port() {
            return Err(format!(
                "inference --port {parsed} disagrees with strata port {}",
                strata.port()
            ));
        }
    }
    if let Some(got) = inference_flag_value(&spec.args, "--model")
        && got != model_name
    {
        return Err(format!(
            "inference --model {got} disagrees with strata model {model_name}"
        ));
    }
    Ok(())
}

/// 从 `config_dir/strata.toml` 读取 `[client].host`（`llm::client::Config` 不公开 host 字段）。
fn strata_client_host(config_dir: &Path) -> Result<String, String> {
    let path = config_dir.join("strata.toml");
    let text = std::fs::read_to_string(&path)
        .map_err(|err| format!("read strata.toml for endpoint check: {err}"))?;
    let doc: toml::Table = toml::from_str(&text)
        .map_err(|err| format!("parse strata.toml for endpoint check: {err}"))?;
    doc.get("client")
        .and_then(toml::Value::as_table)
        .and_then(|client| client.get("host"))
        .and_then(toml::Value::as_str)
        .map(str::trim)
        .filter(|host| !host.is_empty())
        .map(str::to_string)
        .ok_or_else(|| "strata.toml missing [client].host".to_string())
}

/// 读取 `--flag value` 或 `--flag=value`。
fn inference_flag_value<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    let eq = format!("{flag}=");
    let mut idx = 0;
    while idx < args.len() {
        if args[idx] == flag {
            return args.get(idx + 1).map(String::as_str);
        }
        if let Some(rest) = args[idx].strip_prefix(&eq) {
            return Some(rest);
        }
        idx += 1;
    }
    None
}

/// 终止推理服务进程并回收（M9 · 关闭序第③段）。
///
/// # Errors
///
/// `kill` / `wait` 阶段的 IO 失败 ⇒ `Error::Stop`。
pub fn stop_inference(child: &mut Child) -> Result<(), Error> {
    if child
        .try_wait()
        .map_err(|source| Error::Stop { source })?
        .is_none()
    {
        child.kill().map_err(|source| Error::Stop { source })?;
    }
    child.wait().map_err(|source| Error::Stop { source })?;
    Ok(())
}

/// 控制面卸载（M9 · 关闭序第①段）：`POST <control>/models/unload`，等 `Ok`。
///
/// **失败面**：本函数的失败由被调 crate 的 `llm::error::Error` **直接承载**，**不**塞进
/// 本模块的 [`Error`]（本模块的 `Error` 只承载装配 / 随机源 / 配置 / 三个进程面变体）。
/// 调用点据此**打印后继续**关闭序的后两段（drop 客户端 → 终止进程）——卸载失败不应让
/// 子进程泄漏。
///
/// # Errors
///
/// 客户端侧的控制面失败（协议级等待超出 [`UNLOAD_BUDGET`] ⇒ 客户端的 `QueueBudget`）原样上抛。
pub async fn unload_models(t: &Transport, instance_id: &str) -> Result<(), llm::error::Error> {
    t.model_unload(instance_id).await.map(|_health| ())
}

/// 健康探针（M9 · 启动序第③段）：只采样与广播，不记账。
///
/// 采样按 [`HEALTH_PROBE_INTERVAL_S`] 秒的 `tokio::time::interval` 走（首拍立即触发，便于
/// 启动期尽快得到一次快照）；receiver 全部丢弃即停表。
pub fn spawn_health_probe(t: Transport) -> tokio::sync::watch::Receiver<Health> {
    let (tx, rx) = tokio::sync::watch::channel(Health::Unknown);
    // 句柄不绑定：`JoinHandle` 丢弃即分离（detach），探针的生命周期只由 receiver 的存活决定
    // （receiver 全丢 ⇒ `send` 失败 ⇒ 循环退出）。
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_secs(HEALTH_PROBE_INTERVAL_S));
        let mut streak: u8 = 0;
        loop {
            ticker.tick().await;
            match t.health().await {
                Ok(health) if health.loaded => {
                    streak = 0;
                    if tx.send(Health::Ok).is_err() {
                        break;
                    }
                }
                Ok(_) | Err(_) => {
                    // 连续失败数在 `HEALTH_FAIL_STREAK` 处饱和：快照的最大连续失败数就是它，
                    // 第三次连续失败后读到的正是 `Unhealthy { consecutive: 3 }`。
                    //
                    // 失败原因不入日志：树级门禁禁「`Err(..)` 分支体内出现 `tracing::debug!`」，
                    // 健康快照本身就是这条失败的出口。
                    streak = streak.saturating_add(1).min(HEALTH_FAIL_STREAK);
                    if tx
                        .send(Health::Unhealthy {
                            consecutive: streak,
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            }
        }
    });
    rx
}

/// 显存采样：按 [`VRAM_PROBE_INTERVAL_S`] 秒的 interval 调一次显存保留量端点。
pub fn spawn_vram_probe(t: Transport) -> tokio::task::JoinHandle<()> {
    let (handle, _rx) = spawn_vram_probe_watch(t);
    handle
}

/// 显存采样（带 `watch::Receiver<Option<u64>>` 读数出口，供主循环追踪峰值与高水位告警）。
///
/// 广播值为服务端返回的 `reserve_mib`（MiB）；失败拍不覆盖既有读数。
pub fn spawn_vram_probe_watch(
    t: Transport,
) -> (
    tokio::task::JoinHandle<()>,
    tokio::sync::watch::Receiver<Option<u64>>,
) {
    let (tx, rx) = tokio::sync::watch::channel(None);
    let handle = tokio::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_secs(VRAM_PROBE_INTERVAL_S));
        loop {
            ticker.tick().await;
            // 成功拍才广播读数；失败拍本任务无事可做（不 panic、不降级、不退出）。
            if let Ok(vram) = t.vram_reserve(None).await {
                tracing::trace!(reserve_mib = ?vram.reserve_mib, "vram probe sampled");
                let _ = tx.send(vram.reserve_mib);
            }
        }
    });
    (handle, rx)
}

/// 将 `world::mech::agents` 落盘的数值焦虑值（`0.0..=1.0`）映射为 `material_pack::Anxiety` 四档闭集。
#[must_use]
pub fn anxiety_from_score(score: f64) -> kernel::schema::material_pack::Anxiety {
    use kernel::schema::material_pack::Anxiety;

    let ratio = if score.is_finite() {
        score.clamp(0.0, 1.0)
    } else {
        0.0
    };
    if ratio < 0.25 {
        Anxiety::Calm
    } else if ratio < 0.50 {
        Anxiety::Uneasy
    } else if ratio < 0.75 {
        Anxiety::Anxious
    } else {
        Anxiety::Panic
    }
}

/// 落盘活钟日序（`entries["clock"].day`）；缺档或缺键即 `None`（不编造 `0`）。
#[must_use]
pub fn live_clock_day(run_dir: &Path) -> Option<u32> {
    let store = kernel::store::state::Store::open_readonly(run_dir).ok()?;
    clock_day_from_snapshot(store.state())
}

/// 从快照活钟条目读日序。
fn clock_day_from_snapshot(snapshot: &kernel::schema::model::Snapshot) -> Option<u32> {
    let entry = snapshot.entries.get("clock")?;
    let day = entry.value.get("day")?;
    if day.is_null() {
        return None;
    }
    u32::try_from(day.as_u64()?).ok()
}

/// 把 `entries["clock"]` 的活 `turn` / `hour` / `tick` 盖到导出快照上。
///
/// 条目缺席时保持调用方快照。形状不合法时不在这里改写，交给 `pack_export` fail-closed。
fn overlay_live_clock_for_export(snapshot: &mut kernel::schema::model::Snapshot) {
    let Some(entry) = snapshot.entries.get("clock") else {
        return;
    };
    let Some(map) = entry.value.as_object() else {
        return;
    };
    let Some(turn) = map.get("turn").and_then(serde_json::Value::as_i64) else {
        return;
    };
    if turn < 0 {
        return;
    }
    let hour = match map.get("hour") {
        None | Some(serde_json::Value::Null) => None,
        Some(value) => {
            let Some(hour) = value.as_f64() else {
                return;
            };
            if !(0.0..=kernel::schema::tuning::HOURS_PER_DAY).contains(&hour) {
                return;
            }
            Some(hour)
        }
    };
    let tick = match map.get("tick") {
        None => 0,
        Some(value) => {
            let Some(tick) = value.as_i64() else {
                return;
            };
            if tick < 0 {
                return;
            }
            tick
        }
    };
    snapshot.turn = turn;
    snapshot.hour = hour;
    snapshot.tick = tick;
}

/// Export `<run_dir>/material_pack.json` from the persisted streams and state store.
///
/// Returns `Ok(None)` when `events.jsonl` has no events yet (so zero-event runs stay honest).
/// 未显式给日序时，从落盘活钟条目取 `day`。
///
/// # Errors
///
/// Returns a concise diagnostic string when streams/cards fail to open or pack validation fails.
pub fn export_material_pack(
    run_dir: &Path,
    ledger: &mut kernel::schema::port::Ledger,
) -> Result<Option<PathBuf>, String> {
    export_material_pack_with_day(run_dir, live_clock_day(run_dir), ledger)
}

/// Export `<run_dir>/material_pack.json` with an explicit authoritative world `day`.
///
/// # Errors
///
/// Returns a concise diagnostic string when streams/cards fail to open or pack validation fails.
pub fn export_material_pack_with_day(
    run_dir: &Path,
    day: Option<u32>,
    ledger: &mut kernel::schema::port::Ledger,
) -> Result<Option<PathBuf>, String> {
    let event_log =
        kernel::store::eventlog::Log::open(run_dir).map_err(|err| format!("open events: {err}"))?;
    let (events, ev_report) = event_log.scan_lenient();
    if ev_report.corrupt > 0 {
        let note = format!(
            "events.jsonl corrupt={} first_bad_byte_offset={:?}",
            ev_report.corrupt, ev_report.first_bad_byte_offset
        );
        tracing::warn!(run_dir = %run_dir.display(), %note, "corrupt rows skipped during pack export");
        ledger.degrade(
            Kind::StoreCorruptRow,
            Ctx {
                kind: kernel::schema::consts::Model::JudgeAgency,
                domain: Domain::Storygen,
                run_dir: Some(run_dir),
            },
            &note,
        );
    }
    if events.is_empty() {
        return Ok(None);
    }
    let atom_log =
        kernel::store::atomlog::Log::open(run_dir, kernel::schema::tuning::MAX_ATOMS_IN_MEMORY)
            .map_err(|err| format!("open atoms: {err}"))?;
    let (atoms, atom_report) = atom_log.scan_lenient();
    if atom_report.corrupt > 0 {
        let note = format!(
            "atoms.jsonl corrupt={} first_bad_byte_offset={:?}",
            atom_report.corrupt, atom_report.first_bad_byte_offset
        );
        tracing::warn!(run_dir = %run_dir.display(), %note, "corrupt rows skipped during pack export");
        ledger.degrade(
            Kind::StoreCorruptRow,
            Ctx {
                kind: kernel::schema::consts::Model::JudgeAgency,
                domain: Domain::Storygen,
                run_dir: Some(run_dir),
            },
            &note,
        );
    }
    let edges = atom_log.edges().to_vec();
    let state_store = kernel::store::state::Store::open(run_dir, atom_log.stream())
        .map_err(|err| format!("open state: {err}"))?;
    let cards = load_cards(run_dir).map_err(|err| format!("load cards: {err}"))?;
    let agent_rows = build_agent_rows(&cards, &state_store);
    // 即使 `pack_export` 会再盖一次 `entries["clock"]`，这里仍递活钟快照与活日序，
    // 避免把开仓冻结的 `turn = 0` / `day = None` 当成导出权威面。
    let mut world_state = state_store.state().clone();
    overlay_live_clock_for_export(&mut world_state);
    let day = day.or_else(|| clock_day_from_snapshot(&world_state));
    let inputs = kernel::store::pack_export::Inputs {
        run_dir,
        events: &events,
        atoms: &atoms,
        edges: &edges,
        world_state: &world_state,
        agent_rows: &agent_rows,
    };
    kernel::store::pack_export::export_pack_with_day(inputs, None, day, ledger)
        .map_err(|err| format!("export pack: {err}"))?;
    write_view_pack(run_dir, &cards).map_err(|err| format!("export view pack: {err}"))?;
    Ok(Some(run_dir.join(MATERIAL_PACK_FILE)))
}

/// 画面层只读导出：开局位置、移动记录。不改素材包契约。
fn write_view_pack(run_dir: &Path, cards: &[Card]) -> Result<(), String> {
    let opening_path = run_dir.join("opening.json");
    if !opening_path.exists() {
        let agents: Vec<serde_json::Value> = cards
            .iter()
            .map(|card| {
                serde_json::json!({
                    "name": card.name,
                    "alive": true,
                    "location": card.location.clone().unwrap_or_default(),
                })
            })
            .collect();
        let text = serde_json::to_string_pretty(&serde_json::json!({ "agents": agents }))
            .map_err(|err| err.to_string())?;
        std::fs::write(&opening_path, text).map_err(|err| err.to_string())?;
    }
    let moves_path = run_dir.join("moves.jsonl");
    let mut moves = Vec::new();
    if let Ok(raw) = std::fs::read_to_string(&moves_path) {
        for line in raw.lines() {
            if line.trim().is_empty() {
                continue;
            }
            if let Ok(value) = serde_json::from_str::<serde_json::Value>(line) {
                moves.push(value);
            }
        }
    }
    let opening: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(&opening_path).map_err(|err| err.to_string())?,
    )
    .map_err(|err| err.to_string())?;
    let pack = serde_json::json!({
        "agents": opening.get("agents").cloned().unwrap_or(serde_json::json!([])),
        "moves": moves,
    });
    let text = serde_json::to_string_pretty(&pack).map_err(|err| err.to_string())?;
    std::fs::write(run_dir.join("view_pack.json"), text).map_err(|err| err.to_string())?;
    Ok(())
}

/// 记下一次成功移动，供画面回放。
pub fn append_view_move(
    run_dir: &Path,
    turn: u32,
    who: &str,
    from: &str,
    to: &str,
) -> Result<(), String> {
    use std::io::Write as _;
    let line = serde_json::json!({
        "turn": turn,
        "who": who,
        "from": from,
        "to": to,
    });
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(run_dir.join("moves.jsonl"))
        .map_err(|err| err.to_string())?;
    writeln!(file, "{line}").map_err(|err| err.to_string())?;
    Ok(())
}

/// Build honest 16-key `material_pack::Row` records from `cards.yaml` + persisted `state.store`.
fn build_agent_rows(
    cards: &[Card],
    state: &kernel::store::state::Store,
) -> Vec<kernel::schema::material_pack::Row> {
    use kernel::schema::material_pack::{Anxiety, Authority, Needs, Row as PackRow};

    cards
        .iter()
        .map(|card| {
            let name = &card.name;
            let alive = state
                .read(&format!("agent/{name}/alive"))
                .and_then(|entry| entry.value.as_bool())
                .unwrap_or(true);
            let location = state
                .read(&format!("agent/{name}/location"))
                .and_then(|entry| entry.value.as_str())
                .map(str::to_owned)
                .or_else(|| card.location.clone())
                .unwrap_or_default();
            let read_f64 = |s: &kernel::store::state::Store, key: &str| {
                s.read(key).and_then(|entry| entry.value.as_f64())
            };
            let needs = match (
                read_f64(state, &format!("agent/{name}/libido_supply")),
                read_f64(state, &format!("agent/{name}/narcissistic_supply")),
                read_f64(state, &format!("agent/{name}/safety")),
                read_f64(state, &format!("agent/{name}/superego_pressure")),
            ) {
                (Some(l), Some(n), Some(s), Some(p)) => Some(Needs {
                    libido_supply: l,
                    narcissistic_supply: n,
                    safety: s,
                    superego_pressure: p,
                }),
                _ => None,
            };
            let anxiety = state
                .read(&format!("agent/{name}/anxiety"))
                .and_then(|entry| {
                    entry.value.as_f64().map(anxiety_from_score).or_else(|| {
                        entry
                            .value
                            .as_str()
                            .and_then(|raw| Anxiety::try_from(raw).ok())
                    })
                });
            let aggression = read_f64(state, &format!("agent/{name}/aggression"));
            let has_persona = !card.persona.freud_id.is_empty()
                || !card.persona.freud_core_conflict.is_empty()
                || !card.persona.freud_defenses.is_empty()
                || card
                    .persona
                    .freud_superego
                    .as_ref()
                    .is_some_and(|s| !s.is_empty())
                || !card.persona.jung_archetype.is_empty()
                || !card.persona.jung_individuation_stage.is_empty()
                || card
                    .persona
                    .jung_shadow
                    .as_ref()
                    .is_some_and(|s| !s.is_empty())
                || !card.persona.consistency_rules.is_empty();
            let read_strings = |s: &kernel::store::state::Store, key: &str| -> Vec<String> {
                s.read(key)
                    .and_then(|entry| entry.value.as_array().cloned())
                    .map(|items| {
                        items
                            .into_iter()
                            .filter_map(|v| {
                                v.as_str()
                                    .map(str::to_string)
                                    .or_else(|| serde_json::to_string(&v).ok())
                            })
                            .collect()
                    })
                    .unwrap_or_default()
            };
            let debts: Vec<kernel::schema::material_pack::Debt> = state
                .read(&format!("agent/{name}/debts"))
                .and_then(|entry| entry.value.as_array().cloned())
                .map(|items| {
                    items
                        .into_iter()
                        .filter_map(|v| {
                            let creditor = v.get("creditor").and_then(serde_json::Value::as_str)?;
                            let qty = v.get("qty").and_then(serde_json::Value::as_f64)?;
                            let good = v
                                .get("good")
                                .and_then(serde_json::Value::as_str)
                                .filter(|s| !s.trim().is_empty())?;
                            Some(kernel::schema::material_pack::Debt {
                                who: creditor.to_string(),
                                amount: qty,
                                reason: good.to_string(),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            PackRow {
                name: name.clone(),
                alive,
                location,
                needs,
                anxiety,
                aggression,
                persona: has_persona.then(|| card.persona.clone()),
                goals: read_strings(state, &format!("agent/{name}/goals")),
                psyche: serde_json::Value::Object(serde_json::Map::new()),
                orders: read_strings(state, &format!("agent/{name}/orders")),
                reflections: Vec::new(),
                trajectory: Vec::new(),
                debts,
                whispers: read_strings(state, &format!("agent/{name}/whispers")),
                state_authority: Authority::Simulation,
                psyche_authority: if has_persona {
                    Authority::Simulation
                } else {
                    Authority::Absent
                },
            }
        })
        .collect()
}
