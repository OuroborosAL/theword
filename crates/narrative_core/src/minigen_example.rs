//! 最小生成样例：假推理端口 [`Fake`] 与 **11 键闭合**的最小事件行。
//!
//! 纪律：

use kernel_schema::chat_json::{Reply, Usage};
use kernel_schema::port::{Ctx, Kind, Loud, Port, Request};

/// 最小生成样例的假推理端口：三出口恒定，不发网络请求。
///
/// 三出口的语义（规格 §3 `minigen_example.rs`）：
///
/// - [`Port::chat_json`] 恒返回 [`Reply`] 的 `Ok` 态，载荷是 11 键事件行；
/// - [`Port::chat_text`] 返回该事件行的 `text`；
/// - [`Port::chat_select`] 恒返回 `Ok(None)`（**无命中**，不是 `Ok(Some(0))`）。
#[derive(Clone, Debug)]
pub struct Fake {
    /// 三出口共用的载荷（11 键事件行）。
    reply: serde_json::Value,
}

impl Fake {
    /// 新夹具：载荷是三出口共用的那一份。
    ///
    /// 入参形状不校验：夹具的载荷由调用点给（本件的规范载荷是 [`sample_event_row`]）。
    #[must_use]
    pub fn new(reply: serde_json::Value) -> Self {
        Self { reply }
    }
}

/// 载荷文本：事件行的 `text` 键。
///
/// 载荷不是对象、或 `text` 键不是字符串时，退回整行的 JSON 文本（既不抛异常，
/// 也不 `Err`：夹具不制造失败面）。
fn row_text(reply: &serde_json::Value) -> String {
    match reply.get("text") {
        Some(serde_json::Value::String(text)) => text.clone(),
        _ => reply.to_string(),
    }
}

impl Port for Fake {
    /// 结构化出口：恒 `Ok` 态，载荷是 11 键事件行。
    async fn chat_json(&self, _req: &Request, _ctx: &Ctx<'_>) -> Result<Reply, Loud> {
        // let-else 提前退出：载荷不可序列化 ⇒ 硬失败（不 `unwrap`）。
        let Ok(obj) = serde_json::value::to_raw_value(&self.reply) else {
            return Err(Loud {
                kind: Kind::JsonCallError,
                note: String::from("最小样例夹具：载荷不可序列化为 JSON"),
            });
        };
        Ok(Reply::ok(
            obj,
            row_text(&self.reply),
            Usage::default(),
            1,
            1,
            Vec::new(),
        ))
    }

    /// 文本出口：事件行的 `text`。
    async fn chat_text(&self, _req: &Request, _ctx: &Ctx<'_>) -> Result<String, Loud> {
        Ok(row_text(&self.reply))
    }

    /// 选择出口：恒 `Ok(None)`（无命中，不与 `Ok(Some(0))` 混淆）。
    async fn chat_select(&self, _req: &Request, _ctx: &Ctx<'_>) -> Result<Option<usize>, Loud> {
        Ok(None)
    }
}

/// 11 键闭合的最小事件行：键集恰为 `eid` / `kind` / `who` / `when` / `where` / `text` /
/// `cause_eid` / `successors` / `dependencies` / `is_major` / `death`。
///
/// 键面与 `kernel_schema::model::Event` 的 11 键**逐键相等**（`01-契约与错误面.md:498`）：
/// `when` 是 `When` 的三键（`turn` / `hour` / `tick`），`where` 是 `Event::r#where` 的落盘名。
/// 取值满足 L1 的 fail-closed 校验（`kind` ∈ 六值闭集、`who` / `text` 非空、
/// `successors` 落盘恒空、`death` 与 `kind` 推论一致）。
#[must_use]
pub fn sample_event_row() -> serde_json::Value {
    serde_json::json!({
        "eid": 1,
        "kind": "act",
        "who": ["甲"],
        "when": { "turn": 1, "hour": 9.5, "tick": 0 },
        "where": "庭",
        "text": "甲在庭中陈述。",
        "cause_eid": null,
        "successors": [],
        "dependencies": [],
        "is_major": false,
        "death": false
    })
}
