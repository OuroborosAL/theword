//! 编剧室式裁决：事实官 / 人格官 / 文风官三角色，意见 id 由角色与问题内容派生。
//!
//! 四条结构纪律：
//!
//! 1. **两个闭集各自独立**：本模块的 [`Severity`]（`Critical` / `Error` / `Warn` / `Info`）
//!    与 `novel::drift::Severity`（`Low` / `Medium` / `High`）是两个闭集，引用时必须写全模块
//!    路径（`05-涌现叙事与小说构造.md:417`）。本文件内不出现裸 `Severity` 的跨模块用法。
//! 2. **零词表**：措辞级判定只在文风官的**提示词角色**里（[`system`] 的提示词），模式知识属提示词，
//!    不属代码或数据文件；本模块不持任何套话 / 句式清单（`00-实施总纲.md:596`、`:231`）。
//! 3. **意见 id 由角色与问题内容派生**：经 `narrative_primitives::textnorm::stable_id`
//!    （内容派生的 `sha2` 十六进制，同内容恒同 id），不用 `rand`、不随机、不依赖调用顺序
//!    （`05-涌现叙事与小说构造.md:144`）。S8 子层白名单允许 `narrative_primitives::textnorm`
//!    且要求「不另写第二份」（`00-实施总纲.md:459`），故本件不自建哈希实现。
//! 4. **不删要求、不合并**：[`revision_instruction`] 逐条列出全部必答项（每条独立编号）；
//!    [`summarize`] 把未决单列，由调用方出声入账（同段），不假装通过。

use kernel_schema::chat_json::Reply;
use kernel_schema::consts::{Domain, Model};
use kernel_schema::port::{Ctx, Loud, Port, Request};
// 本模块只 `use`，不得就地定义。定义点与文档正文见 `kernel_schema::tuning`。
use kernel_schema::tuning::{
    ISSUE_CAP, NOVEL_WRITERS_ROOM_ID_LEN, NOVEL_WRITERS_ROOM_MAX_NEW,
    NOVEL_WRITERS_ROOM_TEMPERATURE, PAYLOAD_CAP,
};
use narrative_primitives::textnorm::stable_id;
use narrative_sim::narrator::Draft;
use serde::{Deserialize, Serialize};

// 编剧室意见的严重度闭集：四档，与 `novel::drift::Severity` 是两个独立闭集
// （`05-涌现叙事与小说构造.md:417`）。落盘串取 snake_case（规格未固定串名，待定口径）。
//
// 待定口径（本闭集**不能**走 `wire_closed_set!` 的唯一理由）：变体面按规格钉死为
// `Critical` / `Error` / `Warn` / `Info`（`specs/novel.md:634-639`），而宏展开的
// `TryFrom` 实现里写的是 `Result<Self, Self::Error>`——变体 `Error` 与本闭集的关联类型
// `Error` 同名，该路径被判「ambiguous associated item」（实测 `rustc 1.99.1` 在宏调用处
// 直接报错）。变体名与落盘串是契约面不可改名，`kernel_schema` 也不在本件改动范围，故此处
// 按宏的同一形态手写：`ALL` / `WIRE` / `as_str` / `TryFrom` 由下面这一段一次性给出，
// 落盘串不在别处另抄一份；签名里也避开 `Self::Error` 这一有歧义的路径。

/// 编剧室意见的严重度闭集：四档，落盘串即契约（表外串在 `TryFrom` 期即拒）。
///
/// 与 `novel::drift::Severity` 是两个独立闭集（`05-涌现叙事与小说构造.md:417`）。
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize)]
pub enum Severity {
    /// 落盘串 `critical`。
    #[serde(rename = "critical")]
    Critical,
    /// 落盘串 `error`。
    #[serde(rename = "error")]
    Error,
    /// 落盘串 `warn`。
    #[serde(rename = "warn")]
    Warn,
    /// 落盘串 `info`。
    #[serde(rename = "info")]
    Info,
}

impl Severity {
    /// 变体序 = 表序；`ALL.len()` 就是变体数，计数不另写。
    pub const ALL: &'static [Severity] = &[
        Severity::Critical,
        Severity::Error,
        Severity::Warn,
        Severity::Info,
    ];

    /// 读侧诊断切片：与变体表同源（同一段手写，不是第二份字面）。
    pub const WIRE: &'static [&'static str] = &["critical", "error", "warn", "info"];

    /// 该变体的落盘串。
    pub const fn as_str(self) -> &'static str {
        match self {
            Severity::Critical => "critical",
            Severity::Error => "error",
            Severity::Warn => "warn",
            Severity::Info => "info",
        }
    }
}

impl TryFrom<&str> for Severity {
    type Error = kernel_schema::Error;

    fn try_from(s: &str) -> Result<Self, kernel_schema::Error> {
        match s {
            "critical" => Ok(Severity::Critical),
            "error" => Ok(Severity::Error),
            "warn" => Ok(Severity::Warn),
            "info" => Ok(Severity::Info),
            _ => Err(kernel_schema::Error(format!("unknown Severity: {s}"))),
        }
    }
}

// 三角色闭集：事实官 / 人格官 / 文风官（`00-实施总纲.md:254`）。
kernel_schema::wire_closed_set!(Role {
    Facts => "facts",
    Persona => "persona",
    Style => "style",
});

impl Severity {
    /// 是否必须逐条回应：只有 `critical` / `error` 进必答清单
    /// （`05-涌现叙事与小说构造.md:516`、参照实现 `storygen/writers_room.py:102-104`）。
    #[must_use]
    pub const fn needs_response(self) -> bool {
        matches!(self, Severity::Critical | Severity::Error)
    }
}

/// 一条裁决意见：角色 + 严重度 + 问题内容 + 派生 id（`novel.md:648`）。
///
/// `id` 由 `(role, issue)` 派生（见 [`review`]），同一对输入恒得同一 id，与调用顺序无关。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Opinion {
    /// 派生 id：`<角色落盘串>:<内容摘要前 8 位十六进制>`。
    pub id: String,
    /// 提出意见的角色。
    pub role: Role,
    /// 意见的严重度（本模块的闭集，不是漂移账的严重度）。
    pub severity: Severity,
    /// 问题内容（人读一句话；超长部分截到 200 个字符）。
    pub issue: String,
}

/// 裁决汇总行：`resolved` / `unresolved` 两键（`novel.md:648`）。
///
/// `unresolved` 单列收官时仍待回应的意见，由调用方出声入账（`05-涌现叙事与小说构造.md:516`）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Summary {
    /// 首轮必答项中已不在未决清单的意见。
    pub resolved: Vec<Opinion>,
    /// 收官时仍待回应的意见（原样单列，不与 `resolved` 混排）。
    pub unresolved: Vec<Opinion>,
}

/// 文风官位点的模型名（待定口径：规格未固定模型串，`Request::model` 由调用点或配置提供；
/// 本处给本模块的固定值，最终是否覆盖由 `app::wiring` 侧决定）。
const MODEL: &str = "novel-writers-room";

/// 文风官位点。
const SITE: Model = Model::ChaptersReflection;

/// 文风官的 system 段：**判据段 + 契约段**（体例见 `specs/novel.md:92` 的三段式）。
///
/// 模式知识属提示词，不属代码或数据文件（`00-实施总纲.md:596`、`:231`）：这份提示词要求
/// 文风官按角色审读措辞层，而不是比对清单。
fn system() -> String {
    format!(
        "你是小说编辑室的文风官。只审措辞层：套话、句式模板化、节奏单一、重复出现的腔调、\
翻译腔与自指腔。逐条给出严重度与人读说明, 说明里写清你实际读到的位置与可操作的改法; \
每条说明的长度不超过 {ISSUE_CAP} 字符。不评判事实与人物设定（那属事实官与人格官）。\
严重度取结构化输出 schema 规定的档位, 不得用近义档位。没有发现时返回空表。全部输出使用中文。"
    )
}

/// 文风官的输出 schema（意见表的唯一契约面）。
const SCHEMA: &str = r#"{"type":"object","properties":{"opinions":{"type":"array","items":{"type":"object","properties":{"severity":{"type":"string","enum":["critical","error","warn","info"]},"issue":{"type":"string"}},"required":["severity","issue"]}}},"required":["opinions"]}"#;

/// 编剧室裁决一章：事实官机械判定 + 人格官与文风官喂入的意见 + 文风官的 LLM 审读。
pub async fn review(
    chapter: &Draft,
    prose: &str,
    persona: &[String],
    style: &[String],
    chat: &impl Port,
) -> Vec<Opinion> {
    let mut out: Vec<Opinion> = Vec::with_capacity(persona.len() + style.len() + 4);

    for (severity, issue) in facts(chapter) {
        out.push(opinion(Role::Facts, severity, issue));
    }
    for raw in persona {
        let issue = clip(raw, ISSUE_CAP);
        if !issue.is_empty() {
            out.push(opinion(Role::Persona, Severity::Error, issue));
        }
    }
    for raw in style {
        let issue = clip(raw, ISSUE_CAP);
        if !issue.is_empty() {
            out.push(opinion(Role::Style, Severity::Warn, issue));
        }
    }
    if !prose.trim().is_empty() {
        out.extend(hearing(prose, chat).await);
    }
    out
}

/// 需逐条回应的意见（`Critical` / `Error`），按输入序借出、不复制
/// 。
#[must_use]
pub fn must_respond(opinions: &[Opinion]) -> Vec<&Opinion> {
    opinions
        .iter()
        .filter(|opinion| opinion.severity.needs_response())
        .collect()
}

/// 重写指令：**全部**必答项逐条入指令，不删要求、不合并（每条独立编号）。
#[must_use]
pub fn revision_instruction(opinions: &[Opinion]) -> Option<String> {
    let required = must_respond(opinions);
    if required.is_empty() {
        return None;
    }
    let mut out = String::with_capacity(64 + required.len() * 64);
    out.push_str("修复以下审查意见, 逐条处理不得遗漏或合并, 其余内容保留: ");
    for (index, opinion) in required.iter().enumerate() {
        if index > 0 {
            out.push_str("; ");
        }
        out.push_str(&format!(
            "({})[{}] {}",
            index + 1,
            opinion.role.as_str(),
            opinion.issue
        ));
    }
    Some(out)
}

/// 裁决汇总：`resolved` = 首轮必答项中已不在未决清单的；`unresolved` = 未决项原样单列。
#[must_use]
pub fn summarize(rounds: &[Vec<Opinion>], pending: &[Opinion]) -> Summary {
    let mut resolved: Vec<Opinion> = Vec::new();
    if let Some(first) = rounds.first() {
        resolved.reserve(first.len());
        for opinion in first {
            if !opinion.severity.needs_response() {
                continue;
            }
            if pending.iter().any(|row| row.id == opinion.id) {
                continue;
            }
            resolved.push(opinion.clone());
        }
    }
    Summary {
        resolved,
        unresolved: pending.to_vec(),
    }
}

/// 事实官的机械判定面（章级完整性；事件覆盖与登场者名册不在此处，见模块文档第 1 条）。
fn facts(chapter: &Draft) -> Vec<(Severity, String)> {
    let mut out: Vec<(Severity, String)> = Vec::with_capacity(3);
    if chapter.body.trim().is_empty() {
        out.push((
            Severity::Critical,
            String::from("正文为空：本章草稿没有可裁决的正文"),
        ));
    }
    if chapter.title.trim().is_empty() {
        out.push((Severity::Warn, String::from("章名为空：本章缺章题")));
    }
    if chapter.dropped > 0 {
        out.push((
            Severity::Warn,
            format!("渲染预算丢弃 {} 行：事实面可能不全", chapter.dropped),
        ));
    }
    out
}

/// 请文风官审读措辞层：恰好一次 `chat_json`，应答解析成 `Role::Style` 的意见。
///
/// 硬失败不冒泡（返回型是 `Vec<Opinion>`），落成一条 `Error` 意见进必答清单（见模块文档）。
async fn hearing(prose: &str, chat: &impl Port) -> Vec<Opinion> {
    let request = Request {
        model: String::from(MODEL),
        kind: SITE,
        system: system(),
        user: clip(prose, PAYLOAD_CAP),
        schema_json: Some(String::from(SCHEMA)),
        temperature: NOVEL_WRITERS_ROOM_TEMPERATURE,
        max_new: NOVEL_WRITERS_ROOM_MAX_NEW,
        timeout: None,
    };
    let ctx = Ctx {
        kind: SITE,
        domain: Domain::Storygen,
        run_dir: None,
    };
    match chat.chat_json(&request, &ctx).await {
        Ok(reply) => parse(&reply),
        Err(loud) => vec![failure(&loud)],
    }
}

/// 解析文风官的应答：`opinions` 数组里每项的 `severity` / `issue` 两键。
///
/// 非 `Ok` 态、载荷缺失、键缺失或类型不符一律跳过该项（不 `unwrap`、不 `panic`）；
/// 严重度串表外按 `Warn` 计（裁决不是失败面，宁可低判也不静默丢条）。
fn parse(reply: &Reply) -> Vec<Opinion> {
    let Some(raw) = reply.obj() else {
        return Vec::new();
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(raw.get()) else {
        return Vec::new();
    };
    let Some(list) = value.get("opinions").and_then(serde_json::Value::as_array) else {
        return Vec::new();
    };
    let mut out: Vec<Opinion> = Vec::with_capacity(list.len());
    for item in list {
        let Some(raw_issue) = item.get("issue").and_then(serde_json::Value::as_str) else {
            continue;
        };
        let issue = clip(raw_issue, ISSUE_CAP);
        if issue.is_empty() {
            continue;
        }
        let severity = match item.get("severity").and_then(serde_json::Value::as_str) {
            Some("critical") => Severity::Critical,
            Some("error") => Severity::Error,
            Some("info") => Severity::Info,
            _ => Severity::Warn,
        };
        out.push(opinion(Role::Style, severity, issue));
    }
    out
}

/// 硬失败 → 一条必答意见：让「文风官没跑成」显形，而不是让清单归零。
fn failure(loud: &Loud) -> Opinion {
    let issue = format!(
        "文风官裁决未能执行（{}）：措辞级检查缺席，按未决项处理",
        loud.kind.as_str()
    );
    opinion(Role::Style, Severity::Error, issue)
}

/// 造一条意见：id 由 `(role, issue)` 派生（同内容恒同 id）。
fn opinion(role: Role, severity: Severity, issue: String) -> Opinion {
    let hash = stable_id(&[role.as_str(), issue.as_str()]);
    let digest = hash
        .get(..NOVEL_WRITERS_ROOM_ID_LEN)
        .unwrap_or(hash.as_str());
    let id = format!("{}:{}", role.as_str(), digest);
    Opinion {
        id,
        role,
        severity,
        issue,
    }
}

/// 去首尾空白并截到 `cap` 个字符（按字符而不是字节截，不切坏多字节边界）。
fn clip(text: &str, cap: usize) -> String {
    let trimmed = text.trim();
    if trimmed.chars().count() <= cap {
        return trimmed.to_string();
    }
    let mut out = String::with_capacity(cap * 3);
    for (index, ch) in trimmed.chars().enumerate() {
        if index >= cap {
            break;
        }
        out.push(ch);
    }
    out
}
