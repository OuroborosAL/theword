//! 原过程叙事出口：成文 / 渲染单点 / 机械兜底 / 逐角色可见性投影 / 低语送达。
//!
//! 三条边界（§8.7）：
//!
//! 1. **事实面零新增**：正文里每条事件都来自窗口；渲染只排版。超预算时显式丢并记账
//!    （[`Out::dropped`] 计数 + 逐条 `sink.degrade(Kind::NarratorBudgetDropped, ..)`），
//!    不静默截断。
//! 2. **渲染是单点**：[`render_lines`] 是素材渲染的唯一实现（[`mechanical_chapter`] 也经它取行）。
//! 3. **兜底路径永不发请求**：[`mechanical_chapter`] 是纯同步 `fn`，签名里没有 `async`、没有
//!    `P: Port` 泛型参 —— 「兜底不发请求」由类型层保证。
//!
//! 口径登记（规格未定处的落法，逐条在本文件注明）：

use core::fmt::Write as _;

use kernel_schema::chat_json::State as ReplyState;
use kernel_schema::consts::{Domain, Model};
use kernel_schema::model::Digest;
use kernel_schema::port::{Ctx, Kind as PortKind, Loud, Port, Request, Sink};
use kernel_schema::tuning::{
    CHAR_BUDGET, LINE_CAP, MIN_NEW, NARRATIVE_SIM_NARRATOR_CHARS_PER_TOKEN,
    NARRATIVE_SIM_NARRATOR_MAX_NEW, NARRATIVE_SIM_NARRATOR_TEMPERATURE,
};
use llm_client::grammar::{Schema, Violation, check_closed};
use narrative_core::adapter_worldsim::View;
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;

use crate::director::{Beat, Window};
use crate::knowledge::{Base, Item, Kid};

// 成文来源两态：LLM 成文 / 机械兜底。两条路径产出同一个 `Draft` 类型，闭集由宏声明。
//
// 待定口径：规格只规定「区分 LLM 成文与机械兜底两种产出」，未固定落盘串；此处取
// `composed` / `mechanical`（与 `snake_case` 同形），宏的字面即唯一词面（不另写词表）。
kernel_schema::wire_closed_set!(State {
    Composed => "composed",
    Mechanical => "mechanical",
});

/// 章节草稿：九字段闭集（§8.7「`Draft` 的字段」）。
///
/// 随章节草稿落盘并被下游闸读取，故 `deny_unknown_fields`：键面由 `struct` 固定，运行期再做
/// 键面断言是多余的。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Draft {
    /// 成文来源两态：`Composed` = LLM 成文，`Mechanical` = 机械兜底。
    pub state: State,
    /// 章名。
    pub title: String,
    /// 一句话概括本章。
    pub tldr: String,
    /// 正文。
    pub body: String,
    /// 旁注（读者可见而角色不可见的暗流）。
    pub asides: Vec<Aside>,
    /// 低语候选（`目标角色: 提示` 形态，由 [`deliver_whispers`] 落账）。
    pub whisper_options: Vec<String>,
    /// 本稿对应的窗口章号。
    pub window_no: u32,
    /// 本稿对应窗口的内容指纹。
    pub cut_digest: Digest,
    /// 渲染预算丢弃的行数（与 [`Out::dropped`] 同源）。
    pub dropped: u32,
}

/// 旁注条目。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Aside {
    /// 旁注正文。
    pub text: String,
}

/// 渲染产物：`dropped` 与 `lines` 永远一起返回（§8.7「`Out` 是结构体不是元组」）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Out {
    /// 渲染出的行（已拼入 `[kind] ` 前缀等派生文本）。
    pub lines: Vec<String>,
    /// 因预算丢弃的行数。
    pub dropped: u32,
}

/// 送达的低语（[`deliver_whispers`] 的产出）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Whisper {
    /// 低语正文。
    pub text: String,
}

/// 叙事侧的成文错误面（契约表 `01-契约与错误面.md:189`）。
///
/// 唯一变体 `Loud(#[from] Loud)`：成文恰一次 `chat_json`，硬失败照原样上抛。
/// `State::Failed` 是**返回值**不是失败面（它落机械兜底章）。
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// 推理层硬失败。
    #[error(transparent)]
    Loud(#[from] Loud),
}

/// 行预算：由字符预算与单行上限上取整派生（`17 × 120 ≥ 2000`）。
///
/// 上取整照规格 §11.11.5 的派生式 `(CHAR_BUDGET + LINE_CAP - 1) / LINE_CAP` 落，写成等值的
/// `div_ceil`（`clippy::manual_div_ceil` 在 `-D warnings` 下是硬门禁，逐字节同值）；本模块不写
/// 第三个字面，也不把 2000 静默截成 1920。
const LINE_BUDGET: usize = CHAR_BUDGET.div_ceil(LINE_CAP);

// 派生式的自检：行预算是满足 `LINE_BUDGET * LINE_CAP >= CHAR_BUDGET` 的最小整数（不写字面）。
const _: () = assert!(LINE_BUDGET * LINE_CAP >= CHAR_BUDGET);
const _: () = assert!((LINE_BUDGET - 1) * LINE_CAP < CHAR_BUDGET);

/// 成文位点的模型名。
const MODEL: &str = "narrative-sim-narrator";

/// 成文的 system 段：只约束角色与事实面（事实永远来自事件日志）。
///
/// 自我指涉禁令**不在**本段：它是内容约束（见 [`CONTENT_RULES`] 第五条，范围是全部文本值），
/// 放在角色设定段里会与内容约束段各持一份、两份管的范围还不一样（自相矛盾）。
/// 语种要求（中文）留在本段——它是角色设定面，不在自我指涉禁令的射程内。
const SYSTEM: &str = "你是小说世界推演引擎的叙述者：全知的观察者，不参与行动。\
你把事件日志写成结构化章节，绝不虚构日志之外的事实。\
全部输出使用中文。";

/// 成文的输出 schema（标题 / 概要 / 正文 / 旁注 / 低语五项 + 旁注条数上限）。
///
/// 必填面（`required` 五键）与旁注条数上限（`asides.maxItems`）都由本字面承载：计数约束属回包
/// 契约的形状面，schema 是它的天然承载（参照实现 `storygen/sim/narrator.py:52` 的「0-3 条」
/// 与 `:201` 的 `[:3]`）。提示词不复述这个数字。
///
/// 本字面是**唯一**承载面：客户端闭集复核（`llm_client::grammar::check_closed`）与 crate 内
/// 第二道 fail-closed 判的是同一份文本，故两处判据不可能漂移。
///
/// `additionalProperties:false` 承载「契约外键」这一类：回包里出现 schema 没有的键即越出
/// 闭合字面（客户端复核不查这一项，故本模块的 [`contract_of`] 自己判，落
/// `AdapterUnknownKey`——见 §1.2 的故障语义表）。
const SCHEMA: &str = r#"{"type":"object","properties":{"title":{"type":"string"},"tldr":{"type":"string"},"body":{"type":"string"},"asides":{"type":"array","maxItems":3,"items":{"type":"string"}},"whisper_options":{"type":"array","items":{"type":"string"}}},"required":["title","tldr","body","asides","whisper_options"],"additionalProperties":false}"#;

/// 成文的输出内容约束（五条，公式化）。
///
/// 键名在本段只作约束的**绑定键**（约束必须挂在某个键上才有意义），类型 / 必填 / 嵌套层级
/// 一律由 [`SCHEMA`] 承载、本段不重述；段内不出现示例值、示例 JSON、占位名与判定词表。
///
/// 「未还之债」段按**条件式**措辞：输入面是条件生成的（窗口无债务时提示词里没有这一段），
/// 约束二与约束三都按「输入给出该段时」写，否则约束与输入面互相矛盾。
///
/// 不写段（本位点提示词不写什么）：不写 `{"title": …}` 一类键值骨架（SCHEMA 已承载）；不写
/// 「章名」「一句话概括本章」一类占位名；不写示例事件或示例角色名。
const CONTENT_RULES: &str = "\
内容约束(五条, 逐条满足):
一、title 是本章事件的概括, 不得出现本窗口事件之外的信息; tldr 是一句话, 且只能由本窗口事件推出。
二、body 段落数 ∈ [2,4]; 本窗口事件的每一条都必须出现; 除事件外, body 只写输入给出的\
世界设定、当前张力、出场角色与未还之债段里的信息; 输入没有给出未还之债段时, 不引用该段的信息。
三、asides 每条是一个读者可见而角色不可见的暗流, 且必须在输入给出的当前张力段或未还之债段里有据; 输入没有给出未还之债段时, 只以当前张力段为据。
四、whisper_options 每条由目标角色名与一句针对该角色的提示组成, 两段之间用一个半角冒号分隔; 目标角色名必须取自出场角色段。
五、不得出现「叙述者」「旁白」等自我指涉; 这一条管全部文本值(title、tldr、body、asides 与 whisper_options 的每一项)。
只输出 JSON。";

/// 机械兜底章的占位正文（空窗口的唯一一行）。
const NO_EVENTS: &str = "(本窗口无事件)";

/// 机械兜底章的一句话概要。
const MECHANICAL_TLDR: &str = "(预算兜底: 事件流水, 无叙事)";

/// LLM 返回体的载荷面（私有：只在本模块的反序列化点使用，不是公开接口）。
///
/// 五项与 [`SCHEMA`] 的 `required` 一一对应，**没有** `#[serde(default)]`：缺键不是「空串默认值」
/// 那样的合法载荷，而是整份回包不合契约（§3 `narrator.rs`「回包契约面」条）⇒ 记
/// [`PortKind::AdapterMissingKey`] ⇒ 落机械兜底章。
///
/// 逐键默认**不采用**：那会把一份不合契约的回包拆成「部分合法」，且正文为空的
/// `State::Composed` 章节会被下游当章节用（正文为空不是可接受的降级）。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Payload {
    /// 章名。
    title: String,
    /// 一句话概括。
    tldr: String,
    /// 正文。
    body: String,
    /// 旁注条目（字符串形态）。
    asides: Vec<String>,
    /// 低语候选（`目标角色: 提示` 形态）。
    whisper_options: Vec<String>,
}

/// 成文回包的一次契约判定：不合契约时的降级 kind 与说明。
///
/// kind 取 §1.2 的故障语义表在成文位点的落法；通道缺席由 [`chapter`] 在判回包状态时直接
/// 落账，不走本面（本面只判「回包不合契约」那几类）。
struct Fault {
    /// 降级 kind（叙事域的四个适配类变体之一）。
    kind: PortKind,
    /// 降级说明（短句，进账本）。
    note: &'static str,
}

/// 成文：恰一次 `chat_json`，不重试、不循环；出境闸在 `chat_json` 出口内完成。
///
/// 章节的 `log_tail` 不作为并列形参 —— 它是 `world` 的字段（§8.7「成文的 LLM 契约」）。
///
/// 失败三态落地（§8.7）：`Ok` 且合契约 ⇒ 正常成文；其余（空 / 失败 / 不合契约）都落机械兜底章
/// （[`State::Mechanical`]）并把渲染的丢弃计数带进 [`Draft::dropped`] —— 降级不是失败面。
///
/// **判别顺序**（§3 `narrator.rs`「回包契约面」条）：先判回包状态（空 / 失败 ⇒ 通道缺席
/// [`PortKind::NarratorChannelAbsent`]），再判载荷（必填键齐否 ⇒ 缺键
/// [`PortKind::AdapterMissingKey`]；形状与类型 ⇒ 不可解析 [`PortKind::AdapterBadJson`]）。
/// 「回包不合契约」**不**记成通道缺席：那是两套故障语义记同一笔账。
///
/// # Errors
///
/// [`Error::Loud`]：唯一那次 `chat_json` 的硬失败。
pub async fn chapter<P: Port + Sync>(
    llm: &P,
    world: &View,
    brief: &Window,
    sink: &mut dyn Sink,
) -> Result<Draft, Error> {
    let rendered = render_lines(brief, CHAR_BUDGET, LINE_CAP, sink);
    let user = prompt(world, brief);
    let req = Request {
        model: String::from(MODEL),
        kind: Model::NarratorChapter,
        system: String::from(SYSTEM),
        max_new: max_new_for(&user),
        user,
        schema_json: Some(String::from(SCHEMA)),
        temperature: NARRATIVE_SIM_NARRATOR_TEMPERATURE,
        timeout: None,
    };
    let ctx = Ctx {
        kind: Model::NarratorChapter,
        domain: Domain::Storygen,
        run_dir: None,
    };
    // 恰一次：本函数内只有这一处 `chat_json`，不重试、不循环。
    let reply = llm.chat_json(&req, &ctx).await?;

    if reply.state() != ReplyState::Ok {
        sink.degrade(
            PortKind::NarratorChannelAbsent,
            degrade_ctx(),
            "成文回包空或失败：落机械兜底章",
        );
        return Ok(mechanical_with(brief, rendered.dropped));
    }
    let Some(raw) = reply.obj() else {
        sink.degrade(
            PortKind::AdapterBadJson,
            degrade_ctx(),
            "成文回包无载荷：落机械兜底章",
        );
        return Ok(mechanical_with(brief, rendered.dropped));
    };
    match contract_of(raw) {
        Ok(payload) => Ok(composed(brief, payload, rendered.dropped)),
        Err(fault) => {
            sink.degrade(fault.kind, degrade_ctx(), fault.note);
            Ok(mechanical_with(brief, rendered.dropped))
        }
    }
}

/// 判一次回包是否合契约：合 ⇒ 出载荷；不合 ⇒ 出故障面（降级 kind + 说明）。
///
/// 判别顺序（§3 `narrator.rs`「回包契约面」条）：
///
/// 1. 顶层不是对象 ⇒ 不可解析（[`PortKind::AdapterBadJson`]）；
/// 2. 必填键缺任一 ⇒ 缺键（[`PortKind::AdapterMissingKey`]）——键在不在回包里逐键判，
///    不靠解析错误信息里的措辞；
/// 3. 顶层键的 `maxItems` 越界（旁注条数超上限）⇒ 不合契约（[`PortKind::AdapterBadJson`]），
///    **不截断、不丢行**；
/// 4. 字段类型不符 ⇒ 不可解析（[`PortKind::AdapterBadJson`]）。
///
/// 必填面与条数上限都取自 [`SCHEMA`]：判据走客户端闭集复核用的同一份只读视图
/// （`llm_client::grammar::check_closed`），本模块不另写一份必填键表、也不另写一个上限数字
/// ——同一契约只许一处定义，两道判据因此不可能漂移。
fn contract_of(raw: &RawValue) -> Result<Payload, Fault> {
    // 视图只作「字面可解析」的守卫（`check_closed` 收 schema **文本** + 载荷**值**）。
    let Some(_schema) = Schema::from_json(SCHEMA) else {
        return Err(Fault {
            kind: PortKind::AdapterBadJson,
            note: "成文 schema 字面不可解析：落机械兜底章",
        });
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(raw.get()) else {
        return Err(Fault {
            kind: PortKind::AdapterBadJson,
            note: "成文回包不是合法 JSON：落机械兜底章",
        });
    };
    if !value.is_object() {
        return Err(Fault {
            kind: PortKind::AdapterBadJson,
            note: "成文回包顶层不是对象：落机械兜底章",
        });
    }
    // 契约外键：回包里出现 schema 未声明的键 ⇒ 越出闭合字面，记 `AdapterUnknownKey`
    // （与「回包不可解析」分开：那是 `AdapterBadJson`，见 §1.2 的故障语义表）。
    // 客户端闭集复核只查 required / enum / maxItems 三项，不查 `additionalProperties`；
    // 但 [`Payload`] 带 `#[serde(deny_unknown_fields)]`，故下面反序列化失败时可用
    // 「键集是否等于 `Payload` 的字段集」把「多键」与「类型错」分开——多键记
    // `AdapterUnknownKey`，其余记 `AdapterBadJson`。字段集由 `Payload` 的定义单源承载，
    // 不在本函数里另写一份键名清单。
    match check_closed(SCHEMA, &value) {
        Ok(()) => {}
        Err(Violation::MissingRequired(_)) => {
            return Err(Fault {
                kind: PortKind::AdapterMissingKey,
                note: "成文回包缺必填键：落机械兜底章",
            });
        }
        Err(Violation::TooManyItems { .. }) => {
            return Err(Fault {
                kind: PortKind::AdapterBadJson,
                note: "成文回包旁注条数超上限：落机械兜底章",
            });
        }
        Err(Violation::NotInEnum { .. }) => {
            return Err(Fault {
                kind: PortKind::AdapterKindOutOfSet,
                note: "成文回包取值越集：落机械兜底章",
            });
        }
    }
    // 反序列化同时承担「契约外键」判定：`Payload` 带 `deny_unknown_fields`，故
    // `unknown field` 一类错误码 = 回包含 schema 未声明的键 ⇒ `AdapterUnknownKey`；
    // 其余（类型错、缺键以外的不合形状）仍记 `AdapterBadJson`。
    serde_json::from_value::<Payload>(value).map_err(|err| {
        let unknown_key = err.to_string().contains("unknown field");
        Fault {
            kind: if unknown_key {
                PortKind::AdapterUnknownKey
            } else {
                PortKind::AdapterBadJson
            },
            note: if unknown_key {
                "成文回包含契约外键：落机械兜底章"
            } else {
                "成文回包字段类型不合契约：落机械兜底章"
            },
        }
    })
}

/// 机械兜底章 + 渲染丢弃计数（降级路径的统一出口）。
fn mechanical_with(brief: &Window, dropped: u32) -> Draft {
    let mut draft = mechanical_chapter(brief);
    draft.dropped = dropped;
    draft
}

/// 素材渲染单点：行预算 + 丢弃计数。
///
/// 行预算由 `char_budget` 与 `line_cap` 上取整派生（不写第三个字面）。逐事件渲染
/// `[tag] who: text`：行数上限与字符预算两者取严，超出的行显式丢弃并计数，不静默截断。
///
/// 同输入两次调用的 `lines` 逐条相等（单点渲染，无并行派生）。
///
/// 每一条被预算丢掉的行逐条落 `Kind::NarratorBudgetDropped` 降级账（§8.11：降级不走 `Err`），
/// 账数恒等于 [`Out::dropped`]——验收断言的就是这条同源关系。
#[must_use]
pub fn render_lines(
    brief: &Window,
    char_budget: usize,
    line_cap: usize,
    sink: &mut dyn Sink,
) -> Out {
    let out = select_lines(brief, char_budget, line_cap);
    for _ in 0..out.dropped {
        sink.degrade(
            PortKind::NarratorBudgetDropped,
            degrade_ctx(),
            "叙事渲染超预算：显式丢行并记账",
        );
    }
    out
}

/// 渲染的纯实现（单点，私有）：行预算 + 丢弃计数，不持账本。
///
/// [`render_lines`] 只负责把 [`Out::dropped`] 记进账本；[`mechanical_chapter`] 预算不设上限
/// （丢弃恒 0）故直接取本函数——渲染逻辑仍只有这一处。
fn select_lines(brief: &Window, char_budget: usize, line_cap: usize) -> Out {
    let total = u32::try_from(brief.events.len()).unwrap_or(u32::MAX);
    if line_cap == 0 {
        return Out {
            lines: Vec::new(),
            dropped: total,
        };
    }
    // 规范参数对（成文 / 兜底两条路径都传这一对）直接用派生常量 [`LINE_BUDGET`]，不在运行期
    // 重算同一组数；调用方自带参数时按同一上取整口径派生（不写第三个字面，且用
    // `saturating_add` —— 兜底路径传 `usize::MAX` 表示不设上限）。
    let mut line_budget = LINE_BUDGET;
    if char_budget != CHAR_BUDGET || line_cap != LINE_CAP {
        line_budget = char_budget.div_ceil(line_cap);
    }
    let mut lines: Vec<String> = Vec::with_capacity(line_budget.min(brief.events.len()));
    let mut used = 0usize;
    for beat in &brief.events {
        let line = line_of(beat);
        let chars = line.chars().count();
        if lines.len() >= line_budget || used.saturating_add(chars) > char_budget {
            continue;
        }
        used = used.saturating_add(chars);
        lines.push(line);
    }
    let kept = u32::try_from(lines.len()).unwrap_or(u32::MAX);
    Out {
        lines,
        dropped: total.saturating_sub(kept),
    }
}

/// 零 LLM 兜底成文：纯同步 `fn`，签名里无 `async`、无 `P: Port` 泛型参。
///
/// 产物 `body` 的行数与窗口事件条数一致（渲染时不设预算上限，故零丢弃），且不含提示词残留；
/// 空窗口产出 [`NO_EVENTS`] 占位章。
#[must_use]
pub fn mechanical_chapter(window: &Window) -> Draft {
    let rendered = select_lines(window, usize::MAX, LINE_CAP);
    let body = if rendered.lines.is_empty() {
        String::from(NO_EVENTS)
    } else {
        rendered.lines.join("\n")
    };
    let mut title = String::with_capacity(16);
    let _ = write!(title, "第{}章(流水)", window.no);
    Draft {
        state: State::Mechanical,
        title,
        tldr: String::from(MECHANICAL_TLDR),
        body,
        asides: Vec::new(),
        whisper_options: Vec::new(),
        window_no: window.no,
        cut_digest: window_digest(window),
        dropped: rendered.dropped,
    }
}

/// 逐角色可见性投影：借出切片、不复制事件（§11.11.9）。
///
/// 可见判据：事件的参与者面是该角色（`Beat::who`）。两个视角的并集等于窗口事件全集 ——
/// 每条事件至多落进一个视角，且每条的 `who` 都至少匹配自己。
#[must_use]
pub fn project_for<'a>(window: &'a Window, who: &str) -> Vec<&'a Beat> {
    window
        .events
        .iter()
        .filter(|beat| beat.who == who)
        .collect()
}

/// 低语送达：从章节草稿的 `whisper_options` 取候选，逐条落进知识包，返回送达记录。
///
/// 解析口径（参照实现 `storygen/sim/narrator.py:203-213` 的归一化）：把全角冒号归一为半角，
/// 按首个 `:` 切成「目标角色」与「提示」，两侧空白剥净；任一侧为空的行丢弃。
pub fn deliver_whispers(kb: &mut Base, ch: &Draft, at: &str, round_no: i64) -> Vec<Whisper> {
    let mut out: Vec<Whisper> = Vec::with_capacity(ch.whisper_options.len());
    for raw in &ch.whisper_options {
        let normalized = raw.replace('：', ":");
        let Some((target, note)) = normalized.split_once(':') else {
            continue;
        };
        let target = target.trim();
        let note = note.trim();
        if target.is_empty() || note.is_empty() {
            continue;
        }
        let mut round_key = String::with_capacity(16);
        let _ = write!(round_key, "round:{round_no}");
        kb.append(Item {
            kid: Kid(0),
            text: String::from(note),
            keys: vec![
                String::from(target),
                String::from(at),
                round_key,
                String::from(ch.title.as_str()),
            ],
            activations: 0,
            weight: 0.9,
            removed: false,
        });
        out.push(Whisper {
            text: String::from(note),
        });
    }
    out
}

/// 单行的派生文本：`[tag] who: text`（`[kind]` 前缀保留）。
fn line_of(beat: &Beat) -> String {
    let mut line = String::with_capacity(beat.text.len() + beat.who.len() + 16);
    let _ = write!(line, "[{}] {}: {}", beat.tag.as_str(), beat.who, beat.text);
    line
}

/// 窗口事件段的固定包裹标签（开）：代码注入、不进 schema。
const WINDOW_EVENTS_OPEN: &str = "【本窗口事件】";
/// 窗口事件段的固定包裹标签（闭），与 [`WINDOW_EVENTS_OPEN`] 成对使用。
const WINDOW_EVENTS_CLOSE: &str = "【/本窗口事件】";

/// 成文提示词：世界事实面（设定 / 张力 / 角色 / 债务）+ 窗口事件。
///
/// 债务面的键映射在归一化处完成（`who→debtor`），缺债务人或债权人的条目整条略去 ——
/// 提示词里不出现 `None欠` 这类空占位（参照实现 `storygen/sim/narrator.py:127-131` 的键面）。
///
/// 窗口事件段用 [`WINDOW_EVENTS_OPEN`] / [`WINDOW_EVENTS_CLOSE`] 两个固定标签包裹
/// （入包侧隔离）：标签由装配代码注入，不进 schema，也不进 `CONTENT_RULES` 字面。
fn prompt(world: &View, brief: &Window) -> String {
    let mut out = String::with_capacity(1024 + brief.events.len() * 64);
    let _ = writeln!(out, "世界设定:\n{}", world.setting());
    let _ = writeln!(out, "当前张力: {}", world.tension());
    let mut names = String::with_capacity(64);
    for (idx, row) in world.agents().iter().enumerate() {
        if idx > 0 {
            names.push('、');
        }
        names.push_str(row.name.as_str());
    }
    let _ = writeln!(out, "出场角色:\n{names}");

    let debts: Vec<String> = debts_of(world);
    if !debts.is_empty() {
        let _ = writeln!(out, "未还之债(超我压力, 可作剧情张力):");
        for line in &debts {
            let _ = writeln!(out, "- {line}");
        }
    }

    // 原著未收伏笔（2026-12-15 消费接线）：`payoff_ev` 缺席的活线程——成文时应知
    // 它们悬在世界上（可呼应、可推进、可兑现）；空表即没有，不写空段。
    let threads = world.unresolved_foreshadows();
    if !threads.is_empty() {
        let _ = writeln!(out, "原著未收伏笔(悬置线程, 可呼应或兑现):");
        for line in &threads {
            let _ = writeln!(out, "- {line}");
        }
    }

    let _ = writeln!(out, "{WINDOW_EVENTS_OPEN}");
    let _ = writeln!(out, "本窗口事件(第{}章):", brief.no);
    for beat in &brief.events {
        let _ = writeln!(out, "{}", line_of(beat));
    }
    let _ = writeln!(out, "{WINDOW_EVENTS_CLOSE}");
    let _ = writeln!(out, "{CONTENT_RULES}");
    out
}

/// 债务面：`economy.obligations` 逐条渲染为 `债务人欠债权人(种类)`。
///
/// 债务人取 `debtor`，缺 `debtor` 时取 worldsim 侧的 `who`（键映射在归一化处完成）；
/// 债权人取 `creditor`。两键任一取不到就整条略去（不写空占位）。
fn debts_of(world: &View) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let Some(obligations) = world
        .economy()
        .get("obligations")
        .and_then(serde_json::Value::as_array)
    else {
        return out;
    };
    for row in obligations {
        let debtor = row
            .get("debtor")
            .or_else(|| row.get("who"))
            .and_then(serde_json::Value::as_str);
        let creditor = row.get("creditor").and_then(serde_json::Value::as_str);
        let kind = row.get("kind").and_then(serde_json::Value::as_str);
        if let (Some(debtor), Some(creditor)) = (debtor, creditor) {
            let mut line = String::with_capacity(32);
            let _ = match kind {
                Some(kind) => write!(line, "{debtor}欠{creditor}({kind})"),
                None => write!(line, "{debtor}欠{creditor}"),
            };
            out.push(line);
        }
    }
    out
}

/// LLM 成功态的成文（`State::Composed`）。
///
/// 旁注条数**不在**这里截断：条数上限由 [`SCHEMA`] 的 `asides.maxItems` 承载，超上限的回包在
/// [`contract_of`] 判成不合契约（[`PortKind::AdapterBadJson`]）⇒ 落机械兜底章，不静默丢弃
/// （静默丢 + 记账在当前 kind 闭集里无语义归属的落点，且会破坏「账数恒等于丢弃数」这条断言）。
fn composed(brief: &Window, payload: Payload, dropped: u32) -> Draft {
    let asides: Vec<Aside> = payload
        .asides
        .into_iter()
        .filter(|text| !text.trim().is_empty())
        .map(|text| Aside {
            text: String::from(text.trim()),
        })
        .collect();
    let whisper_options: Vec<String> = payload
        .whisper_options
        .into_iter()
        .map(|line| String::from(line.trim()))
        .filter(|line| !line.is_empty())
        .collect();
    Draft {
        state: State::Composed,
        title: payload.title,
        tldr: payload.tldr,
        body: payload.body,
        asides,
        whisper_options,
        window_no: brief.no,
        cut_digest: window_digest(brief),
        dropped,
    }
}

/// 窗口内容的确定性指纹：同窗口两次调用逐字相等（`Digest` 直接 `==`）。
fn window_digest(window: &Window) -> Digest {
    let mut text = String::with_capacity(64 + window.events.len() * 64);
    let _ = writeln!(
        text,
        "win|{}|{}-{}|{}",
        window.no,
        window.start_turn,
        window.end_turn,
        window.end_reason.as_str()
    );
    for beat in &window.events {
        let _ = writeln!(
            text,
            "{}|{}|{}|{}|{}",
            beat.eid,
            beat.kind.as_str(),
            beat.turn,
            beat.who,
            beat.text
        );
    }
    Digest::of_text(&text)
}

/// 降级账的上下文三元组（叙事域 / 成文位点；不持运行目录）。
fn degrade_ctx() -> Ctx<'static> {
    Ctx {
        kind: Model::NarratorChapter,
        domain: Domain::Storygen,
        run_dir: None,
    }
}

/// `max_new` 由输入长度推导（参照实现 `max_new_for_input`）：按四字符一 token 估，夹在
/// [`MIN_NEW`] 与 [`NARRATIVE_SIM_NARRATOR_MAX_NEW`] 之间。
fn max_new_for(user: &str) -> u32 {
    let estimate = u32::try_from(user.chars().count() / NARRATIVE_SIM_NARRATOR_CHARS_PER_TOKEN)
        .unwrap_or(NARRATIVE_SIM_NARRATOR_MAX_NEW);
    estimate.clamp(MIN_NEW, NARRATIVE_SIM_NARRATOR_MAX_NEW)
}
