//! 叙事侧 LLM 门面：叙事侧 LLM 调用的**单一出口**。
//!
//! 纪律：
//!
//! - 本件**不自持** `Client`、**不发**请求：每次调用都经注入的 `&P`（`P: Port + Sync`）。
//!   `Client` 只作为**类型**被再导出，构造点唯一在 `app::wiring`
//!   （`08-能力-底座与叙事侧.md:1698`）。
//! - 审计行（`Row`）**不**塞进 `Reply` 的九字段闭集：`Row` 由 `*_audit` 出口单独返回，
//!   交给调用点写进注入的 sink（`:1450`、`:1716`）。
//! - 缓存键薄转调 `kernel_schema::cache::cache_key`，本件**不自算**摘要（`:399`）。

use kernel_schema::chat_json::{Reply, State, Usage};
use kernel_schema::model::Digest;
use kernel_schema::port::{Ctx, Kind, Loud, Port, Request};

pub use kernel_schema::cache::Parts;
pub use llm_client::client::{Client, Row};
pub use llm_client::error::Error;
pub use llm_client::grammar::Violation;
pub use llm_client::rep::Guard;

/// 结构化出口：叙事侧调用的唯一结构化面。
///
/// 薄转调 `Port::chat_json`；本件不持 `Client`、不发请求（单出口纪律，
/// `03-推理后端与客户端.md:294`）。
pub async fn chat_json<P: Port + Sync>(
    port: &P,
    req: &Request,
    ctx: &Ctx<'_>,
) -> Result<Reply, Loud> {
    port.chat_json(req, ctx).await
}

/// 文本出口：叙事侧调用的唯一文本面。
///
/// 薄转调 `Port::chat_text`；失败面只有 L1 的 `Loud`。
pub async fn chat_text<P: Port + Sync>(
    port: &P,
    req: &Request,
    ctx: &Ctx<'_>,
) -> Result<String, Loud> {
    port.chat_text(req, ctx).await
}

/// 选择出口：叙事侧调用的唯一选择面。
///
/// 薄转调 `Port::chat_select`；「无命中」是 `Ok(None)`，**不**与 `Ok(Some(0))` 混淆
/// （`08-能力-底座与叙事侧.md:1697`）。失败面只有 L1 的 `Loud`。
pub async fn chat_select<P: Port + Sync>(
    port: &P,
    req: &Request,
    ctx: &Ctx<'_>,
) -> Result<Option<usize>, Loud> {
    port.chat_select(req, ctx).await
}

/// 结构化出口（带审计行）：每次调用产出一条 [`Row`]。
///
/// 本出口**恰一次** `Port::chat_json` 调用；审计行的四字段（`kind` / `attempts` /
/// `salvaged` / `usage`）取自该次调用的结果体投影与请求的位点类别。
pub async fn chat_json_audit<P: Port + Sync>(
    port: &P,
    req: &Request,
    ctx: &Ctx<'_>,
) -> Result<(Reply, Row), Loud> {
    let reply = port.chat_json(req, ctx).await?;
    let row = row_of(req, &reply);
    Ok((reply, row))
}

/// 文本出口（带审计行）：每次调用产出一条 [`Row`]。
///
/// 本出口**恰一次** `Port::chat_json` 调用：审计行需要 `attempts` / `salvaged` /
/// `usage` 三项，而 `Port` 的文本出口只给文本、不带这三项 ⇒ 文本与审计行取**同一次**
/// 调用（与 `llm_client::client::chat_text_audit` 同构）。
///
/// 结果体是 `Failed` 态 ⇒ 没有可交付的文本 ⇒ `Err(Loud)`
/// （`08-能力-底座与叙事侧.md:1697` 的失败语义三分）。
pub async fn chat_text_audit<P: Port + Sync>(
    port: &P,
    req: &Request,
    ctx: &Ctx<'_>,
) -> Result<(String, Row), Loud> {
    let reply = port.chat_json(req, ctx).await?;
    let row = row_of(req, &reply);
    if reply.state() == State::Failed {
        return Err(failed_loud());
    }
    Ok((text_of(&reply), row))
}

/// 选择出口（带审计行）：每次调用产出一条 [`Row`]。
///
/// 本出口**恰一次** `Port::chat_json` 调用（理由同 [`chat_text_audit`]）：选择值与
/// 审计行取自同一次调用的原始文本。
///
/// 「无命中」是 `Ok(None)`，**不**与 `Ok(Some(0))` 混淆；结果体是 `Failed` 态 ⇒
/// `Err(Loud)`。
pub async fn chat_select_audit<P: Port + Sync>(
    port: &P,
    req: &Request,
    ctx: &Ctx<'_>,
) -> Result<(Option<usize>, Row), Loud> {
    let reply = port.chat_json(req, ctx).await?;
    let row = row_of(req, &reply);
    if reply.state() == State::Failed {
        return Err(failed_loud());
    }
    Ok((select_index(&text_of(&reply)), row))
}

/// 缓存键：薄转调 `kernel_schema::cache::cache_key`（本件**不自算**摘要）。
///
/// 键格式串恰七占位符，唯一算法在 L1（`08-能力-底座与叙事侧.md:380-399`）。
#[must_use]
pub fn cache_key(parts: &Parts) -> Digest {
    kernel_schema::cache::cache_key(parts)
}

/// `Reply` 的只读投影：审计行三项 + 原始文本。
///
/// L1 `Reply` 的九字段全私有、只暴露 `state()` 与 `obj()` 两个读取器，而审计行需要
/// `attempts` / `salvaged` / `usage` 三项 ⇒ 经 serde 投影读出（与
/// `llm_client::client` 的私有投影同形）。
#[derive(Debug, serde::Deserialize)]
struct Projection {
    /// 发送次数。
    attempts: u32,
    /// 是否经抢救解析得到。
    salvaged: bool,
    /// 成功轮的原始文本。
    text: String,
    /// 实发 usage。
    usage: Usage,
}

impl Projection {
    /// 投影一次调用的结果体；投影失败（形状与 L1 不符）⇒ `None`。
    fn of(reply: &Reply) -> Option<Self> {
        let value = serde_json::to_value(reply).ok()?;
        serde_json::from_value(value).ok()
    }
}

/// 审计行：由请求的位点类别与结果体投影派生。
///
/// 投影失败时退到「一次都没发出去」的缺省值（`attempts = 0` / `salvaged = false` /
/// 零 usage），与 `llm_client::client` 的同族口径一致（投影失败不是失败面）。
fn row_of(req: &Request, reply: &Reply) -> Row {
    match Projection::of(reply) {
        Some(view) => Row {
            kind: req.kind,
            attempts: view.attempts,
            salvaged: view.salvaged,
            usage: view.usage,
        },
        None => Row {
            kind: req.kind,
            attempts: 0,
            salvaged: false,
            usage: Usage::default(),
        },
    }
}

/// 原始文本：投影失败时是空串（不是失败面）。
fn text_of(reply: &Reply) -> String {
    match Projection::of(reply) {
        Some(view) => view.text,
        None => String::new(),
    }
}

/// 软失败（`Reply` 的 `Failed` 态）转成 crate 外层的 `Loud`。
///
/// 与 `llm_client::client` 同口径：文本与选择出口没有可交付值 ⇒ `Err(Loud)`。
fn failed_loud() -> Loud {
    Loud {
        kind: Kind::JsonCallError,
        note: String::from("结构化调用失败（state=failed）"),
    }
}

/// 选择出口的载荷解析：命中 ⇒ `Some(下标)`；无命中 ⇒ `None`（不与 `Some(0)` 混淆）。
fn select_index(text: &str) -> Option<usize> {
    let trimmed = llm_client::parse::strip_fence(text);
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
