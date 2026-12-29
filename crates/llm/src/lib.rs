//! `llm_client`：推理服务客户端（HTTP 传输 / 请求体构造 / JSON 抢救与重试 /
//! 闭集校验 / 输出预算 / 语法约束 / 复读熔断）。
//!
//! 对端是本项目自建的推理服务（独立进程 / 独立 cargo workspace，只以 HTTP wire
//! 相连，`arch-flint.md` **D18** 锚点）。wire 面是 **OpenAI 兼容子集 + 模型控制面**
//! （`arch-flint.md` **D15** 锚点）：
//!
//! - 兼容面 3：`POST /v1/chat/completions`（唯一生成端点）、`GET /v1/models`、
//!   `GET /health`；
//! - 控制面 3：`POST <control>/models/load`、`POST <control>/models/unload`、
//!   `POST <control>/vram`（前缀字面的定义点唯一在 `kernel::schema::tuning`）。
//!
//! 模型驻留与显存保留量归**控制面**（`arch-flint.md` **D15** / **D16** 锚点）；
//! 「进程启动时一次性载入 ⇒ 本运行时没有远端加载 / 卸载 / 显存端点」是**旧口径**，
//! 本轮已删（迁移面 R12）。
//!
//! 错误分两层：crate 内层是本文件的 `error::Error`（十三变体）与 `error::Why`
//! （**六**变体闭集），crate 外层是 `kernel::schema::port::Loud`；两者的**唯一**转换点是
//! 本文件末尾手写的 `From<Error> for Loud`（§6.3 / §11.7.2）。

#![forbid(unsafe_code)]
#![warn(unreachable_pub)]
#![warn(missing_debug_implementations)]
#![warn(missing_docs)]

use core::fmt::Write as _;

use kernel::schema::port::{Kind, Loud};

/// HTTP 传输件：客户端构建（rustls / 禁系统代理 / 禁重定向）、地址分类与钉定、
/// 请求体构造、SSE 流式解析、生成面与 `/health` 观测面（§6.3 / §6.4）。
pub mod transport;

/// 客户端封装：`Port` 的唯一实现（三出口）、`Config` 六字段闭集、审计行与健康枚举
/// （§11.7.12 / §11.7.13 / §11.7.14）。
pub mod client;

/// 自愈重试循环（目标树里唯一重试循环）+ 截断抢救 + 三态结果体（§3.2.1）。
pub mod jsonsafe;

/// 闭集复核：`Violation` 类型化出声、位点闭集别名与装配期注入的注册表（§11.7.11）。
pub mod grammar;

/// 解析原语：置信解析单源、文本容错、JSON 抢救原语（§6.2）。
pub mod parse;

/// 确定性 Record-and-Replay 录制回放器（支撑无 GPU 回归压测）。
pub mod cassette;

/// 复读熔断 `Guard` 与思考段剥除 `strip_think`（§6.2 / §12.6）。
pub mod rep;

// —— 显式再导出清单（禁通配再导出；§11.7.1）——
pub use self::error::{Error, Why};
pub use cassette::{Cassette, CassetteEntry, CassetteError, CassetteMode, hash_request};
pub use client::{Client, Config, Health, Row, ThrottleConfig};
pub use grammar::Violation;
pub use rep::Guard;
pub use transport::{
    Cidr, CircuitBreaker, CircuitConfig, CircuitState, Priority, Reject, Route, Transport,
    UsageEvent,
};

/// crate 内层错误面：`Error`（十三变体）与 `Why`（**六**变体闭集）。
///
/// `error` **不另立文件**——按 §11.7.1 它是 crate 根的内联模块，本 crate 的
/// `src` 实体件恰八件（§2 登记口径）。
pub mod error {
    use crate::transport::Reject;
    use kernel::schema::consts::Model;

    /// crate 级错误根（十三变体；§11.7.2 / §6.3）。
    ///
    /// `#[non_exhaustive]`：跨 crate 消费的错误枚举加此标记，crate 内**不**加，
    /// 以保持 crate 内的 `match` 穷尽（编译器在 crate 内不要求通配臂）。
    #[derive(Debug, thiserror::Error)]
    #[non_exhaustive]
    pub enum Error {
        /// 传输层失败（进程内 HTTP 客户端错误面）。
        #[error(transparent)]
        Transport(#[from] crate::transport::HttpError),
        /// 非 2xx 且未命中「值得重试的拒绝」的响应（状态码映射的兜底变体）。
        #[error("bad status {status}: {body_head}")]
        BadStatus {
            /// HTTP 状态码（原值保留，便于调用点判别）。
            status: u16,
            /// 响应体首段（诊断用，冷路径变体允许带字符串载荷）。
            body_head: String,
        },
        /// Error reported inside an SSE stream after HTTP headers were sent.
        #[error("stream error {code} ({kind}): {message}")]
        StreamError {
            /// Server error code.
            code: String,
            /// Server error type.
            kind: String,
            /// Server error message.
            message: String,
        },
        /// 服务端明确「值得重试的拒绝」：携带 `Retry-After` 的秒数。
        #[error("bad status {status} (retry after {retry_after_s:?} s): {body_head}")]
        BadStatusRetry {
            /// HTTP 状态码（原值保留）。
            status: u16,
            /// `Retry-After` 头的秒数；无头或形态不认 ⇒ `None`。
            retry_after_s: Option<u64>,
            /// 响应体首段（诊断用）。
            body_head: String,
        },
        /// 未知模型（404）。
        #[error("unknown model: {0}")]
        UnknownModel(String),
        /// 未授权（401）。
        #[error("unauthorized: {0}")]
        Unauthorized(String),
        /// 排队预算超时（热路径变体：只带毫秒数，不带字符串载荷，§6.13）。
        #[error("queue budget exceeded after {waited_ms} ms")]
        QueueBudget {
            /// 已等待毫秒数。
            waited_ms: u64,
        },
        /// 流空闲超时（热路径变体：只带毫秒数，不带字符串载荷，§6.13）。
        #[error("stream idle for {idle_ms} ms")]
        StreamIdle {
            /// 空闲毫秒数。
            idle_ms: u64,
        },
        /// 流未收到 `[DONE]` 终止符（携带已收字节数）。
        #[error("incomplete stream, got {got} bytes")]
        Incomplete {
            /// 已收字节数。
            got: u64,
        },
        /// `Reply::failed` 收到空 `notes` ⇒ 构造期硬失败（§6.10 / `03-推理后端与客户端.md:290`）。
        #[error("failed reply carries no notes")]
        FailedWithoutNotes,
        /// 非流式应答体超 `MAX_BODY_BYTES`（§6.10 / `03-推理后端与客户端.md:292`）。
        #[error("response body too large, limit {limit} bytes")]
        BodyTooLarge {
            /// 上限字节数（`u64` 载荷，不带 `String`，守 §6.13 错误零分配）。
            limit: u64,
        },
        /// 构造期配置失败（失败面是**六**变体闭集 [`Why`]）。
        #[error("config error: {why}")]
        Config {
            /// 配置失败面。
            why: Why,
        },
        /// 启动期位点表漏配（§11.2.2）。
        #[error("incomplete kind table: {missing:?}")]
        IncompleteKindTable {
            /// 漏配的位点类别。
            missing: Vec<Model>,
        },
    }

    /// 配置失败面（**六变体闭集**；`specs-merged.md:1922`）。
    ///
    /// 六条构造期拒收各一个变体；`Reject` 以 `use` 取自 `transport`，不复制第二份
    /// （§4.0 闭集唯一）。**手写闭集**（`RUST-FEATURES.md:127` 判据第 5 行：宏路径不在
    /// `LLM_CLIENT_ALLOWED_KERNEL_SCHEMA_CALLS` 六项白名单内 ⇒ 强制手写）：变体与
    /// [`Why::ALL`] 一一对应、字面单一源（[`Why::as_str`]）、**不加**
    /// `#[non_exhaustive]`（crate 内闭集，与 `Error` 的开放错误面相反）。
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub enum Why {
        /// scheme 不是 `http` / `https`。
        BadScheme {
            /// 原始 scheme 串。
            scheme: String,
        },
        /// 主机被拒（不在允许域内、命中地址分类、解析不出、或命中主机名黑名单）。
        BadHost {
            /// 原始主机串。
            host: String,
            /// 拒绝理由（**九**变体闭集，来自 `transport::Reject`：除地址分类七项外，
            /// 还有解析失败 `DnsFailed` 与元数据主机名 `MetadataHost`）。
            reason: Reject,
        },
        /// 允许主机表为空（构造期失败，不是发请求时才失败）。
        EmptyAllowHosts,
        /// 超时值非法。
        BadTimeout {
            /// 原始字面。
            raw: String,
        },
        /// 端口值非法。
        BadPort {
            /// 原始字面。
            raw: String,
        },
        /// 凭据变量不存在（或其值不是可用的凭据）；载荷是**环境变量名**。
        MissingEnv {
            /// 指向的环境变量名。
            name: String,
        },
    }

    impl Why {
        /// 变体全集（手写闭集：全集也手写，理由见模块文档的「闭集口径」）。
        pub const ALL: [Why; 6] = [
            Why::BadScheme {
                scheme: String::new(),
            },
            Why::BadHost {
                host: String::new(),
                reason: Reject::NotHttp,
            },
            Why::EmptyAllowHosts,
            Why::BadTimeout { raw: String::new() },
            Why::BadPort { raw: String::new() },
            Why::MissingEnv {
                name: String::new(),
            },
        ];

        /// 变体标签（字面单一源：本闭集的落盘/出声字面只在此处出现一次）。
        pub const fn as_str(&self) -> &'static str {
            match self {
                Why::BadScheme { .. } => "bad_scheme",
                Why::BadHost { .. } => "bad_host",
                Why::EmptyAllowHosts => "empty_allow_hosts",
                Why::BadTimeout { .. } => "bad_timeout",
                Why::BadPort { .. } => "bad_port",
                Why::MissingEnv { .. } => "missing_env",
            }
        }
    }

    /// `Why` 的出声面：标签取 [`Why::as_str`]（字面单一源），载荷细节紧随其后。
    ///
    /// 落点是 [`Error::Config`] 的 `Display`（`"config error: {why}"`）与
    /// `From<Error> for Loud` 的 `note`——两处都只经这一个出声面，不另写第二份
    /// 字面表。
    impl core::fmt::Display for Why {
        fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
            match self {
                Why::BadScheme { scheme } => write!(f, "{} (scheme={scheme})", self.as_str()),
                Why::BadHost { host, reason } => {
                    write!(
                        f,
                        "{} (host={host}, reason={})",
                        self.as_str(),
                        reason.as_str()
                    )
                }
                Why::EmptyAllowHosts => f.write_str(self.as_str()),
                Why::BadTimeout { raw } => write!(f, "{} (raw={raw})", self.as_str()),
                Why::BadPort { raw } => write!(f, "{} (raw={raw})", self.as_str()),
                Why::MissingEnv { name } => write!(f, "{} (name={name})", self.as_str()),
            }
        }
    }
}

/// crate 内层错误 → crate 外层错误的**唯一**转换点（手写 `impl`，不用 `#[from]`：
/// 变体要先映射成 `Kind` 的确定变体，§11.7.2 / §3.2.2）。
///
/// 映射口径：传输失败与非 2xx 兜底 → `JsonCallError`（`note` 带原状态码）、
/// 未知模型 → `LlmUnknownModel`、未授权 → `LlmUnauthorized`、排队与空闲超时 →
/// `LlmTimeout`、断流 → `JsonCallError`、配置与位点表失败 → `JsonCallError`
/// （启动期失败面，不降级）。
///
/// **503 的落点**：`03-推理后端与客户端.md` §6.9 把 `BadStatusRetry` 映射到
/// `Kind::LlmBusy`，但 `kernel::schema::port` 的 `Kind` 闭集**没有 `LlmBusy` 变体**
/// （27 变体，见 `rewrite/crates/kernel_schema/src/port.rs:168-201`），而换轨契约不变项
/// 规定 `kernel::schema::port::{…, Kind, …}` **一字不改**⇒ 本实现落 `JsonCallError`，
/// 并把 `retry_after_s` 写进 `note`（「等多久再发」的机器可读信号不丢）。要改成
/// `LlmBusy` 须先给 `Kind` 闭集加变体，那是契约层的改动，不在本 crate 的范围。
///
/// **静态豁免**（F8：`rewrite/RUST-FEATURES.md:92`——`#[expect]` 是唯一豁免写法，
/// 禁 `#[allow]`）：本 impl 的 `note` 拼装用 `let _ = write!(…)`（写入 `String`
/// 永不失败，失败面只在外层），clippy 的 `let_underscore_must_use` 对该形态报红 ⇒
/// 写点所在的 impl 挂一条带 reason 的 `expect`。
#[expect(
    clippy::let_underscore_must_use,
    reason = "note 拼装写进 String：写入永不失败，失败面只在外层 loud 面"
)]
impl From<Error> for Loud {
    fn from(err: Error) -> Self {
        let mut note = String::new();
        let kind = match err {
            Error::Transport(e) => {
                let _ = write!(note, "{e}");
                Kind::JsonCallError
            }
            Error::BadStatus { status, body_head } => {
                let _ = write!(note, "bad status {status}: {body_head}");
                Kind::JsonCallError
            }
            Error::StreamError {
                code,
                kind,
                message,
            } => {
                let _ = write!(note, "stream error {code} ({kind}): {message}");
                Kind::JsonCallError
            }
            Error::BadStatusRetry {
                status,
                retry_after_s,
                body_head,
            } => {
                let _ = write!(
                    note,
                    "bad status {status}, retry_after_s={retry_after_s:?}: {body_head}"
                );
                Kind::JsonCallError
            }
            Error::UnknownModel(model) => {
                let _ = write!(note, "unknown model: {model}");
                Kind::LlmUnknownModel
            }
            Error::Unauthorized(msg) => {
                let _ = write!(note, "unauthorized: {msg}");
                Kind::LlmUnauthorized
            }
            Error::QueueBudget { waited_ms } => {
                let _ = write!(note, "queue budget exceeded after {waited_ms} ms");
                Kind::LlmTimeout
            }
            Error::StreamIdle { idle_ms } => {
                let _ = write!(note, "stream idle for {idle_ms} ms");
                Kind::LlmTimeout
            }
            Error::Incomplete { got } => {
                let _ = write!(note, "incomplete stream, got {got} bytes");
                Kind::JsonCallError
            }
            Error::FailedWithoutNotes => {
                let _ = write!(note, "failed reply carries no notes");
                Kind::JsonCallError
            }
            Error::BodyTooLarge { limit } => {
                let _ = write!(note, "response body too large, limit {limit} bytes");
                Kind::JsonCallError
            }
            Error::Config { why } => {
                let _ = write!(note, "config error: {why}");
                Kind::JsonCallError
            }
            Error::IncompleteKindTable { missing } => {
                let _ = write!(note, "incomplete kind table: {missing:?}");
                Kind::JsonCallError
            }
        };
        Loud { kind, note }
    }
}
