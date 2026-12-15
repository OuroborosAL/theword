//! ConStory 五维一致性验收（`novel::constory`）：闸面入口 [`five_dims`]。
//!
//! 三条纪律：
//!
//! 1. **本模块不产 `Err`**：五个维度各自失败（硬失败 / 回包不可解析 / 缺键）走
//!    [`Sink::degrade`] 记账后**继续其余维**，不静默跳过（`05-涌现叙事与小说构造.md:393`、
//!    `:412`）。`Issue` 是**数据行**不是错误枚举变体（`01-契约与错误面.md:199`）。
//! 2. **五分类是闭集**：`Grade` 恰五变体，由 [`kernel_schema::wire_closed_set!`]
//!    从一张表展开（变体 + 落盘名 + `ALL` + `as_str`），提示词与分布统计都由变体驱动
//!    （`05-涌现叙事与小说构造.md:393`「提示词与分布统计由变体驱动」），不手写第二份维度表。
//! 3. **`ced` 口径**是每千字错误数：`ced == n_errors / words * 1000`（`09-能力-小说与解构链.md:107`），
//!    浮点换算经 `widen`（半字两段加宽：`f32` 没有 `From<u32>`），不做 `as` 截断；
//!    `words` 是章节正文的字符数（`words == 0` 时 `ced` 为 `0.0`，不产生 NaN）。

use std::collections::BTreeMap;

use kernel_schema::consts::{Domain, Model};
use kernel_schema::port::{Ctx, Kind, Port, Request, Sink};
// 本模块只 `use`，不得就地定义。定义点与文档正文见 `kernel_schema::tuning`。
use kernel_schema::tuning::{
    NOVEL_CONSTORY_FACTOR, NOVEL_CONSTORY_MAX_NEW, NOVEL_CONSTORY_SPAN, NOVEL_CONSTORY_TEMPERATURE,
    TEXT_CAP,
};
use narrative_primitives::models::Agenda;
use narrative_sim::narrator::Draft;
use serde::{Deserialize, Serialize};

// 一致性分类：恰五变体（`05-涌现叙事与小说构造.md:393` 的五个中文维度名逐字为落盘串）。
//
// 变体序 = 表序 = 维度序；`Ord` 是 `Report::by_category`（`BTreeMap` 键）的硬要求
// （`specs/novel.md:514`），`Serialize` / `Deserialize` 是 `Report` 的 serde 派生传递而来
// （`09-能力-小说与解构链.md:167`）。闭集，不加 `#[non_exhaustive]`。
//
// 注：闭集由 `wire_closed_set!` 展开，枚举与其变体的文档由宏内 `#[doc]` 生成；宏调用处挂 `///`
// 会被 rustdoc 判为「宏调用不生成文档」而报 unused_doc_comment，故此处用普通注释
// （与 `novel::worldlayers` / `novel::chapter_gate` 的处置同源）。
kernel_schema::wire_closed_set!(Grade {
    Timeline => "时间线与情节逻辑",
    Character => "人物塑造",
    Worldview => "世界观与设定",
    Fact => "事实与细节一致性",
    Style => "叙事风格",
});

/// 五维一致性的单条错误（数据行，不是错误枚举变体；`01-契约与错误面.md:199`）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Issue {
    /// 所属维度。
    pub category: Grade,
    /// 错误说明（原文引证 + 一句话理由）。
    pub detail: String,
}

/// 五维一致性报告。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Report {
    /// 参与判定的维度（五变体，按表序）。
    pub categories: Vec<Grade>,
    /// 一致性错误行。
    pub errors: Vec<Issue>,
    /// 错误总数（`errors.len()` 的同值计数）。
    pub n_errors: u32,
    /// 每千字错误数。
    pub ced: f32,
    /// 按维度分布（五键恒在，无错误的维度记 0）。
    pub by_category: BTreeMap<Grade, u32>,
}

/// 六个降级 / 缺失记一笔时的备注前缀（不参与判别，只进账本明细）。
const NOTE_HARD: &str = "五维一致性：该维推理通道不可用，记一笔后继续其余维";
/// 回包不可解析时的记账备注。
const NOTE_BAD_JSON: &str = "五维一致性：该维回包不可解析，记一笔后继续其余维";
/// 回包缺 `errors` 键时的记账备注。
const NOTE_MISSING: &str = "五维一致性：该维回包缺 errors 键，记一笔后继续其余维";
/// 错误条目缺原文引证时的记账备注。
const NOTE_NO_QUOTE: &str = "五维一致性：错误条目缺 quote，丢弃该条并记账";

/// 某维度的检查指引（变体驱动的提示词分片，`05-涌现叙事与小说构造.md:393`）。
///
/// 文案逐字取参照实现 `storygen/constory.py:28-34`（字面即契约）。
fn guide(category: Grade) -> &'static str {
    match category {
        Grade::Timeline => {
            "只检查: 时间线矛盾(前后日期/时序冲突)、被弃置的情节线索、因果逻辑断裂。逐条列出, 每条给 原文引证+一句话理由。"
        }
        Grade::Character => {
            "只检查: 角色性格前后矛盾、行为违反既有动机、OOC(超出人设的行动)、称谓/身份混淆。逐条列出, 每条给 原文引证+一句话理由。"
        }
        Grade::Worldview => {
            "只检查: 违反本书已确立的世界规则(能力边界/物种/物理/社会规则)、设定漂移。逐条列出, 每条给 原文引证+一句话理由。"
        }
        Grade::Fact => {
            "只检查: 外貌/物件/数字/地点的细节前后不一、人名称谓混淆(同一人两种写法当成两人)。逐条列出, 每条给 原文引证+一句话理由。"
        }
        Grade::Style => {
            "只检查: 文风突变(口语/书面语跳移)、叙事视角跳移(第三/第一人称混用)。逐条列出, 每条给 原文引证+一句话理由。"
        }
    }
}

/// 回包的输出契约段（字段语义 + 取值域 + 长度上界 + 缺省行为）。
///
/// 本模块 `Request.schema_json` 为 `None`（`constory.rs:174`），回包键名无 schema 承载，
/// 故键名与取值域闭集写在这里。**不写值描述当契约**（不写「原文引证(≤40字)」「大致章节/位置描述」
/// 「一句话」这类值描述）、不写示例错误条目、不写 JSON 骨架。
const OUT_SPEC: &str = "输出契约:\n\
顶层只有一个键 errors, 取值域是数组, 必填; 该维度没有错误时给空数组——空数组是合法态, 不是缺省。\n\
数组的元素:\n\
- quote: 字符串, 必填; 逐字取自待验收正文的一段连续片段, 不得改写、不得跨段拼接; 长度不超过 40 字符。\n\
- 位置: 字符串, 可缺省; 描述同一条 quote 在正文里的位置; 长度不超过 30 字符。\n\
- 理由: 字符串, 可缺省; 判定理由, 与同一条 quote 对应; 长度不超过 60 字符。\n\
- 严重度: 字符串, 可缺省; 取值域是三值闭集: 高、中、低。\n\
元素缺 quote 或 quote 为空串时该条作废。";

/// 按字符边界把正文裁到 [`TEXT_CAP`] 以内（越界处即停，不切半个字符）。
fn cut(text: &str) -> String {
    match text.char_indices().nth(TEXT_CAP) {
        Some((at, _)) => {
            let mut out = String::with_capacity(at + 32);
            out.push_str(&text[..at]);
            out.push('\n');
            out.push_str(&format!("（前文已裁至 {} 字，其后内容未给出）", TEXT_CAP));
            out
        }
        None => String::from(text),
    }
}

/// `usize` → `u32` 的换算（溢出取上界，不 `as` 截断）。
fn count(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

/// 计数 → `f32` 的唯一换算（**不经 `as`**：总纲 §9.1）。
///
/// `f32` 只实现 `From<u8>` / `From<u16>`，没有 `From<u32>`（实测 `rustc 1.99.1` 报
/// `the trait bound f32: From<u32> is not satisfied`），故按半字两段拼接
/// （`n = hi × 65536 + lo`）再加宽——与 `crate::prose_signals` 的同一处置同源，
/// 既不截断也不用 `as`。
fn widen(n: u32) -> f32 {
    let hi = u16::try_from(n / NOVEL_CONSTORY_SPAN).unwrap_or(u16::MAX);
    let lo = u16::try_from(n % NOVEL_CONSTORY_SPAN).unwrap_or(u16::MAX);
    f32::from(hi) * NOVEL_CONSTORY_FACTOR + f32::from(lo)
}

/// 组装某一维的请求：`system` 段声明维度，`user` 段带计划事件摘要与待验收正文。
fn build(category: Grade, planned: &str, body: &str) -> Request {
    let system = format!(
        "你是长篇小说一致性审读员, 只负责【{}】维度。只报告该维度的问题; 源书摘要用于对照事实; 不确定的不报。",
        category.as_str()
    );
    let mut user = String::with_capacity(planned.len() + body.len() + 256);
    user.push_str(&format!("源书梗概/设定:\n{planned}\n\n"));
    user.push_str(&format!("检查维度: {}\n\n", guide(category)));
    user.push_str(&format!(
        "待验收文本(可能被截断, 只检查给出的部分):\n{body}\n\n"
    ));
    user.push_str(OUT_SPEC);
    Request {
        model: String::new(),
        kind: Model::ConstoryDimension,
        system,
        user,
        schema_json: None,
        temperature: NOVEL_CONSTORY_TEMPERATURE,
        max_new: NOVEL_CONSTORY_MAX_NEW,
        timeout: None,
    }
}

/// 把回包的一条错误条目转成 [`Issue`]；缺 `quote` 时 `None`。
fn row(category: Grade, item: &serde_json::Value) -> Option<Issue> {
    let quote = item
        .get("quote")
        .and_then(serde_json::Value::as_str)?
        .trim();
    if quote.is_empty() {
        return None;
    }
    let mut detail = String::with_capacity(quote.len() + 32);
    detail.push_str(quote);
    if let Some(reason) = item.get("理由").and_then(serde_json::Value::as_str) {
        let reason = reason.trim();
        if !reason.is_empty() {
            detail.push('｜');
            detail.push_str(reason);
        }
    }
    Some(Issue { category, detail })
}

/// 五维一致性验收的闸面入口（`09-能力-小说与解构链.md:115-120-104`）。
///
/// 逐维调用一次 `chat.chat_json`（位点 `constory.dimension`），`match` 穷尽
/// [`Grade`] 的五个变体（提示词与分布统计由变体驱动）。任一维失败只记账、不
/// 影响其余维，故本函数**永不返回 `Err`**。
pub async fn five_dims(
    chapter: &Draft,
    planned: &Agenda,
    chat: &impl Port,
    sink: &mut dyn Sink,
) -> Report {
    let ctx = Ctx {
        kind: Model::ConstoryDimension,
        domain: Domain::Storygen,
        run_dir: None,
    };
    let mut planned_text = String::with_capacity(planned.events.len() * 48);
    for digest in &planned.events {
        // 计划事件摘要的指纹是 `kernel_schema::model::Digest`；`Display` 给 `sha256:<hex>`。
        planned_text.push_str(&format!("{}:{}\n", digest.eid, digest.digest));
    }
    let body = cut(&chapter.body);

    let mut categories: Vec<Grade> = Vec::with_capacity(Grade::ALL.len());
    let mut errors: Vec<Issue> = Vec::new();
    for category in Grade::ALL.iter().copied() {
        categories.push(category);
        let request = build(category, &planned_text, &body);
        match chat.chat_json(&request, &ctx).await {
            Err(_) => {
                sink.degrade(Kind::NarratorChannelAbsent, ctx, NOTE_HARD);
            }
            Ok(reply) => {
                let Some(raw) = reply.obj() else {
                    sink.degrade(Kind::AdapterBadJson, ctx, NOTE_BAD_JSON);
                    continue;
                };
                let Ok(value) = serde_json::from_str::<serde_json::Value>(raw.get()) else {
                    sink.degrade(Kind::AdapterBadJson, ctx, NOTE_BAD_JSON);
                    continue;
                };
                let Some(list) = value.get("errors").and_then(serde_json::Value::as_array) else {
                    sink.degrade(Kind::AdapterMissingKey, ctx, NOTE_MISSING);
                    continue;
                };
                for item in list {
                    match row(category, item) {
                        Some(row) => errors.push(row),
                        None => sink.degrade(Kind::AdapterMissingKey, ctx, NOTE_NO_QUOTE),
                    }
                }
            }
        }
    }

    let n_errors = count(errors.len());
    let mut by_category: BTreeMap<Grade, u32> = BTreeMap::new();
    for category in Grade::ALL.iter().copied() {
        by_category.insert(category, 0);
    }
    for error in &errors {
        if let Some(slot) = by_category.get_mut(&error.category) {
            *slot = slot.saturating_add(1);
        }
    }

    let words = count(chapter.body.chars().count());
    let ced = if words == 0 {
        0.0
    } else {
        widen(n_errors) / widen(words) * 1000.0
    };

    Report {
        categories,
        errors,
        n_errors,
        ced,
        by_category,
    }
}
