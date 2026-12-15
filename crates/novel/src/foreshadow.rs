//! 伏笔账：开卷提议 → 逐章更新 → 写作前警告 → 大纲对账。
//!
//! 四条落定：
//!
//! - **签名是 `pub async fn`**：逐字块的 `chat: &impl Port` 指 L1 的
//!   `kernel_schema::port::Port`，其三个方法都返回 `Future`（`kernel_schema/src/port.rs:107-131`），
//!   故本模块两处带端口的函数声明为 `async fn`（`_plan/novel-plan.json` notes 第 6 条）；
//!   无 `#[async_trait]`、无 `Box<dyn Future>` 装箱。
//! - **LLM 硬失败的出口**：crate 错误根 [`crate::error::Error`] 的七个变体是闭集
//!   （`novel.md:886-195`，没有装 `Loud` 的变体），`novel.md:330` 又禁止本模块另立错误枚举，
//!   故 `Port` 返回的 `Loud` 装不进本签名的 `Error`。处置：LLM 缺席或硬失败时走**纯代码降级臂**
//!   ——参照实现的核心循环本就是纯代码（`storygen/foreshadow.py:8-9`「账本规则(纯代码, 零 LLM
//!   也能跑核心循环)」）：`propose` 按来源项落候选，`update_after_chapter` 只走
//!   到期 / 逾期 / 丢弃的纯代码转移；签名仍逐字为 `Result<_, Error>`。
//! - **条目不按 id 去重**：参照实现每次提议产出新条目（`storygen/foreshadow.py:47-51`）；本实现
//!   同源——`propose` 返回本次全部候选，是否合入账本由调用方的「账本 id 由内容派生」判等决定。
//! - **`schema_json` 留空**：规格未给本模块的结构化输出 schema（`novel.md:326-329` 只给签名），
//!   故请求不携带 schema，回包按「`plants` 数组」防御式解析，缺字段即落降级臂。
//! - **两个容器的类型名取单词名**：规格的叙述用「`ForeshadowEntry` / `ForeshadowLedger`」
//!   （`novel.md:324-329`），但类型名纪律要求单个英文词，台账同族口径是
//!   `DriftEntry → Entry` / `DossierEntry → Entry` / `DriftLedger → Ledger` / `CognitionLedger
//!   → Ledger`（`tools/rename_ledger.json`）。故条目落 [`Entry`]、账本落 [`Ledger`]，语义靠
//!   模块路径 `novel::foreshadow::` 限定；`Source` / `Status` / `Tag` 三个闭集名台账已逐条登记
//!   （`ForeshadowSource → Source` / `ForeshadowStatus → Status` / `WarningTag → Tag`）。

use std::collections::BTreeSet;

use kernel_schema::consts::{Domain, Model};
use kernel_schema::model::Digest as Fingerprint;
use kernel_schema::port::{Ctx, Port, Request};
// 本模块只 `use`，不得就地定义。定义点与文档正文见 `kernel_schema::tuning`。
use kernel_schema::tuning::{
    NOVEL_FORESHADOW_ID_LEN, NOVEL_FORESHADOW_MAX_NEW, NOVEL_FORESHADOW_TEMPERATURE, PLANT_CAP,
};
use narrative_primitives::models::{Digest, Outline};
// `wire_closed_set!` 的展开面要按名字解析 `Serialize` / `Deserialize`（与 `kernel_schema`
// 的展开点同口径），故作用域内须有这两个导入。
use serde::{Deserialize, Serialize};

use crate::error::Error;

/// 伏笔账的逾期上限与埋设后的默认兑现窗口（章）常量。
pub use kernel_schema::tuning::{DUE_WINDOW, MAX_LATE};

/// 伏笔来源闭集：大纲源（章节摘要）、推演事件源（事件摘要）或原著伏笔源（文本行）。
///
/// 依据 `novel.md:302-307`。前两个变体的载荷都是 L5 的摘要类型（`novel.md:83`），
/// 本模块不另立指纹类型。`Original` 是 2026-12-15 裁决的扩集（规格修订登记在
/// `WORLD_SIM_HANDOFF_EXECUTION.md`）：载荷是解构链 P5 抽取的**未兑现**伏笔文本行——
/// 它们是原著里已埋未收的事实线程，不是待提议的候选。
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    /// 大纲源：逐章摘要。
    Outline(Vec<Outline>),
    /// 推演事件源：逐事件摘要。
    Events(Vec<Digest>),
    /// 原著伏笔源：未兑现伏笔的内容文本（`payoff_ev` 缺席的行；已兑现的是历史事实，
    /// 不是活线程，不进账）。
    Original(Vec<String>),
}

impl Source {
    /// 规范来源键（逐项一条）：降级臂的候选内容与提议请求面共用同一口径，不另写第二套键面。
    fn keys(&self) -> Vec<String> {
        match self {
            Source::Outline(chapters) => chapters
                .iter()
                .map(|chapter| {
                    format!("outline:{}:{}", chapter.chapter_no, chapter.digest.to_hex())
                })
                .collect(),
            Source::Events(events) => events
                .iter()
                .map(|event| format!("event:{}:{}", event.eid, event.digest.to_hex()))
                .collect(),
            // 原著行的键就是内容文本本身——它们是事实线程，id 由内容派生即足够。
            Source::Original(rows) => rows.clone(),
        }
    }

    /// 提议面的位点类别：大纲源与事件源各一个（`kernel_schema/src/consts.rs:121-122`）。
    ///
    /// `Original` 永不走到这里（`propose` 对它短路返回、零 LLM）；填空位点类别只为
    /// 穷尽 `match`，不是语义陈述。
    fn kind(&self) -> Model {
        match self {
            Source::Outline(_) => Model::ForeshadowPropose,
            Source::Events(_) | Source::Original(_) => Model::ForeshadowProposeFromEvents,
        }
    }
}

kernel_schema::wire_closed_set!(Status {
    Proposed => "proposed",
    Planted => "planted",
    Paid => "paid",
    Overdue => "overdue",
    Dropped => "dropped",
});

kernel_schema::wire_closed_set!(Tag {
    DueNow => "due_now",
    Overdue => "overdue",
    ToPlant => "to_plant",
});

/// 伏笔条目：字段面按 `novel.md:324` 的最小化落定（**不引入第四种状态**，`Status` 恰五变体）。
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// 账本 id：由内容派生（内容键指纹的前 16 位 hex），不随机。
    pub id: String,
    /// 状态（`Status` 闭集，转移是穷尽 `match`）。
    pub status: Status,
    /// 来源面。
    pub source: Source,
    /// 埋设章号；未埋设时是 `None`。
    pub planted_at: Option<u32>,
    /// 预计兑现章号；未埋设时是 `None`。
    pub due_at: Option<u32>,
}

impl Entry {
    /// 是否仍在账上（可被更新 / 可出警告）：`Proposed` / `Planted` / `Overdue` 是，
    /// `Paid` / `Dropped` 不是。穷尽 `match`——新增状态变体时此处编译失败。
    fn is_active(&self) -> bool {
        match self.status {
            Status::Proposed | Status::Planted | Status::Overdue => true,
            Status::Paid | Status::Dropped => false,
        }
    }
}

/// 伏笔账本：调用方持有的 owned 值（模块内零模块级状态）。
#[derive(Clone, Debug, Default)]
pub struct Ledger {
    /// 条目面（保序）。
    entries: Vec<Entry>,
}

impl Ledger {
    /// 空账本。
    #[must_use]
    pub fn new() -> Self {
        Ledger {
            entries: Vec::new(),
        }
    }

    /// 条目面（只读，保序）。
    #[must_use]
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }
}

/// 开卷提议：从来源面提议伏笔候选并入账，返回本次入账的条目。
///
/// 依据 `novel.md:326`（`Result<Vec<Entry>, Error>`）。同输入两次调用产出的条目 id 逐字相等
/// （id 由内容派生，不随机）。只产候选——payoff 边交 `narrative_sim::graphops`（`novel.md:332`）。
pub async fn propose(
    ledger: &mut Ledger,
    source: &Source,
    chat: &impl Port,
) -> Result<Vec<Entry>, Error> {
    let keys = source.keys();
    if keys.is_empty() {
        return Ok(Vec::new());
    }
    // 原著伏笔源短路（2026-12-15 裁决）：行是原著里**已埋设**的事实线程——不走
    // LLM 提议（没什么可提议的），不进 `Proposed` 待埋态，直接以 `Planted` 入
    // 账；`planted_at` / `due_at` 皆 `None`（埋设先于新著纪元，且无自然的兑现期
    // ——编造期限即编造紧迫感）。后续每章的 `update_after_chapter` 照常判其兑现。
    if matches!(source, Source::Original(_)) {
        let mut added: Vec<Entry> = Vec::with_capacity(keys.len().min(PLANT_CAP));
        for content in keys.iter().take(PLANT_CAP) {
            let entry = Entry {
                id: derive_id(content),
                status: Status::Planted,
                source: source.clone(),
                planted_at: None,
                due_at: None,
            };
            ledger.entries.push(entry.clone());
            added.push(entry);
        }
        return Ok(added);
    }
    let kind = source.kind();
    let contents = match chat.chat_json(&request(kind, &keys), &ctx(kind)).await {
        Ok(reply) => plants(reply.obj()).unwrap_or_else(|| keys.clone()),
        // 降级臂：LLM 缺席 / 硬失败即按来源键落候选（纯代码核心循环，见模块头「待定口径」）。
        Err(_loud) => keys.clone(),
    };
    let mut added: Vec<Entry> = Vec::with_capacity(contents.len().min(PLANT_CAP));
    for content in contents.iter().take(PLANT_CAP) {
        let entry = Entry {
            id: derive_id(content),
            status: Status::Proposed,
            source: source.clone(),
            planted_at: None,
            due_at: None,
        };
        ledger.entries.push(entry.clone());
        added.push(entry);
    }
    Ok(added)
}

/// 在账未收的原著线程（只读）：`Planted`/`Overdue` 态且来源为 `Original` 的条目。
///
/// 原著线程无 `due_at`（不编造期限）故不产 `warnings_for` 警告——它们的露面口
/// 是本视图：消费方（章节写作上下文）按需要的形式注入，账本不替它决定紧迫度。
#[must_use]
pub fn open_originals(ledger: &Ledger) -> Vec<&Entry> {
    ledger
        .entries
        .iter()
        .filter(|entry| entry.is_active() && matches!(entry.source, Source::Original(_)))
        .collect()
}

/// 写作前警告：本章应兑现 / 已逾期 / 待埋设三类。
///
/// 依据 `novel.md:384`。`Paid` / `Dropped` 条目不产警告；`Planted` 条目按 `due_at` 与
/// `chapter_no` 的关系分别落 [`Tag::DueNow`]（本章到期）与 [`Tag::Overdue`]（已过到期），
/// 未到期者不出警告；其余在账条目（`Proposed`）落 [`Tag::ToPlant`]。
#[must_use]
pub fn warnings_for(ledger: &Ledger, chapter_no: u32) -> Vec<(Tag, Entry)> {
    let mut warnings: Vec<(Tag, Entry)> = Vec::new();
    for entry in &ledger.entries {
        if !entry.is_active() {
            continue;
        }
        match entry.status {
            Status::Planted => {
                let Some(due) = entry.due_at else { continue };
                let tag = if chapter_no > due {
                    Tag::Overdue
                } else if chapter_no == due {
                    Tag::DueNow
                } else {
                    continue;
                };
                warnings.push((tag, entry.clone()));
            }
            Status::Overdue => warnings.push((Tag::Overdue, entry.clone())),
            Status::Proposed => warnings.push((Tag::ToPlant, entry.clone())),
            Status::Paid | Status::Dropped => {}
        }
    }
    warnings
}

/// 定稿后更新：LLM 按 id 判本章「埋了什么 / 收了什么」，其余转移是纯代码规则。
///
/// 依据 `novel.md:328`（参照 `storygen/foreshadow.py:104`）。无在账条目时不发请求；
/// LLM 硬失败时只走纯代码转移（逾期 / 丢弃）。
pub async fn update_after_chapter(
    ledger: &mut Ledger,
    chapter_no: u32,
    chat: &impl Port,
) -> Result<(), Error> {
    let active: Vec<String> = ledger
        .entries
        .iter()
        .filter(|entry| entry.is_active())
        .map(|entry| entry.id.clone())
        .collect();
    let (paid, planted) = if active.is_empty() {
        (BTreeSet::new(), BTreeSet::new())
    } else {
        let kind = Model::ForeshadowUpdate;
        match chat
            .chat_json(&request_update(&active, chapter_no), &ctx(kind))
            .await
        {
            Ok(reply) => match reply.obj() {
                Some(raw) => match serde_json::from_str::<serde_json::Value>(raw.get()) {
                    Ok(value) => (
                        flagged(&value, "paid", &active),
                        flagged(&value, "planted", &active),
                    ),
                    Err(_err) => (BTreeSet::new(), BTreeSet::new()),
                },
                None => (BTreeSet::new(), BTreeSet::new()),
            },
            Err(_loud) => (BTreeSet::new(), BTreeSet::new()),
        }
    };
    for entry in &mut ledger.entries {
        let was = entry.status;
        let late = entry.due_at.map_or(0, |due| chapter_no.saturating_sub(due));
        let next = advance(
            was,
            paid.contains(&entry.id),
            planted.contains(&entry.id),
            late,
        );
        if next == Status::Planted && was == Status::Proposed {
            entry.planted_at = Some(chapter_no);
            entry.due_at = Some(chapter_no.saturating_add(DUE_WINDOW));
        }
        entry.status = next;
    }
    Ok(())
}

/// 状态转移表：穷尽 `match`（五个变体逐一列出，新增变体时编译器报未处理处）。
///
/// `paid` / `planted` 是 LLM 的判定面；`late` 是「本章 - 到期章」的差值。
fn advance(status: Status, paid: bool, planted: bool, late: u32) -> Status {
    match status {
        // 待埋设：被判「本章埋设」即入埋设态；否则原地不动（未埋设谈不上逾期）。
        Status::Proposed => {
            if planted {
                Status::Planted
            } else {
                Status::Proposed
            }
        }
        // 已埋设：兑现优先；其次按逾期章数判丢弃 / 逾期；未到期即原地不动。
        Status::Planted => {
            if paid {
                Status::Paid
            } else if late >= MAX_LATE {
                Status::Dropped
            } else if late > 0 {
                Status::Overdue
            } else {
                Status::Planted
            }
        }
        // 已兑现是终态：不被任何判定改写（避免二次兑现）。
        Status::Paid => Status::Paid,
        // 逾期：可被兑现；逾期过久即丢弃；否则仍是逾期。
        Status::Overdue => {
            if paid {
                Status::Paid
            } else if late >= MAX_LATE {
                Status::Dropped
            } else {
                Status::Overdue
            }
        }
        // 已丢弃是终态：防无限挂账（`storygen/foreshadow.py:19`）。
        Status::Dropped => Status::Dropped,
    }
}

/// 大纲对账：伏笔与章纲之间的一致性粗检（纯代码，零外部调用）。
///
/// 依据 `novel.md:402`（参照 `storygen/foreshadow.py:142`）与 `novel.md:332` 的落定：
/// 「伏笔未兑现即收尾」**只在条目确实到期未兑现时**判定，不对每个未兑现条目无条件报收尾。
/// 判定面只吃类型面事实：已兑现条目的大纲源章节摘要须仍在大纲里，埋设 / 逾期条目按 `due_at`
/// 与大纲末章章号判是否确实到期。
#[must_use]
pub fn check_outline_consistency(ledger: &Ledger, outline_chapters: &[Outline]) -> Vec<String> {
    let last_chapter = outline_chapters
        .iter()
        .map(|chapter| chapter.chapter_no)
        .max()
        .unwrap_or(0);
    let mut issues: Vec<String> = Vec::new();
    for entry in &ledger.entries {
        match entry.status {
            // 已兑现：大纲源必须仍能在章纲里找到对应章节摘要，否则可疑。
            Status::Paid => {
                if let Source::Outline(chapters) = &entry.source
                    && !chapters
                        .iter()
                        .any(|chapter| outline_chapters.contains(chapter))
                {
                    issues.push(format!("伏笔已兑现但大纲未见对应章节: {}", entry.id));
                }
            }
            // 确实逾期未兑现 → 收尾警告。
            Status::Overdue => {
                issues.push(format!("伏笔未兑现即收尾: {}", entry.id));
            }
            // 已埋设但未兑现：只有**确实到期**（大纲末章已越过 `due_at`）才报收尾。
            Status::Planted => {
                if let Some(due) = entry.due_at
                    && last_chapter > due
                {
                    issues.push(format!("伏笔未兑现即收尾: {}", entry.id));
                }
            }
            // 待埋设不叫「未兑现」；已丢弃已由状态机定性。
            Status::Proposed | Status::Dropped => {}
        }
    }
    issues
}

/// 内容派生 id：内容键的指纹前 16 位 hex（不随机、同输入逐字相等）。
fn derive_id(content: &str) -> String {
    Fingerprint::of_text(content)
        .to_hex()
        .chars()
        .take(NOVEL_FORESHADOW_ID_LEN)
        .collect()
}

/// 提议面的回包解析：`plants` 数组里每条取 `plant` 文本（缺该键即整批落降级臂）。
fn plants(obj: Option<&serde_json::value::RawValue>) -> Option<Vec<String>> {
    let raw = obj?;
    let value = serde_json::from_str::<serde_json::Value>(raw.get()).ok()?;
    let items = value.get("plants")?.as_array()?;
    let mut out: Vec<String> = Vec::with_capacity(items.len());
    for item in items {
        let text = item.get("plant")?.as_str()?;
        if text.is_empty() {
            continue;
        }
        out.push(text.to_string());
    }
    Some(out)
}

/// 更新面的按标签解析：`paid` / `planted` 数组里逐项取 id（只认给出的 id）。
fn flagged(value: &serde_json::Value, label: &str, ids: &[String]) -> BTreeSet<String> {
    let mut out: BTreeSet<String> = BTreeSet::new();
    let Some(items) = value.get(label).and_then(serde_json::Value::as_array) else {
        return out;
    };
    for item in items {
        let Some(candidate) = item.as_str() else {
            continue;
        };
        if let Some(hit) = ids.iter().find(|id| id.as_str() == candidate) {
            out.insert(hit.clone());
        }
    }
    out
}

/// 提议位的系统提示：**判据段 + 契约段**（体例见 `specs/novel.md:92` 的三段式）。
///
/// 判据段：只从送入的来源项里挑伏笔，不引入来源项之外的事实。契约段：回包键名、取值域、
/// 长度上界与缺省行为。本模块 `Request.schema_json` 为 `None`（`foreshadow.rs:458`），
/// 回包键名无 schema 承载，契约必须写全。不写示例伏笔文本、不写 JSON 骨架、
/// 不写条数以外的配额说明。条数上界取 [`PLANT_CAP`]（单源，不就地写字面）。
fn system_propose() -> String {
    format!(
        "你是长篇小说结构师, 只从本次送入的来源项里挑出值得埋设的伏笔, 不引入来源项之外的事实。\n\
plants: 数组, 取值域是本次挑出的伏笔候选; 长度不超过 {PLANT_CAP}。\n\
plants 的每个元素:\n\
- plant: 字符串, 必填; 取值域是本次挑出的一句伏笔内容; 不得把来源项原文整段照抄; 空串不算一条。\n\
- due_hint: 字符串, 可缺省; 取值域是兑现时机, 只能是相对章号或事件锚; 判不出时机时省略这个键。"
    )
}

/// 更新位的系统提示：**判据段 + 契约段**。
///
/// 判据段：只判在账条目在本章的状态，不引用清单外的 id。契约段：两组键名、取值域
/// （本次送入的在账 id 集合）与缺省行为。不写示例 id、不写 JSON 骨架。
const SYSTEM_UPDATE: &str = "\
你是伏笔账本管理员, 只判本次送入的在账条目在本章的状态, 不引用清单外的 id。\n\
paid: 数组, 取值域是本章被兑现的在账条目 id; 可缺省, 缺省或不是数组时该组为空。\n\
planted: 数组, 取值域是本章被正式埋设的在账条目 id; 可缺省, 缺省或不是数组时该组为空。\n\
两组的每个元素都是字符串, 且逐字等于本次送入的在账条目 id 之一; 清单外的 id 不产出。\n\
同一个 id 不得同时出现在两组里。";

/// 提议面的请求面：来源键逐行进 user 段（输出契约在 system 段，见 [`system_propose`]）。
fn request(kind: Model, keys: &[String]) -> Request {
    let mut user = String::with_capacity(64 + keys.len() * 96);
    user.push_str("来源项：\n");
    for key in keys {
        user.push_str(&format!("- id={}\n  来源={key}\n", derive_id(key)));
    }
    shell(kind, &system_propose(), user)
}

/// 更新面的请求面：在账条目按 id 引用（输出契约在 system 段，见 [`SYSTEM_UPDATE`]）。
fn request_update(active: &[String], chapter_no: u32) -> Request {
    let mut user = String::with_capacity(64 + active.len() * 32);
    user.push_str(&format!("本章章节号: {chapter_no}\n"));
    user.push_str("在账条目的 id：\n");
    for id in active {
        user.push_str(&format!("- {id}\n"));
    }
    shell(Model::ForeshadowUpdate, SYSTEM_UPDATE, user)
}

/// 请求壳：模型名与采样面属装配期取值（待定口径），本模块只固定位点类别与文本面。
fn shell(kind: Model, system: &str, user: String) -> Request {
    Request {
        model: String::from("default"),
        kind,
        system: String::from(system),
        user,
        schema_json: None,
        temperature: NOVEL_FORESHADOW_TEMPERATURE,
        max_new: NOVEL_FORESHADOW_MAX_NEW,
        timeout: None,
    }
}

/// 位点上下文：故事生成域、无落盘上下文（`run_dir` 由组合根决定）。
fn ctx(kind: Model) -> Ctx<'static> {
    Ctx {
        kind,
        domain: Domain::Storygen,
        run_dir: None,
    }
}
