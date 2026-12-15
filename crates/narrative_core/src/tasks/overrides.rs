//! 意象任务注册与说话人批判任务面：`Handler` 注册表、`sys_prompt`、`run_task`、
//! `attribute_speakers_batch`。
//!
//! 纪律：
//!
//! - **注册表的作用域 = 核心侧自持位点**（`kernel_schema::consts::OWNED_BY_CORE`）：
//!   本表只承载本 crate 自持位点的系统提示词；叙事侧 / 小说侧 / 模拟侧 / 推演四步的位点
//!   归各自的归属 crate（一位点一套，见 §1.6 D9），本表既不持有也不复制它们的一份。
//! - **提示词只存在注册表一处**：[`sys_prompt`] 是本表位点的唯一读取口；本文件之外不落
//!   本表位点的提示词字面量（`psyche.rs` / `batched.rs` 各自位点的提示词随其**派发模块**
//!   自持，与该派发模块的回包 schema 同处一处）。
//! - **模块级 `static` 只此一项**：`TASK_TABLE` 是 `LazyLock`（`Deref` 只给 `&`），
//!   初始化路径上断言**注册表位点集 == 核心侧自持位点集**（漏登记一位 ⇒ 装配期
//!   fail-fast；非核心侧位点回流 ⇒ 同样失败）。
//! - **装箱只发生一次**：规格逐字的 `Handler`（HRTB + `'a`）是全仓唯一允许
//!   `Box<dyn Future>` 的位置，装箱发生在注册点 [`prepare`] 一处。
//! - 任务体是普通 `async fn`（不引异步 trait 宏）；`Port` 的异步出口是 RPITIT。

use std::future::Future;
use std::pin::Pin;
use std::sync::LazyLock;

use indexmap::IndexMap;
use kernel_schema::chat_json::{Reply, State};
use kernel_schema::consts::OWNED_BY_CORE;
use kernel_schema::port::{Ctx, Kind, Loud, Port, Request as PortRequest};
use kernel_schema::tuning::{
    NARRATIVE_CORE_OVERRIDES_MAX_NEW, NARRATIVE_CORE_OVERRIDES_TEMPERATURE,
};
use kernel_schema::{Domain, Model};

/// 任务入参面：位点 + 送进模型的正文。
#[derive(Clone, Debug)]
pub struct Args {
    /// 位点类别（`Model` 闭集）。
    pub kind: Model,
    /// 送进模型的正文。
    pub text: String,
}

/// 任务返回面：模型产出的正文。
#[derive(Clone, Debug)]
pub struct Outcome {
    /// 模型产出的正文。
    pub text: String,
}

/// 任务体类型：HRTB + `'a`（future 的生命周期跟着入参走）。
///
/// 规格逐字（`08-能力-底座与叙事侧.md:2065-2073`）：任务体是普通 `async fn`，装箱只发生在
/// 调用点一次（注册点 [`prepare`]），不引 `futures` 聚合 crate，也不必在每个注册点克隆入参。
pub type Handler =
    for<'a> fn(&'a Args) -> Pin<Box<dyn Future<Output = Result<Outcome, Error>> + Send + 'a>>;

/// 说话人批判的入参行：一段引语 + 候选说话人。
#[derive(Clone, Debug)]
pub struct Utterance {
    /// 引语正文。
    pub text: String,
    /// 候选说话人。
    pub candidates: Vec<String>,
}

/// 说话人批判的返回行：一条引语的归属判定。
///
/// **不携 `Method`**：`tasks/*` 是 S2、`quote_attr` 是 S3，S2 不得 `use` S3
/// （`00-实施总纲.md:453-454`），故本件与 `quote_attr` 之间无类型依赖。
#[derive(Clone, Debug)]
pub struct Judgment {
    /// 对应的入参下标（`group` 的下标）。
    pub item: usize,
    /// 判定的说话人。
    pub speaker: String,
    /// 置信度。
    pub confidence: f64,
}

/// 任务面的错误面。
#[derive(Clone, Debug, thiserror::Error)]
pub enum Error {
    /// 推理层硬失败（L1 的 `Loud`）。
    #[error("llm hard failure: {0}")]
    Loud(#[from] Loud),
    /// 注册表里没有该位点（或该位点不由本注册表承载）。
    #[error("未登记的任务位点：{}", kind.as_str())]
    UnknownKind {
        /// 未登记的位点。
        kind: Model,
    },
}

/// 任务层的模型名占位串。
pub(crate) const MODEL: &str = "narrative-core-task";

// 任务层的采样温度（统一口径）与单次生成上限（token）：数值单源在

/// 自由文本契约的 schema：模型只回一个正文串。
///
/// 本件自持这条契约的字面（§1.6 D12 ①）：自由文本契约的位点只有这一条回包面，
/// 随请求下发；结构化契约的位点走各自专属派发口（`attribute_speakers_batch` /
/// `crate::triggers::shape`），各自发自己的 schema ⇒ 同一提示词不得配两套 schema。
const TASK_SCHEMA: &str = r#"{"type":"object","properties":{"text":{"type":"string"}},"required":["text"],"additionalProperties":false}"#;

/// 说话人批判载荷的 schema：说话人 + 置信度。
const SPEAKER_SCHEMA: &str = r#"{"type":"object","properties":{"speaker":{"type":"string"},"confidence":{"type":"number"}},"required":["speaker","confidence"],"additionalProperties":false}"#;

/// 位点注册清单：位点 → 系统提示词。
///
/// **作用域 = 核心侧自持位点**（`kernel_schema::consts::OWNED_BY_CORE`，§1.6 D9 ② / D10）：
/// 本清单只承载本 crate 自持位点的提示词。非核心侧位点（叙事侧 `construction.*` /
/// `personality.reflect`、小说侧与模拟侧各位点、推演四步 `judge.*`）的提示词与回包契约
/// 住在各自的**归属模块**，本清单既不持有也不复制（§1.6 D11：推演四步的条目已删除，
/// 真源唯一在 `world_mech::judge`）。
///
/// **每条提示词的写法**（判据式，四段）：`输入`（本次判定的材料面）、`判定`
/// （命中/通过的判定式）、`通过`（什么算这次判定成立）、`缺省`（材料缺什么时怎么办）。
/// 硬纪律：
///
/// - **公式化**：判定写成闭集枚举 / 判定条件 / 允许与禁止的明确清单 / 缺省行为；
///   不写「酌情」「尽量」这类软措辞。
/// - **不写示例**：不出现示例值、示例 JSON、占位名。
/// - **不重复 schema 已承载的面**：字段名与取值域闭集由随请求下发的 schema 字面承担
///   （`TASK_SCHEMA` / `SPEAKER_SCHEMA` / `tasks/psyche.rs` 的 `PSYCHE_SCHEMA` /
///   `tasks/batched.rs` 的 `PROSE_SCHEMA` / `triggers.rs` 的形制化 schema），提示词只补
///   内容约束与引用域；不写 JSON 骨架。
/// - **不写词表**：不写「哪些字算 X」的判定表（关系类别取 `kernel_schema::consts::Bond`
///   四值闭集，那是类型层的事）。
/// - **引用域写清**：结论只能取自本次送入的材料面（逐字取用的地方逐字写明）。
/// - **单字符串回包要给承载形制**：回包是**一个文本串**（走 `TASK_SCHEMA` 的 `text` 键）
///   的位点，`通过` 段必须写清「逐点/逐条」的承载形制——每个待判点一行、一行一个结论、
///   行首逐字写出该点、结论词取该位点的结论闭集之一。不写形制，模型就自造分隔符
///   （旧项目实测的括号污染与尾部标点残片正是这么来的）。
pub const ENTRIES: &[(Model, &str)] = &[
    // 分块修订位点：提示词字面住在 `super::batched`（它的归属模块），此处**只转引**
    // 不另写一份——「一位点一套提示词」的落地形态（早前两处各写一份是本轮复评
    // 抓出的 blocking 项）。
    (Model::PolishChunk, super::batched::POLISH_PROMPT),
    // 人格核验位点：提示词字面住在 `super::psyche`（它的归属模块），此处只转引。
    (
        Model::ConstructionPsychoanalyticScreen,
        super::psyche::PSYCHE_PROMPT,
    ),
    (
        Model::PolishPairwise,
        "输入：两段候选正文与本次比较的要求。\n\
         判定：哪一段更合要求——更合 ⟺ 在要求列出的各项上满足得更完整。\n\
         通过：给出取舍结论与理由；理由逐条对应要求里的各项。\n\
         缺省：两段同样合要求时判为不可分，并写明不可分的理由。\n\
         只判这一件事：不改写正文，也不产出第三段。",
    ),
    (
        Model::ConstructionInsight,
        "输入：待分析的正文。\n\
         判定：人物的核心洞察——洞察 ⟺ 正文里能逐字指出的、这个人物对自己处境的关键认识。\n\
         通过：逐条给出洞察与其在正文里的出处；只给正文支持的洞察。\n\
         缺省：正文不足以支持任何洞察时给空集，并写明依据不足。",
    ),
    (
        Model::ReconcileCoverage,
        "输入：要求覆盖的情节点清单与待核对的正文。\n\
         判定：每个情点是否被覆盖——覆盖 ⟺ 该情点要求的内容在正文里出现（可换措辞，不得改变含义）。\n\
         通过：逐点给出结论，不给整体结论；每个情点一行，一行一个结论，行首逐字写出该情点，\
         结论词取已覆盖或未覆盖之一。\n\
         缺省：正文里找不到对应内容时该点判为未覆盖；情点清单为空时逐点结论为空并写明清单为空。",
    ),
    (
        Model::ReconcileCove,
        "输入：要求覆盖的因果线索清单与待核对的正文。\n\
         判定：每条线索是否被覆盖——覆盖 ⟺ 该线索的两端与两端之间的连接都在正文里出现。\n\
         通过：逐条给出结论，不给整体结论；每条线索一行，一行一个结论，行首逐字写出该线索，\
         结论词取已覆盖或未覆盖之一。\n\
         缺省：正文里找不到对应内容时该线索判为未覆盖；线索清单为空时逐条结论为空并写明清单为空。",
    ),
    (
        Model::ConstructionAgentTurnSelect,
        "输入：当前局面与一组候选行动。\n\
         判定：最恰当的一条——恰当 ⟺ 该行动与局面相符，且是候选里最能推进当前目标的一条。\n\
         通过：给出被选中的那一条，逐字取自候选，不得改写、不得拼接。\n\
         缺省：候选为空时给无可选，并写明候选为空；候选都不恰当时给无可选，并写明各自为何不恰当。",
    ),
    (
        Model::KnowledgeDetectBlanks,
        "输入：待检查的材料。\n\
         判定：两类问题各自成立 ⟺ 材料里有可指出的依据——缺失是该有内容而没有；\
         含糊是有内容但说不清。\n\
         通过：逐处给出问题与依据，并说明缺的是什么或哪里说不清。\n\
         缺省：材料既无缺失也无含糊处时给空集，并写明没有发现。",
    ),
    (
        Model::KnowledgeFill,
        "输入：待补全的材料与已知的补充材料。\n\
         判定：补入的每一处 ⟺ 已知材料里能逐字引到的内容。\n\
         通过：给出补全后的材料；不得引入已知材料之外的内容，也不得改写材料里已有的部分。\n\
         缺省：已知材料不足以补上某处缺口时那处不补，并写明依据不足。",
    ),
    (
        Model::StateBranchReport,
        "输入：当前状态与推演记录。\n\
         判定：可能的后续分支——分支 ⟺ 推演记录里能推出的一个走向。\n\
         通过：逐条给出分支的走向与关键引爆点；忠实于推演记录，不虚构未发生的细节。\n\
         缺省：推演记录不足以支撑任何分支时给空集，并写明依据不足。",
    ),
    (
        Model::GraphopsSummarizeHierarchy,
        "输入：给定结构的节点与边。\n\
         判定：层级关系——层级 ⟺ 结构里节点之间的包含关系（边自包含者指向被包含者）。\n\
         通过：逐层给出该层节点，同层并列；只依据送入的边，不虚构包含关系。\n\
         缺省：送入的边构不成层级（含环）时写明结构不成层级，并给出仍能判定的部分。",
    ),
    (
        Model::QuoteSpeaker,
        "输入：一条引语与该引语的候选说话人（本次判定只针对这一条引语）。\n\
         判定：这条引语的说话人——归属成立 ⟺ 候选里恰有一个与该引语相符。\n\
         通过：给出这条引语的说话人与置信度；说话人必须逐字等于候选里的那一个名字，\
         不得改写、不得拼接、不得取候选之外的名字（候选之外的名字一律不构成归属）。\n\
         缺省：候选为空时判为不可归属（说话人给空串、置信度取 0），并写明候选为空；\
         引语与候选都对不上时判为不可归属（说话人给空串、置信度取 0），并写明对不上的是哪一处。",
    ),
    (
        Model::TriggerShape,
        "输入：画像规则文本（逐条给出）与本次可用的目标状态名清单、事实键面清单。\n\
         判定：每条规则对应一条触发行——触发行 ⟺ 该行把这条规则表达成「条件成立即迁移到目标状态」的规则。\n\
         条件写法：事实键裸用即真值判定；键与值等值比较；条件可取反；多个条件可合取、可析取；\
         条件可加括号嵌套；被引用的键在事实面里缺失时该条件为假。\n\
         引用域：条件里引用的键与行的目标状态名只许取自本次送入的清单，不得引入清单之外的名字。\n\
         通过：逐条给出触发行，行的顺序与送入的规则顺序一致。\n\
         缺省：本次送入的规则条数为零时给空行集；不为零时逐条给行，行数与送入的规则条数一致；\
         某条规则无法表达成条件时该条的条件给空串，不虚构条件。\n\
         不得虚构规则文本里没有的事实。只输出规则行数组的 JSON，除此以外不输出别的内容。",
    ),
];

/// 结构化契约的位点：走各自专属派发口，**不进** [`TASK_TABLE`]。
///
/// 这不是「位点 → schema」映射表（§1.6 D12 ① 禁另建那种表）：它只声明**派发路径**
/// ——`quote.speaker` 由 [`attribute_speakers_batch`] 派发（回包面是说话人与置信度），
/// `trigger.shape` 由 `crate::triggers::shape` 派发（回包面是规则行数组）；
/// 其余核心侧自持位点的回包面是正文串，由 [`run_task`] 派发。
const STRUCTURED_KINDS: &[Model] = &[Model::QuoteSpeaker, Model::TriggerShape];

/// 任务注册表：位点 → 任务体。
///
/// 全仓**唯一**登记的模块级 `static`（`02-crate与目标文件.md:24`、`:30`）：`LazyLock` 的
/// `Deref` 只给 `&`，装配路径上断言**注册表位点集 == 核心侧自持位点集**
/// （`kernel_schema::consts::OWNED_BY_CORE`）——少登记一位位点即 fail-fast，不是运行期
/// 可以兜底的缺省；非核心侧位点回流进注册表同样在装配期失败（§1.6 D10）。
///
/// 表内只收**自由文本契约**的位点（回包面是正文串）；结构化契约的位点走各自专属派发口
/// （[`STRUCTURED_KINDS`]）。
pub static TASK_TABLE: LazyLock<IndexMap<Model, Handler>> = LazyLock::new(|| build_table(ENTRIES));

/// 按注册清单装配注册表；漏登记一位在装配期即 fail-fast。
///
/// 装配期的不变式（§1.6 D10 的落定形状，取代旧的「长度相等 + 逐位对齐 `Model::ALL`」）：
///
/// 1. `ENTRIES` 的位点集 **== `OWNED_BY_CORE`**（逐位点双向包含，顺序不敏感）——
///    核心侧位点漏登记 ⇒ 失败；非核心侧位点回流 ⇒ 失败；
/// 2. 每条提示词非空。
///
/// **强度不减**：核心侧位点漏登记仍在装配期失败；不再误报非核心侧位点（它们本就不属核心侧）。
fn build_table(entries: &[(Model, &str)]) -> IndexMap<Model, Handler> {
    assert_eq!(
        entries.len(),
        OWNED_BY_CORE.len(),
        "任务注册表漏登记位点：注册表长度与核心侧自持位点集不一致"
    );
    for kind in OWNED_BY_CORE {
        assert!(
            entries.iter().any(|(entry, _)| *entry == *kind),
            "任务注册表漏登记位点：核心侧自持位点 {kind:?} 未登记"
        );
    }
    for (kind, prompt) in entries {
        assert!(
            OWNED_BY_CORE.contains(kind),
            "任务注册表位点越界：{kind:?} 不由本注册表承载"
        );
        assert!(!prompt.is_empty(), "位点 {kind:?} 的提示词为空");
    }
    let mut table: IndexMap<Model, Handler> = IndexMap::with_capacity(OWNED_BY_CORE.len());
    for (kind, _) in entries {
        if STRUCTURED_KINDS.contains(kind) {
            // 结构化契约的位点走各自专属派发口，不进 `run_task` 的派发表。
            continue;
        }
        table.insert(*kind, prepare);
    }
    table
}

/// 注册点的任务体：装箱只发生这一次（规格逐字的 `|a: &Args| Box::pin(task(a))`）。
fn prepare<'a>(
    args: &'a Args,
) -> Pin<Box<dyn Future<Output = Result<Outcome, Error>> + Send + 'a>> {
    Box::pin(async move {
        Ok(Outcome {
            text: args.text.clone(),
        })
    })
}

/// 注册表内的提示词字面：按位点查（**不按位序下标**）。
///
/// 注册表收窄后「第 `i` 行 == `Model::ALL[i]`」的前提不成立（`Model::ALL` 是全仓所有
/// 位点的闭集，注册表只管核心侧），故取用一律**按位点查表**；位点不在注册表内 ⇒ `None`。
fn prompt_of(kind: Model) -> Option<&'static str> {
    ENTRIES
        .iter()
        .find(|(entry, _)| *entry == kind)
        .map(|(_, prompt)| *prompt)
}

/// 取某个位点的系统提示词。
///
/// **只对本注册表承载的位点成立**：位点不在注册表内 ⇒ `None`（该位点不由本注册表承载，
/// 它的提示词住在归属 crate）——**不给兜底文案**（一句兜底文案等于把副本换个位置
/// 存起来，§1.6 D9）。
///
/// **没有 fallback 形参**：注册表覆盖的每个位点的提示词必然在注册表里；缺一位是
/// **注册表自身**的缺陷（装配期 fail-fast，[`build_table`] 断言注册表位点集与
/// `OWNED_BY_CORE` 双向相等），不是调用点可以用一句兜底文案掩过去的运行期情况。
#[must_use]
pub fn sys_prompt(kind: Model) -> Option<String> {
    prompt_of(kind).map(String::from)
}

/// 位点派发面：按 `kind` 取任务体并执行一次结构化调用。
///
/// 本函数是**唯一**进 [`TASK_TABLE`] 的派发口（`05-涌现叙事与小说构造.md:232`）：未登记的
/// `kind`（含结构化契约的位点——它们走各自专属派发口）落 [`Error::UnknownKind`]；
/// 推理层硬失败落 [`Error::Loud`]。
///
/// **只服务自由文本契约的位点**：回包面是正文串，故发该契约自带的 schema 字面
/// （[`TASK_SCHEMA`]）；结构化契约的位点走 `tasks::psyche::run` /
/// [`attribute_speakers_batch`] / `crate::triggers::shape`，各自发自己的 schema
/// ⇒ 同一提示词配两套 schema 在结构上不可表达（§1.6 D12 ②）。
pub async fn run_task<P: Port + Sync>(
    port: &P,
    kind: Model,
    args: &Args,
) -> Result<Outcome, Error> {
    // let-else 提前退出：注册表里没有该位点 ⇒ 未知位点。
    let Some(task_fn) = TASK_TABLE.get(&kind) else {
        return Err(Error::UnknownKind { kind });
    };
    let Some(system) = sys_prompt(kind) else {
        return Err(Error::UnknownKind { kind });
    };
    let prepared = task_fn(args).await?;
    let req = PortRequest {
        model: String::from(MODEL),
        kind,
        system,
        user: prepared.text,
        schema_json: Some(String::from(TASK_SCHEMA)),
        temperature: NARRATIVE_CORE_OVERRIDES_TEMPERATURE,
        max_new: NARRATIVE_CORE_OVERRIDES_MAX_NEW,
        timeout: None,
    };
    let ctx = Ctx {
        kind,
        domain: Domain::Storygen,
        run_dir: None,
    };
    let reply = crate::llm::chat_json(port, &req, &ctx).await?;
    let text = task_text(&reply)?;
    Ok(Outcome { text })
}

/// 说话人批判：逐条判定引语的说话人。
///
/// 返回长度恒等于 `group.len()`（一条引语一条判定）；某条解析失败 ⇒ 整批判定失败
/// （[`Error::Loud`]），本件不做「猜一个说话人」的兜底。
///
/// 位点是 `Model::QuoteSpeaker`（`quote.speaker`）：引语说话人归属的专属位点，落在
/// 本 crate（§1.6 D12 ③）；其系统提示词在注册表（[`sys_prompt`]），回包 schema 字面在本件
/// （[`SPEAKER_SCHEMA`]）⇒ 一位点一套契约。
pub async fn attribute_speakers_batch<P: Port + Sync>(
    port: &P,
    group: &[Utterance],
    persons: &[String],
    rel_ctx: &[String],
) -> Result<Vec<Judgment>, Error> {
    let kind = Model::QuoteSpeaker;
    let Some(system) = sys_prompt(kind) else {
        return Err(Error::UnknownKind { kind });
    };
    let mut verdicts = Vec::with_capacity(group.len());
    for (index, item) in group.iter().enumerate() {
        let req = PortRequest {
            model: String::from(MODEL),
            kind,
            system: system.clone(),
            user: speaker_input(item, persons, rel_ctx),
            schema_json: Some(String::from(SPEAKER_SCHEMA)),
            temperature: NARRATIVE_CORE_OVERRIDES_TEMPERATURE,
            max_new: NARRATIVE_CORE_OVERRIDES_MAX_NEW,
            timeout: None,
        };
        let ctx = Ctx {
            kind,
            domain: Domain::Storygen,
            run_dir: None,
        };
        let reply = crate::llm::chat_json(port, &req, &ctx).await?;
        let (speaker, confidence) = speaker_of(&reply)?;
        verdicts.push(Judgment {
            item: index,
            speaker,
            confidence,
        });
    }
    Ok(verdicts)
}

/// 从结果体取模型产出的正文。
///
/// 结果体是 `Failed` 态 ⇒ 解析失败，落 `Loud`（**不**落「字典或空值」的兜底载荷）。
fn task_text(reply: &Reply) -> Result<String, Error> {
    if reply.state() == State::Failed {
        return Err(Error::Loud(Loud {
            kind: Kind::AdapterBadJson,
            note: String::from("任务调用失败（state=failed）"),
        }));
    }
    let Some(obj) = reply.obj() else {
        return Err(Error::Loud(Loud {
            kind: Kind::AdapterBadJson,
            note: String::from("任务调用没有结构化载荷"),
        }));
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(obj.get()) else {
        return Err(Error::Loud(Loud {
            kind: Kind::AdapterBadJson,
            note: String::from("任务载荷不是合法 JSON"),
        }));
    };
    match value.get("text").and_then(serde_json::Value::as_str) {
        Some(text) => Ok(String::from(text)),
        None => Err(Error::Loud(Loud {
            kind: Kind::AdapterBadJson,
            note: String::from("任务载荷缺 text 字段"),
        })),
    }
}

/// 说话人批判的入参文本：引语 + 候选 + 人物表 + 关系上下文。
fn speaker_input(item: &Utterance, persons: &[String], rel_ctx: &[String]) -> String {
    format!(
        "引语：{}\n候选：{}\n人物：{}\n关系上下文：{}",
        item.text,
        item.candidates.join("、"),
        persons.join("、"),
        rel_ctx.join("、")
    )
}

/// 从结果体取说话人与置信度。
fn speaker_of(reply: &Reply) -> Result<(String, f64), Error> {
    if reply.state() == State::Failed {
        return Err(Error::Loud(Loud {
            kind: Kind::AdapterBadJson,
            note: String::from("说话人批判失败（state=failed）"),
        }));
    }
    let Some(obj) = reply.obj() else {
        return Err(Error::Loud(Loud {
            kind: Kind::AdapterBadJson,
            note: String::from("说话人批判没有结构化载荷"),
        }));
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(obj.get()) else {
        return Err(Error::Loud(Loud {
            kind: Kind::AdapterBadJson,
            note: String::from("说话人批判载荷不是合法 JSON"),
        }));
    };
    let Some(speaker) = value.get("speaker").and_then(serde_json::Value::as_str) else {
        return Err(Error::Loud(Loud {
            kind: Kind::AdapterBadJson,
            note: String::from("说话人批判载荷缺 speaker 字段"),
        }));
    };
    let Some(confidence) = value.get("confidence").and_then(serde_json::Value::as_f64) else {
        return Err(Error::Loud(Loud {
            kind: Kind::AdapterBadJson,
            note: String::from("说话人批判载荷缺 confidence 字段"),
        }));
    };
    Ok((String::from(speaker), confidence))
}

#[cfg(test)]
mod tests {
    #![expect(clippy::unwrap_used, reason = "测试")]

    use kernel_schema::Model;
    use kernel_schema::consts::OWNED_BY_CORE;

    use super::{ENTRIES, STRUCTURED_KINDS, build_table, prompt_of, sys_prompt};

    #[test]
    fn every_registered_kind_has_a_non_empty_prompt() {
        for (kind, prompt) in ENTRIES {
            assert!(!prompt.is_empty(), "位点 {kind:?} 的提示词为空");
        }
        let last = ENTRIES.last().unwrap();
        assert!(!last.1.is_empty());
    }

    #[test]
    #[should_panic(expected = "任务注册表漏登记位点")]
    fn missing_one_kind_panics_at_build_time() {
        let short = &ENTRIES[..ENTRIES.len() - 1];
        let _table = build_table(short);
    }

    #[test]
    fn registry_matches_the_core_owned_partition() {
        let table = build_table(ENTRIES);
        // 位点集 == 核心侧自持位点集（双向包含，顺序不敏感）。
        assert_eq!(ENTRIES.len(), OWNED_BY_CORE.len());
        for kind in OWNED_BY_CORE {
            assert!(
                ENTRIES.iter().any(|(entry, _)| entry == kind),
                "核心侧位点 {kind:?} 未登记"
            );
        }
        for (kind, _) in ENTRIES {
            assert!(
                OWNED_BY_CORE.contains(kind),
                "位点 {kind:?} 不由本注册表承载"
            );
        }
        // 结构化契约的位点不进 `run_task` 的派发表。
        for kind in STRUCTURED_KINDS {
            assert!(!table.contains_key(kind), "位点 {kind:?} 不该进派发表");
        }
        assert_eq!(table.len(), OWNED_BY_CORE.len() - STRUCTURED_KINDS.len());
    }

    #[test]
    fn non_core_kinds_have_no_prompt_here() {
        // 非核心侧位点：本注册表不承载 ⇒ 取不到提示词，也**没有兜底文案**。
        assert!(sys_prompt(Model::JudgeClassify).is_none());
        assert!(sys_prompt(Model::ConstructionProfileConsistency).is_none());
        assert!(sys_prompt(Model::PolishRewrite).is_none());
        assert!(prompt_of(Model::NarratorChapter).is_none());
        // 核心侧位点：取得到且非空。
        for kind in OWNED_BY_CORE {
            let prompt = sys_prompt(*kind).unwrap_or_default();
            assert!(!prompt.is_empty(), "位点 {kind:?} 的提示词为空");
        }
    }
}
