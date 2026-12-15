//! 人格核验任务面：按事实 / 性格 / 世界规则三类核验正文与人物画像是否一致。
//!
//! 纪律：
//!
//! - 本模块的 [`Request`] 与 `kernel_schema::port::Request` **同名不同物**：端口侧的请求面
//!   在本件一律起别名 [`PortRequest`]，不与本模块的 `pub struct Request` 同域并存。
//! - 内部**恰一次** `port.chat_json(..)`（经 `crate::llm` 的单一出口转调），返回体是
//!   `kernel_schema::chat_json::Reply`（九字段闭集）。
//! - **解析失败落 `State::Failed`**，不落「字典或空值」的兜底载荷（`08-能力-底座与叙事侧.md:2132`）。
//! - 画像只借引用：本件**不定义**画像类型、不复制画像字段（画像闭集在
//!   `kernel_schema::material_pack::Persona`，本件以 [`PersonaView`] 再导出之）。
//! - 提示词与 schema 各只一处：本件的 [`PSYCHE_PROMPT`]（系统提示词）与
//!   [`PSYCHE_SCHEMA`]（载荷 schema）**同处本件**——本位点的回包契约不分裂在两处。
//!
//! **为什么提示词不在注册表**：`kernel_schema::consts` 的位点归属分区表把
//! `Model::ConstructionPsychoanalyticScreen` 判给叙事侧（`narrative_agent::psyche_conf`），
//! 而核心侧注册表（`super::overrides::ENTRIES`）只承载核心侧自持位点
//! （§1.6 D9 / D10）⇒ 本位点不进注册表；本件的派发面与回包 schema 在本 crate，
//! 故提示词字面随本件自持（一位点一套契约），不另存一份到注册表里。
//!
//! **提示词面（判据与缺省）**：本位的判据段写在 [`PSYCHE_PROMPT`] 里——
//! 三类归属判据各一句：**事实类**（与送入材料里已确立的客观事实相抵触）、
//! **性格类**（与送入材料里写明的性格倾向相抵触）、**世界规则类**（与送入材料里
//! 写明的世界规则相抵触）；外加一条**归属唯一性**：一条违例只归一类，不得同时
//! 归两类，也不得把同一条违例拆成两条分归两类。引用域：被违反的画像约束与正文里
//! 抵触的那处都逐字取自送入材料。判据段不重复 [`PSYCHE_SCHEMA`] 已承载的字段名
//! 与取值域（那是 schema 的职责），只补 schema 承担不了的归属判定与引用域。

use kernel_schema::chat_json::{Reply, State};
use kernel_schema::port::{Ctx, Kind, Loud, Port, Request as PortRequest};
use kernel_schema::tuning::{
    NARRATIVE_CORE_OVERRIDES_MAX_NEW, NARRATIVE_CORE_OVERRIDES_TEMPERATURE,
};
use kernel_schema::{Domain, Model};
use serde::{Deserialize, Serialize};

use super::overrides::MODEL;

/// 画像的只读视图类型：本件只借其引用，不定义它、不复制画像字段。
pub use kernel_schema::material_pack::Persona as PersonaView;

// 违规分类闭集：事实 / 性格 / 世界规则（三变体，`match` 穷尽）。
//
// 落盘串即契约（`fact` / `trait` / `world_rule`），供结构化载荷的分类字段取值。
kernel_schema::wire_closed_set!(Category {
    Fact => "fact",
    Trait => "trait",
    WorldRule => "world_rule",
});

/// 违规行：一条被指认的越界。
#[derive(Clone, Debug)]
pub struct Violation {
    /// 违规分类。
    pub category: Category,
    /// 被违反的规则文本。
    pub rule: String,
    /// 佐证原文。
    pub evidence: String,
}

/// 核验结论。
#[derive(Clone, Debug)]
pub struct Outcome {
    /// 是否一致。
    pub consistent: bool,
    /// 违规清单。
    pub violations: Vec<Violation>,
}

/// 核验入参。
#[derive(Clone, Copy, Debug)]
pub struct Request<'a> {
    /// 人物名。
    pub name: &'a str,
    /// 人物画像（只读借用）。
    pub psyche: &'a PersonaView,
    /// 待核验的正文。
    pub text: &'a str,
}

/// 人格核验的错误面。
#[derive(Clone, Debug, thiserror::Error)]
pub enum Error {
    /// 推理层硬失败（L1 的 `Loud`）。
    ///
    /// 结构化结果的解析失败同样落这里（`Reply` 的 `Failed` 态），而不是落「字典或空值」的
    /// 兜底载荷（`08-能力-底座与叙事侧.md:2132`）。
    #[error("llm hard failure: {0}")]
    Loud(#[from] Loud),
}

/// 人格核验的位点：构造侧人格审位点。
const KIND: Model = Model::ConstructionPsychoanalyticScreen;

/// 人格核验的载荷 schema：一致性结论 + 违规清单。
///
/// 违例分类的取值域**由本件的 `Category` 闭集生成**（[`Category::WIRE`]），不手写第二份
/// enum 字面（闭集唯一，`02-crate与目标文件.md:21`）。
fn psyche_schema() -> String {
    let categories: Vec<serde_json::Value> = Category::WIRE
        .iter()
        .map(|wire| serde_json::Value::from(*wire))
        .collect();
    serde_json::json!({
        "type": "object",
        "properties": {
            "consistent": { "type": "boolean" },
            "violations": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "category": { "type": "string", "enum": categories },
                        "rule": { "type": "string" },
                        "evidence": { "type": "string" }
                    },
                    "required": ["category", "rule", "evidence"]
                }
            }
        },
        "required": ["consistent", "violations"]
    })
    .to_string()
}

/// 人格核验的系统提示词（判据 + 引用域 + 缺省）。
///
/// **本位点的提示词唯一真源**：注册表 `super::overrides::ENTRIES` 的
/// `ConstructionPsychoanalyticScreen` 行直接引用本常量（`pub` 是为跨子模块转引），
/// 不在注册表里另写一份字面。
///
/// 与 `narrative_agent::psyche_conf` 的画像补丁位点（`construction.persona_patch`）是
/// **两个任务**：本件判正文与画像是否一致并归三类违例（回包 `{consistent, violations}`）；
/// 那件给画像面补空键（回包画像 patch）。早前两者共用一个位点 ⇒ 同一位点两套互斥契约
/// （本轮复评抓出的 blocking 项）。已拆开。
///
/// 写法纪律：判据式四段（输入 / 判定 / 通过 / 缺省）；不写示例、不写词表；不重复
/// [`PSYCHE_SCHEMA`] 已承载的字段名与取值域（那是 schema 的职责）。
pub const PSYCHE_PROMPT: &str = "输入：待核验的正文与该人物的画像。\n\
     判定：正文与画像是否抵触——抵触 ⟺ 正文里的一处断言与画像相抵触；每条违例只归一类：\
     与送入材料里已确立的客观事实相抵触的归 fact，与送入材料里写明的性格倾向相抵触的归 trait，\
     与送入材料里写明的世界规则相抵触的归 world_rule。\n\
     通过：给出一致与否的结论与逐条违例；被违反的画像约束与正文里抵触的那处都逐字取自送入材料。\n\
     缺省：画像缺失时判为无违例（结论取一致、违例清单给空）。\n\
     一条违例只归一类：不得同时归两类，也不得把同一条违例拆成两条分归两类。";

/// 人格核验：一次结构化调用给出三分类的一致性结论。
///
/// 内部恰一次 `port.chat_json(..)`；结果体是 `Reply`（九字段闭集）。结果体是 `Failed` 态
/// ⇒ 解析失败 ⇒ 落 [`Error::Loud`]，**不**落「字典或空值」。
pub async fn run<P: Port + Sync>(port: &P, req: &Request<'_>) -> Result<Outcome, Error> {
    let port_req = PortRequest {
        model: String::from(MODEL),
        kind: KIND,
        system: String::from(PSYCHE_PROMPT),
        user: render(req),
        schema_json: Some(psyche_schema()),
        temperature: NARRATIVE_CORE_OVERRIDES_TEMPERATURE,
        max_new: NARRATIVE_CORE_OVERRIDES_MAX_NEW,
        timeout: None,
    };
    let ctx = Ctx {
        kind: KIND,
        domain: Domain::Storygen,
        run_dir: None,
    };
    let reply = crate::llm::chat_json(port, &port_req, &ctx).await?;
    let outcome = parse_outcome(&reply)?;
    Ok(outcome)
}

/// 入参渲染：人物名 + 画像 + 待核验正文。
fn render(req: &Request<'_>) -> String {
    format!(
        "人物：{}\n画像：{}\n正文：\n{}",
        req.name,
        persona_json(req.psyche),
        req.text
    )
}

/// 画像的 JSON 投影（不逐字段复制画像面）。
fn persona_json(psyche: &PersonaView) -> String {
    serde_json::to_string(psyche).unwrap_or_default()
}

/// 解析结果体：一致性结论 + 违规清单。
///
/// 结果体是 `Failed` 态、载荷缺字段、分类不在闭集内 ⇒ 一律落 [`Error::Loud`]，
/// 不落「字典或空值」。
fn parse_outcome(reply: &Reply) -> Result<Outcome, Error> {
    if reply.state() == State::Failed {
        return Err(Error::Loud(Loud {
            kind: Kind::AdapterBadJson,
            note: String::from("人格核验的结果体解析失败（state=failed）"),
        }));
    }
    let Some(obj) = reply.obj() else {
        return Err(Error::Loud(Loud {
            kind: Kind::AdapterBadJson,
            note: String::from("人格核验没有结构化载荷"),
        }));
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(obj.get()) else {
        return Err(Error::Loud(Loud {
            kind: Kind::AdapterBadJson,
            note: String::from("人格核验的载荷不是合法 JSON"),
        }));
    };
    let Some(consistent) = value.get("consistent").and_then(serde_json::Value::as_bool) else {
        return Err(Error::Loud(Loud {
            kind: Kind::AdapterBadJson,
            note: String::from("人格核验的载荷缺 consistent 字段"),
        }));
    };
    let Some(items) = value
        .get("violations")
        .and_then(serde_json::Value::as_array)
    else {
        return Err(Error::Loud(Loud {
            kind: Kind::AdapterBadJson,
            note: String::from("人格核验的载荷缺 violations 字段"),
        }));
    };
    let mut violations = Vec::with_capacity(items.len());
    for item in items {
        violations.push(parse_violation(item)?);
    }
    Ok(Outcome {
        consistent,
        violations,
    })
}

/// 解析一条违规行。
fn parse_violation(item: &serde_json::Value) -> Result<Violation, Error> {
    let Some(category_text) = item.get("category").and_then(serde_json::Value::as_str) else {
        return Err(Error::Loud(Loud {
            kind: Kind::AdapterBadJson,
            note: String::from("违规行缺 category 字段"),
        }));
    };
    let Ok(category) = Category::try_from(category_text) else {
        return Err(Error::Loud(Loud {
            kind: Kind::AdapterBadJson,
            note: String::from("违规行的 category 不在三分类闭集内"),
        }));
    };
    let Some(rule) = item.get("rule").and_then(serde_json::Value::as_str) else {
        return Err(Error::Loud(Loud {
            kind: Kind::AdapterBadJson,
            note: String::from("违规行缺 rule 字段"),
        }));
    };
    let Some(evidence) = item.get("evidence").and_then(serde_json::Value::as_str) else {
        return Err(Error::Loud(Loud {
            kind: Kind::AdapterBadJson,
            note: String::from("违规行缺 evidence 字段"),
        }));
    };
    Ok(Violation {
        category,
        rule: String::from(rule),
        evidence: String::from(evidence),
    })
}
