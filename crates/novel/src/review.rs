//! 人工复核通道：三模型制衡的第三方位——复核事件链、关系三元与防御重大性。
//!
//! 三条边界（都是本模块的结构纪律，不是风格偏好）：
//!
//! 异步标注：`novel.md:912-793` 的逐字块没写 `async`，而 `kernel_schema::port::Port` 的三个
//! 方法都是 RPITIT 异步方法（`kernel_schema/src/port.rs:107-131`），故按 `_plan/novel-plan.json`
//! notes 第 6 条的统一口径实现为 `pub async fn`；禁 `#[async_trait]`、禁 `Box<dyn Future>`。

use kernel_schema::chat_json::Reply;
use kernel_schema::consts::{Domain, Model};
use kernel_schema::port::{Ctx, Loud, Port, Request};
// 本模块只 `use`，不得就地定义。定义点与文档正文见 `kernel_schema::tuning`。
use kernel_schema::tuning::{BASIS_CAP, NOVEL_REVIEW_MAX_NEW, NOVEL_REVIEW_TEMPERATURE};
use serde_json::{Map, Value, json};

/// 请求侧模型名（本模块不自选位点，只填请求面）。
const MODEL: &str = "novel-review";
/// 三个复核位点各占一个 `Model` 变体。
///
/// 早前三个任务共借 `construction.judge`（那是 `narrative_agent::construction` 的画像一致性
/// 位点，回包 `{consistent, notes}`），造成一个位点四套互斥契约。现在各用自己的位点，
/// 分区表里三者都归 `OWNED_BY_NOVEL`。
/// 事件链复核位点。
const SITE_LINK: Model = Model::ReviewLink;
/// 关系成立复核位点。
const SITE_RELATION: Model = Model::ReviewRelation;
/// 防御式主线复核位点。
const SITE_DEFENSE: Model = Model::ReviewDefense;
/// 不可用结论的串（硬失败与返回体不成形共用，可判别）。
const UNAVAILABLE: &str = "unavailable";

/// 事件链复核位点的系统提示：**判据段 + 契约段**（体例见 `specs/novel.md:92` 的三段式）。
///
/// 判据段只判「两事件的先后逻辑」这一件事，不跨判；契约段写全回包键名、取值域、缺省行为
/// 与引用域。本位点不写 JSON 骨架、不写示例（不写样例事件对）、不写四值之外的近义标签、
/// 不写第三态标签——「不可用」是解析面的缺省结果，不是提示词可选项。
///
/// `reason` 的长度上界取 [`BASIS_CAP`]（单源；`basis_of` 同值截断）。
fn system_link() -> String {
    format!(
        "你是长篇小说复核员, 只复核两个事件之间的先后逻辑, 不判其它内容。\n\
logic: 字符串, 取值域是四值闭集, 逐值含义:\n\
因果 = 前一事件是后一事件的原因;\n\
顺承 = 前一事件先于后一事件发生, 二者之间没有因果依赖;\n\
转折 = 后一事件推翻或反转前一事件的方向;\n\
并列 = 二者互不依赖, 既无先后也无因果。\n\
只从这四值里取一个; 送入面内判不出先后关系时取并列。\n\
reason: 字符串, 可缺省; 一句可复核的依据, 指明依据落在送入的哪一个事件或哪一条特征; 不得把送入文本原样复述; 长度不超过 {BASIS_CAP} 字符。\n\
依据只能引本次送入的事件文本与特征面, 不得引入送入面之外的事实。"
    )
}

/// 关系核验复核位点的系统提示：**判据段 + 契约段**。
///
/// 同 [`system_link`] 的三段式纪律：不写 JSON 骨架、不写示例三元、不写第三态标签。
fn system_relation() -> String {
    format!(
        "你是长篇小说复核员, 只复核这条主体-谓词-客体三元在送入面内是否成立, 不判其它内容。\n\
verdict: 布尔值, 只取 true 或 false; true = 送入面内支持这条三元成立, false = 送入面内不支持它或没有支持它的依据。\n\
送入面内无法判定时取 false; 不产出 true 与 false 以外的取值。\n\
reason: 字符串, 可缺省; 一句可复核的依据, 指明依据落在送入面的哪一处; 不得把送入文本原样复述; 长度不超过 {BASIS_CAP} 字符。\n\
依据只能引本次送入的主体、谓词、客体与相关材料, 不得引入送入面之外的事实。"
    )
}

/// 防御与重大性复核位点的系统提示：**判据段 + 契约段**。
///
/// 同 [`system_link`] 的三段式纪律：不写 JSON 骨架、不写示例画像片段、不写第三态标签。
fn system_defense() -> String {
    format!(
        "你是长篇小说复核员, 只复核该主体的防御判定与该正文片段是否自洽, 不判其它内容。\n\
consistent: 布尔值, 只取 true 或 false; true = 送入的画像面与正文片段相互支持, false = 二者不自洽或送入面内没有支持自洽的依据。\n\
送入面内无法判定时取 false; 不产出 true 与 false 以外的取值。\n\
reason: 字符串, 可缺省; 一句可复核的依据, 指明依据落在送入面的哪一处; 不得把送入文本原样复述; 长度不超过 {BASIS_CAP} 字符。\n\
依据只能引本次送入的主体名、画像面与正文片段, 不得引入送入面之外的事实。"
    )
}

/// 事件链复核：对一对事件的先后逻辑做第三方复核（参照 `storygen/review.py:67`）。
///
/// 返回三键结论行：`object`（被复核对象：两事件与特征面）、`verdict`（结论：
/// `因果` / `顺承` / `转折` / `并列` 之一，或 `unavailable`）、`basis`（依据文本）。
/// 同输入两次调用产出**逐字相等**：本函数不取随机、不读时钟，确定性全由注入的端口保证。
pub async fn review_link(
    event_a: &str,
    event_b: &str,
    features: &Value,
    chat: &impl Port,
) -> Value {
    let payload = json!({
        "task": "event_link",
        "event_a": event_a,
        "event_b": event_b,
        "features": features,
    });
    let attempt = ask(chat, SITE_LINK, &system_link(), &payload).await;
    let verdict = match text_of(&attempt, "logic") {
        Some(logic) if is_logic(&logic) => logic,
        _ => String::from(UNAVAILABLE),
    };
    row(
        json!({
            "kind": "event_link",
            "event_a": event_a,
            "event_b": event_b,
            "features": features,
        }),
        &verdict,
        &basis_of(&attempt),
    )
}

/// 关系核验复核：对主体-谓词-客体三元做第三方复核（参照 `storygen/review.py:90`）。
///
/// 返回三键结论行：`object`（三元）、`verdict`（`true` / `false`，或 `unavailable`）、
/// `basis`（依据文本）。确定性要求同 [`review_link`]。
pub async fn review_relation(subject: &str, predicate: &str, obj: &str, chat: &impl Port) -> Value {
    let payload = json!({
        "task": "relation",
        "subject": subject,
        "predicate": predicate,
        "object": obj,
    });
    let attempt = ask(chat, SITE_RELATION, &system_relation(), &payload).await;
    let verdict = match bool_of(&attempt, "verdict") {
        Some(true) => String::from("true"),
        Some(false) => String::from("false"),
        None => String::from(UNAVAILABLE),
    };
    row(
        json!({
            "kind": "relation",
            "subject": subject,
            "predicate": predicate,
            "object": obj,
        }),
        &verdict,
        &basis_of(&attempt),
    )
}

/// 防御与重大性的抽样复核（参照 `storygen/review.py:137`）。
///
/// 返回三键结论行：`object`（防御名、画像面与正文片段）、`verdict`
/// （`consistent` / `inconsistent`，或 `unavailable`）、`basis`（依据文本）。
/// 确定性要求同 [`review_link`]。
pub async fn review_defense_major(
    name: &str,
    psyche: &Value,
    passage: &str,
    chat: &impl Port,
) -> Value {
    let payload = json!({
        "task": "defense_major",
        "name": name,
        "psyche": psyche,
        "passage": passage,
    });
    let attempt = ask(chat, SITE_DEFENSE, &system_defense(), &payload).await;
    let verdict = match bool_of(&attempt, "consistent") {
        Some(true) => String::from("consistent"),
        Some(false) => String::from("inconsistent"),
        None => String::from(UNAVAILABLE),
    };
    row(
        json!({
            "kind": "defense_major",
            "name": name,
            "psyche": psyche,
            "passage": passage,
        }),
        &verdict,
        &basis_of(&attempt),
    )
}

/// 组装结论行：`object` + `verdict` + `basis` 三键（键名即契约，不多一字段）。
fn row(object: Value, verdict: &str, basis: &str) -> Value {
    let mut out = Map::new();
    out.extend([
        (String::from("object"), object),
        (String::from("verdict"), Value::String(verdict.to_string())),
        (String::from("basis"), Value::String(basis.to_string())),
    ]);
    Value::Object(out)
}

/// 一次复核请求：位点由调用方给（三个复核任务各有自己的位点），域固定叙事域。
///
/// 硬失败（`Loud`）不冒泡：见模块文档「硬失败的承载」——`Err` 的载荷在调用处转成结论行，
/// 因此本函数把 `Result` 显式降成 `Attempt` 的两支，不 `unwrap`、不 `panic`。
async fn ask(chat: &impl Port, kind: Model, system: &str, payload: &Value) -> Attempt {
    let request = Request {
        model: MODEL.to_string(),
        kind,
        system: system.to_string(),
        user: payload.to_string(),
        schema_json: None,
        temperature: NOVEL_REVIEW_TEMPERATURE,
        max_new: NOVEL_REVIEW_MAX_NEW,
        timeout: None,
    };
    let ctx = Ctx {
        kind,
        domain: Domain::Storygen,
        run_dir: None,
    };
    match chat.chat_json(&request, &ctx).await {
        Ok(reply) => Attempt::Ok(Box::new(reply)),
        Err(loud) => Attempt::Err(Box::new(loud)),
    }
}

/// 一次复核请求的结果面：结构化返回体或硬失败。
///
/// 模块私有的中间件（不进公开面）：规格的返回型是 `serde_json::Value`（`novel.md:912-793`），
/// 故本型只在内部转译，不对外暴露第三个出口。
#[derive(Debug)]
enum Attempt {
    /// 结构化出口成功。
    Ok(Box<Reply>),
    /// 硬失败（`Loud`）。
    Err(Box<Loud>),
}

impl Attempt {
    /// 结构化载荷的 JSON 投影：非 `Ok` 态 / 载荷缺失 / 解析失败一律 `None`。
    fn payload(&self) -> Option<Value> {
        let Self::Ok(reply) = self else {
            return None;
        };
        let raw = reply.obj()?;
        serde_json::from_str::<Value>(raw.get()).ok()
    }
}

/// 取载荷里的文本字段（去首尾空白后为空即视为缺失）。
fn text_of(attempt: &Attempt, key: &str) -> Option<String> {
    let payload = attempt.payload()?;
    let text = payload.get(key)?.as_str()?.trim();
    if text.is_empty() {
        None
    } else {
        Some(text.to_string())
    }
}

/// 取载荷里的布尔字段。
fn bool_of(attempt: &Attempt, key: &str) -> Option<bool> {
    attempt.payload()?.get(key)?.as_bool()
}

/// 依据文本：载荷的 `reason` 优先；缺失时按两支给固定说明（硬失败带 kind 与备注）。
fn basis_of(attempt: &Attempt) -> String {
    if let Some(reason) = text_of(attempt, "reason") {
        return cap(&reason);
    }
    match attempt {
        Attempt::Ok(_) => String::from("复核返回体未给依据"),
        Attempt::Err(loud) => cap(&format!(
            "复核不可用: {}: {}",
            loud.kind.as_str(),
            loud.note
        )),
    }
}

/// 先后逻辑的四个合法值（参照实现 `storygen/review.py:78` 的闭集）。
fn is_logic(text: &str) -> bool {
    matches!(text, "因果" | "顺承" | "转折" | "并列")
}

/// 按字符数截断说明文本（不按字节切，不 panic）。
fn cap(text: &str) -> String {
    if text.chars().count() <= BASIS_CAP {
        return text.to_string();
    }
    text.chars().take(BASIS_CAP).collect()
}
