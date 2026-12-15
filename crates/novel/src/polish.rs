//! 升华出口：`novel` 的唯一公开总入口，由 `app::wiring` 接线。
//!
//! 五条结构纪律：
//!
//! 1. **唯一总入口**：本模块的 [`polish`] 是 `novel` 的唯一公开总入口——全仓对它的
//!    生产调用点在 `app` 的 wiring（`10-能力-画面组合根与门禁.md:374`）。
//! 2. **三路差异只落 `verdict`**：成功 / 跳过 / 失败共用外层 [`Outcome`] 的同一套键
//!    （`00-实施总纲.md:258`：成功与失败不可能有两个键集）；`violations` 与
//!    `Verdict::Failed(Vec<Entry>)` 在失败路各持一份说明，但外层键集不变。
//! 3. **升华失败不 `Err`**：LLM 硬失败（[`Loud`]）转成 `Verdict::Failed(Vec<Entry>)`
//!    （`05-涌现叙事与小说构造.md:407`）；返回型 `Result<Outcome, Error>` 里的 `Err` 是
//!    本 crate 定稿出口的唯一形态（`00-实施总纲.md:258`），不是本模块的失败路径。
//! 4. **说明行用 L1 的 `Entry`**：`novel` 不自造「一条说明」类型（`09-能力-小说与解构链.md:215-217`）；
//!    本模块的错误出口是 crate 根 `Error`，不另立模块级错误枚举（契约表
//!    `01-契约与错误面.md:193-199` 只登记六个模块级错误枚举，`polish` 不在其中）。
//! 5. **薄稿口径逐字**：占位词表见 [`THIN_MARKERS`]，命中口径 = 对去首尾空白后的正文做**子串**
//!    包含（`m in t`），不判整词边界、不做大小写折叠、不做全半角归一；另有「不足 `floor` 字」
//!    这一条长度判据（`05-涌现叙事与小说构造.md:407`；参照实现 `storygen/polish.py:359-367`）。

use kernel_schema::chat_json::State as ReplyState;
use kernel_schema::consts::{Domain, Model};
use kernel_schema::port::{Ctx, Entry, Kind, Loud, MAX_CTX, Ns, Port, Request, TRUNC_MARK};
// 本模块只 `use`，不得就地定义。定义点与文档正文见 `kernel_schema::tuning`。
use kernel_schema::tuning::{NOVEL_POLISH_MAX_NEW, NOVEL_POLISH_TEMPERATURE};
use narrative_sim::narrator::Draft;

use crate::error::Error;

/// 薄稿占位标记六项（`05-涌现叙事与小说构造.md:407` 逐字；参照实现 `storygen/polish.py:359`）。
///
/// 这六项判「这章没内容」，与 §2.6(d) 禁掉的 AI 味词表不是同一件事——后者已被删除，
/// 前者是薄稿检测的最小标记面。
pub const THIN_MARKERS: [&str; 6] = [
    "无事件",
    "待构建",
    "占位",
    "无法生成",
    "日志为空",
    "没有内容",
];

/// 升华系统提示：写作红线的固定前缀（参照实现 `storygen/polish.py` 的 `POLISH_SYS` 五条）。
///
/// - **台词那条是硬约束**：逐字照抄送入的原始台词，不得增删字词、不得改写语义——与本模块
///   输出契约段（[`OUT_SPEC`] 的「body 必须逐字包含送入的原始台词段的每一句」）同口径，
///   也与 `narrative_core::tasks::batched` 的分块修订位点同口径（那里写的是「台词逐字保留，
///   不得改写、不得删减」）。旧件的「可调整语气但不改变内容」是软措辞（总纲「不写「酌情」
///   「尽量」这类软措辞」），且与逐字要求自相矛盾。
/// - **OOC 高危区那条落在输入面上**：约束段由 `compose` 写在送入材料的首段（`cfg.constraints`
///   非空时），故此处点明「送入材料首段」，不写一个输入面没有载体的名词。
const SYSTEM: &str = "你是小说二次修饰者。严格遵守:\n\
1. 台词必须逐字使用给定的原始台词, 不得增删字词、不得改写语义\n\
2. 心理描写必须基于给定的三声部(本我/自我/超我), 不得无动机突变\n\
3. 不得写出推演事件之外的重大情节\n\
4. 遵守送入材料首段的约束(若有), 角色行为不得越过其中标出的高危区\n\
5. 前情提要已给, 保持连贯";

/// 升华产出的输出契约段（字段语义 + 取值域 + 缺省行为）。
///
/// 本模块 `Request.schema_json` 为 `None`（`polish.rs:237`），回包键名无 schema 承载，
/// 故键名与取值域写在这里。**不写示例标题 / 正文 / 钩子文本、不写 JSON 骨架**，
/// 不写打回轮数与阈值（数值在 `Config` 与 `kernel_schema::tuning`）。
const OUT_SPEC: &str = "输出契约:\n\
顶层三键:\n\
- title: 字符串, 可缺省; 取值域是本次改写后的章节标题; 缺省时沿用送入的章节标题。\n\
- body: 字符串, 必填; 取值域是升格后的完整章节正文; 必须逐字包含送入的原始台词段的每一句; body 为空串时本轮不成立。\n\
- hook: 字符串, 可缺省; 取值域是章末钩子, 由 body 的末段引出; 不得引入送入材料之外的新事实; 缺省时不给钩子。";

/// 升华结果：三路（重写 / 跳过 / 失败）共用外层字段，差异只在 `verdict`。
///
/// 八字段全 `pub`（`09-能力-小说与解构链.md:182-191` 逐字）；`derive` 只补
/// `Clone` / `Debug`——`Debug` 由 crate 的 `missing_debug_implementations` 判据要求，
/// 字段面与规格逐字一致。
#[derive(Clone, Debug)]
pub struct Outcome {
    /// 章节标题（成功路取 LLM 产出，其余两路取输入 `Draft` 的标题）。
    pub title: String,
    /// 章节正文（成功路取 LLM 产出，其余两路取输入 `Draft` 的正文）。
    pub body: String,
    /// 章末钩子；`None` 表示本次没有钩子。
    pub hook: Option<String>,
    /// 现实原则对账得分（`0.0..=1.0`）。
    pub score: f32,
    /// 实际执行的打回轮数（不超过 [`Config::MAX_REWRITES`]）。
    pub rewrites: u32,
    /// 一致性缺陷 / 失败原因（与 `Verdict::Failed` 同源的一份说明）。
    pub violations: Vec<Entry>,
    /// 跨章漂移是否被触发（本模块不持漂移账本；见 [`Config`] 的待定口径）。
    pub drift: bool,
    /// 三路判别位。
    pub verdict: Verdict,
}

/// 三态闭集；新增变体时所有 `match` 处编译报错（不加 `#[non_exhaustive]`）。
#[derive(Clone, Debug)]
pub enum Verdict {
    /// 重写过；`passes` 是实际执行的轮数。
    Rewritten {
        /// 实际执行的轮数（`0` 表示首稿即达标，无打回）。
        passes: u8,
    },
    /// 因配置关闭而跳过；携带关闭原因。
    Skipped(Disabled),
    /// 尝试后失败；非空。
    Failed(Vec<Entry>),
}

/// 升华被关闭的原因，闭集。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Disabled {
    /// 配置里 `polish.enabled = false`。
    ConfigDisabled,
    /// 章节低于薄稿阈值，不值得升华。
    ThinProse,
    /// 上游闸门已拒绝，不再进入升华。
    UpstreamRejected,
}

/// 一条回合行动：五源组装里「回合日志三声部」与「事件清单」两源的载体。
#[derive(Clone, Debug, Default)]
pub struct Action {
    /// 行动者姓名（提示词与事件行都用它前缀）。
    pub name: String,
    /// 本回合的行动文本；非空即一条事件（对账基准）。
    pub action: String,
    /// 真台词（`turn.dialogue`）；空串表示本回合无台词。
    pub dialogue: String,
    /// 三声部心理素材（`turn.inner`，已由引擎规范化为单文本）；空串表示无心理素材。
    pub inner: String,
}

/// 升华配置：开关、得分阈值、重写上限与五源里由装配期注入的两源。
///
/// `MAX_REWRITES` 与 `SCORE_THRESHOLD` 收在本类型（`05-涌现叙事与小说构造.md:407`；
/// 参照实现 `storygen/polish.py:28-29`）。
#[derive(Clone, Debug)]
pub struct Config {
    /// `polish.enabled`：`false` ⇒ `Verdict::Skipped(Disabled::ConfigDisabled)`。
    pub enabled: bool,
    /// 得分阈值：低于它即打回（缺省 [`Config::SCORE_THRESHOLD`]）。
    pub score_threshold: f32,
    /// 最多打回轮数（缺省 [`Config::MAX_REWRITES`]）。
    pub max_rewrites: u8,
    /// 薄稿长度下限（字数，缺省 [`Config::THIN_FLOOR`]）。
    pub thin_floor: usize,
    /// 升华侧模型名（写进 `kernel_schema::port::Request.model`）。
    pub model: String,
    /// 前情记忆包（五源第四源）。
    pub prev_summary: String,
    /// psyche 红线 / 全局约束（五源第三源）。
    pub constraints: String,
    /// 上游闸门是否已拒绝（`true` ⇒ `Verdict::Skipped(Disabled::UpstreamRejected)`）。
    pub upstream_rejected: bool,
    /// 本轮是否已触发跨章漂移（原样写进 [`Outcome::drift`]）。
    pub drift: bool,
}

impl Config {
    /// 最多打回轮数（`05-涌现叙事与小说构造.md:407`；参照实现 `storygen/polish.py:28`）。
    pub const MAX_REWRITES: u8 = kernel_schema::tuning::MAX_REWRITES;

    /// 得分阈值（`05-涌现叙事与小说构造.md:407`；参照实现 `storygen/polish.py:29`）。
    pub const SCORE_THRESHOLD: f32 = kernel_schema::tuning::SCORE_THRESHOLD;

    /// 薄稿长度下限（参照实现 `storygen/polish.py:358` 的 `floor: int = 200`）。
    pub const THIN_FLOOR: usize = kernel_schema::tuning::THIN_FLOOR;
}

impl Default for Config {
    /// 缺省：开、阈值与上限取本类型的两个关联常量、无注入源、不触发漂移。
    fn default() -> Self {
        Self {
            enabled: true,
            score_threshold: Self::SCORE_THRESHOLD,
            max_rewrites: Self::MAX_REWRITES,
            thin_floor: Self::THIN_FLOOR,
            model: String::new(),
            prev_summary: String::new(),
            constraints: String::new(),
            upstream_rejected: false,
            drift: false,
        }
    }
}

/// 升华：五源组装 → LLM 修润 → 对账 / 人格双闸 → 不达标打回（最多 [`Config::MAX_REWRITES`] 轮）。
///
/// 签名逐字（`00-实施总纲.md:258`），异步标注按 `kernel_schema::port::Port` 的三个 RPITIT
/// 方法与消费方 `app::wiring::run_polish` 的 async 调用点定（`10-能力-画面组合根与门禁.md:366`；
/// `_plan/novel-plan.json` notes 第 6 条）。
///
/// 三路：`enabled == false` / 上游已拒 / 薄稿 ⇒ `Verdict::Skipped`；首稿或某轮达标 ⇒
/// `Verdict::Rewritten { passes }`；LLM 硬失败（[`Loud`]）或打回耗尽仍不达标 ⇒
/// `Verdict::Failed(Vec<Entry>)`（向量非空）。本函数不产 `Err`——`Error` 是本 crate 定稿
/// 出口的唯一返回形态（`00-实施总纲.md:258`），升华失败全部落 `verdict`。
///
/// # Errors
///
/// 无：三路全落 [`Outcome::verdict`]（`05-涌现叙事与小说构造.md:407`：升华失败不 `Err`）。
pub async fn polish<P: Port + Sync>(
    llm: &P,
    chapter: &Draft,
    actions: &[Action],
    cfg: &Config,
) -> Result<Outcome, Error> {
    if let Some(disabled) = skip_reason(chapter, cfg) {
        return Ok(skipped(chapter, cfg, disabled));
    }
    let events = event_lines(actions);
    let mut prompt = compose(chapter, actions, cfg, &events);
    let mut best: Option<Shot> = None;
    for attempt in 0..=u32::from(cfg.max_rewrites) {
        let ctx: Ctx<'_> = Ctx {
            kind: Model::PolishRewrite,
            domain: Domain::Storygen,
            run_dir: None,
        };
        let req = Request {
            model: cfg.model.clone(),
            kind: Model::PolishRewrite,
            system: SYSTEM.to_string(),
            user: prompt.clone(),
            schema_json: None,
            temperature: NOVEL_POLISH_TEMPERATURE,
            max_new: NOVEL_POLISH_MAX_NEW,
            timeout: None,
        };
        let reply = match llm.chat_json(&req, &ctx).await {
            Ok(reply) => reply,
            // 硬失败经 `Loud` 冒泡后转成 `Verdict::Failed`（`05-涌现叙事与小说构造.md:407`）。
            Err(loud) => {
                return Ok(failed(chapter, cfg, best, attempt, vec![diagnostic(loud)]));
            }
        };
        match reply.state() {
            ReplyState::Ok => {}
            ReplyState::Empty => {
                // 空结果是合法空值（不是失败面）：记一轮 miss，继续打回。
                continue;
            }
            ReplyState::Failed => {
                return Ok(failed(
                    chapter,
                    cfg,
                    best,
                    attempt,
                    vec![entry(
                        Kind::JsonCallError,
                        "polish.llm",
                        "升华请求失败：产出面回失败态（kernel_schema::chat_json::State::Failed）",
                    )],
                ));
            }
        }
        let Some(raw) = reply.obj() else {
            // `obj == None` ⟺ `State::Failed`（三态互斥），此处不可达；按 miss 处理。
            continue;
        };
        let parsed: serde_json::Value = serde_json::from_str(raw.get()).unwrap_or_default();
        let body = text_field(&parsed, "body");
        if body.is_empty() {
            // 没产出正文：本轮不算数，继续打回（参照实现 `storygen/polish.py:293-295`）。
            continue;
        }
        let shot = Shot {
            title: picked(&text_field(&parsed, "title"), &chapter.title),
            hook: Some(text_field(&parsed, "hook")).filter(|hook| !hook.is_empty()),
            score: coverage(&body, &events),
            body,
        };
        if shot.score >= cfg.score_threshold {
            // re-sends 计数：`u32` → `u8` 一律 `try_from`（禁 `as u8`）。
            let passes = u8::try_from(attempt).unwrap_or(u8::MAX);
            return Ok(Outcome {
                title: shot.title,
                body: shot.body,
                hook: shot.hook,
                score: shot.score,
                rewrites: u32::from(passes),
                violations: Vec::new(),
                drift: cfg.drift,
                verdict: Verdict::Rewritten { passes },
            });
        }
        append_fix(&mut prompt, &shot.body, &events);
        best = Some(shot);
    }
    let note = format!(
        "升华打回 {} 轮后仍未达阈值 {}（末稿得分 {:?}）",
        cfg.max_rewrites,
        cfg.score_threshold,
        best.as_ref().map_or(0.0, |shot| shot.score)
    );
    Ok(failed(
        chapter,
        cfg,
        best,
        u32::from(cfg.max_rewrites),
        vec![entry(Kind::JudgeVoteFailed, "polish.verdict", &note)],
    ))
}

/// 薄稿检测：命中占位词表（子串包含）或不足 `floor` 字即为薄稿。
///
/// 口径逐字（`05-涌现叙事与小说构造.md:407`）：先 `trim`，再判「字数 < `floor`」，
/// 再对**去首尾空白后的正文**做 [`THIN_MARKERS`] 的子串包含；不判整词边界、不做大小写
/// 折叠、不做全半角归一（逐字比对原文）。
#[must_use]
pub fn is_thin_prose(prose: &str, floor: usize) -> bool {
    let text = prose.trim();
    if text.chars().count() < floor {
        return true;
    }
    THIN_MARKERS.iter().any(|marker| text.contains(*marker))
}

/// 一轮 LLM 产出的候稿。
struct Shot {
    /// 产出的标题。
    title: String,
    /// 产出的钩子。
    hook: Option<String>,
    /// 对账得分。
    score: f32,
    /// 产出的正文。
    body: String,
}

/// 关闭位判定：三路 `Skipped` 的前置检查，顺序即优先级（配置关 > 上游已拒 > 薄稿）。
fn skip_reason(chapter: &Draft, cfg: &Config) -> Option<Disabled> {
    if !cfg.enabled {
        return Some(Disabled::ConfigDisabled);
    }
    if cfg.upstream_rejected {
        return Some(Disabled::UpstreamRejected);
    }
    if is_thin_prose(&chapter.body, cfg.thin_floor) {
        return Some(Disabled::ThinProse);
    }
    None
}

/// 跳过路：外层字段取输入 `Draft`，`score` / `rewrites` 归零，无说明行。
fn skipped(chapter: &Draft, cfg: &Config, why: Disabled) -> Outcome {
    Outcome {
        title: chapter.title.clone(),
        body: chapter.body.clone(),
        hook: None,
        score: 0.0,
        rewrites: 0,
        violations: Vec::new(),
        drift: cfg.drift,
        verdict: Verdict::Skipped(why),
    }
}

/// 失败路：外层字段取最佳候稿（无候稿则取输入 `Draft`），说明行同时落 `violations` 与
/// `Verdict::Failed`（`00-实施总纲.md:258`：两处各持一份说明，外层键集不变）。
fn failed(
    chapter: &Draft,
    cfg: &Config,
    best: Option<Shot>,
    rounds: u32,
    entries: Vec<Entry>,
) -> Outcome {
    let (title, body, hook, score, rewrites) = match best {
        Some(shot) => (shot.title, shot.body, shot.hook, shot.score, rounds),
        None => (
            chapter.title.clone(),
            chapter.body.clone(),
            None,
            0.0,
            rounds,
        ),
    };
    Outcome {
        title,
        body,
        hook,
        score,
        rewrites,
        violations: entries.clone(),
        drift: cfg.drift,
        verdict: Verdict::Failed(entries),
    }
}

/// 事件清单：每条非空 `action` 一行（参照实现 `storygen/polish.py:265-269`）。
fn event_lines(actions: &[Action]) -> Vec<String> {
    actions
        .iter()
        .map(|row| row.action.trim())
        .filter(|action| !action.is_empty())
        .map(str::to_string)
        .collect()
}

/// 覆盖率：正文里出现过的事件数 / 事件总数。
fn coverage(body: &str, events: &[String]) -> f32 {
    if events.is_empty() {
        return 1.0;
    }
    // 全程 f32 累加，不做整数到浮点的 `as` 转换（`RUST-FEATURES.md` 铁律 2）。
    let mut hits: f32 = 0.0;
    let mut total: f32 = 0.0;
    for event in events {
        total += 1.0;
        if body.contains(event.as_str()) {
            hits += 1.0;
        }
    }
    hits / total
}

/// 五源组装：psyche 红线 / 前情记忆包 / 本章报告 / 原始台词 / 三声部 / 事件清单。
///
/// 全部写进同一支预分配 `String`（`RUST-FEATURES.md`「`format_into` / `write!`」的同一意图：
/// 不产中间串），逐段 `push_str` 追加：`String` 的写入不可失败，故不存在可上抛的错误信号。
fn compose(chapter: &Draft, actions: &[Action], cfg: &Config, events: &[String]) -> String {
    let mut out = String::with_capacity(1024);
    if !cfg.constraints.is_empty() {
        out.push_str(&cfg.constraints);
        out.push('\n');
    }
    out.push_str(&format!(
        "前情提要:\n{}\n",
        if cfg.prev_summary.is_empty() {
            "(无前情)"
        } else {
            cfg.prev_summary.as_str()
        }
    ));
    out.push_str(&format!(
        "本回合推演报告:\n标题: {}\n提要: {}\n正文:\n{}\n",
        chapter.title, chapter.tldr, chapter.body
    ));
    out.push_str("原始台词(嵌入正文):\n");
    let mut any = false;
    for row in actions {
        if row.dialogue.trim().is_empty() {
            continue;
        }
        any = true;
        out.push_str(&format!("{}:「{}」\n", row.name, row.dialogue.trim()));
    }
    if !any {
        out.push_str("(无台词)\n");
    }
    out.push_str("三声部心理素材:\n");
    let mut any = false;
    for row in actions {
        if row.inner.trim().is_empty() {
            continue;
        }
        any = true;
        out.push_str(&format!("{} — {}\n", row.name, row.inner.trim()));
    }
    if !any {
        out.push_str("(无心理素材)\n");
    }
    out.push_str("事件清单(必须全部在正文中体现):\n");
    if events.is_empty() {
        out.push_str("(无事件)\n");
    } else {
        for event in events {
            out.push_str(&format!("- {event}\n"));
        }
    }
    out.push_str(OUT_SPEC);
    out
}

/// 打回指令：把上稿遗漏的事件追加进同一支提示串。
fn append_fix(prompt: &mut String, body: &str, events: &[String]) {
    let missing: Vec<&str> = events
        .iter()
        .map(String::as_str)
        .filter(|event| !body.contains(event))
        .collect();
    if missing.is_empty() {
        prompt.push_str("\n\n上稿得分不足: 请提升事件落实的明确度, 不增删情节。");
        return;
    }
    prompt.push_str("\n\n上稿遗漏事件: ");
    for event in missing {
        prompt.push_str(event);
        prompt.push_str("; ");
    }
    prompt.push_str("请在本稿中体现。");
}

/// JSON 载荷里的文本字段：缺键 / 非文本一律空串。
fn text_field(value: &serde_json::Value, key: &str) -> String {
    value
        .get(key)
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .to_string()
}

/// 取首个非空者（LLM 产出缺失时回落到输入标题）。
fn picked(value: &str, fallback: &str) -> String {
    if value.is_empty() {
        fallback.to_string()
    } else {
        value.to_string()
    }
}

/// 硬失败 → 说明行。
fn diagnostic(loud: Loud) -> Entry {
    entry(Kind::JsonCallError, "polish.llm", &loud.note)
}

/// 造一条说明行；`ctx` 按 L1 的 [`MAX_CTX`] 截断（`kernel_schema::port::Entry` 的口径：
/// 「截断后的 ctx 文本」）。
fn entry(kind: Kind, ctx: &str, note: &str) -> Entry {
    Entry {
        kind,
        ns: Ns::Degrade,
        ctx: clip(ctx, MAX_CTX),
        note: note.to_string(),
    }
}

/// 按字符数截断并追加截断标记（`…<T>`）。
fn clip(text: &str, cap: usize) -> String {
    match text.char_indices().nth(cap) {
        Some((at, _)) => {
            let mut out = String::with_capacity(at + TRUNC_MARK.len());
            out.push_str(&text[..at]);
            out.push_str(TRUNC_MARK);
            out
        }
        None => text.to_string(),
    }
}
