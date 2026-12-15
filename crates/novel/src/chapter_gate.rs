//! 章节规则闸：成文前置闸、承载力闸、六维门、统一入口与提交闸。
//!
//! 四条落定（`novel.md:524-441`）：
//!
//! 1. **`check` 的签名里没有 `Plan` 入参**，故承载力闸在 `check` 内落
//!    [`Outcome::NotExecuted`]`(`[`Why::MissingInput`]`)`——不落 `Passed` 也不落 `Rejected`；
//!    承载力的完整判定由 [`capacity_check`] 单独承担并各自可单测。
//! 2. **`commit` 的 `chapter_id` 由 `chapter.window_no` 派生**（唯一派生点，**不给 `Draft`
//!    加字段**）。派生形态是 `chapter.<window_no>`（规格只定「同一字符串化口径」，字面待定，
//!    本件自落并登记）。
//! 3. **承载力常量**：`CAPACITY_PER_EVENT` 400 / `PER_CONFLICT` 500 / `PER_TURN` 600 /
//!    `PER_DIALOGUE` 300 / `BASE` 400；`Tight` 落 `NeedsDecision`、`Reject` 落 `Rejected`、
//!    `Pass` 落 `Passed`——不再有第二个闸结论类型。
//! 4. **六维的 `dim` 取 `narrative_primitives::textsets::Dim`**（`Dim::ALL` 六项），本模块不另立
//!    维度闭集；`Veto::Constory` 的 `category` 取 `novel::constory::Grade`
//!    （`novel.md:402` 的唯一定义点）。
//!
//! - **六维的逐维判据**：总纲只固定 `Location` 维的判据口径（`05-涌现叙事与小说构造.md:379`：
//!    事件地点取 `Event.r#where`、角色地点取 `Row.location`、地点闭集取 `View::known_places()`，
//!    且**不引用任何动词词表或跨度常量**）。其余五维的判据按同一纪律落成「只吃类型面事实」的
//!    结构性检查（见 [`six_dim_check`] 的逐维文档）；需要外部材料而材料缺席的那一维落
//!    [`Outcome::NotExecuted`]`(`[`Why::MissingInput`]`)`，不落 `Passed`（`05-涌现叙事与小说构造.md:536`）。
//! - **`six_dim_check` 恒返回六项**（`Dim::ALL` 的变体序），每维恰一条 `Outcome`：维度合格即
//!    `Passed`，不合格即 `Rejected(Veto::SixDim { .. })`，材料缺失即 `NotExecuted`。
//! - **本模块零 LLM / 零 IO / 零异步**：签名里无 `Port` 泛型参、无 `async`
//!   （`05-涌现叙事与小说构造.md:34`）。

use narrative_core::adapter_worldsim::View;
use narrative_primitives::textsets::Dim;
use narrative_sim::narrator::Draft;
use serde::{Deserialize, Serialize};

use crate::REL_KEY_SEP;
use crate::constory::Grade;

/// 承载力常量：每条章级事件 / 冲突 / 转折 / 对白与基础容量的字数权重
/// （`05-涌现叙事与小说构造.md:456`）。
pub use kernel_schema::tuning::{
    CAPACITY_BASE, CAPACITY_PER_CONFLICT, CAPACITY_PER_DIALOGUE, CAPACITY_PER_EVENT,
    CAPACITY_PER_TURN,
};

/// 闸结论面的四态闭集（`05-涌现叙事与小说构造.md:406-348`）。
///
/// 四态共用同一个类型，不另立第二套闸结论词表（同节 `:369-371`）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Outcome {
    /// 通过。
    Passed,
    /// 内容不合格：章节不入账。
    Rejected(Veto),
    /// 需人工决策：**不等于** `Rejected`，章节可入账待决。
    NeedsDecision(Veto),
    /// 该闸未执行。载荷是**闭集** [`Why`]，不是自由文本——「为什么没跑」必须能判到原因层。
    NotExecuted(Why),
}

// 「未执行」的原因闭集（三个变体，逐项可判别，`05-涌现叙事与小说构造.md:350-359`）。
//
// 由 `kernel_schema::wire_closed_set!` 从一张表展开（变体 + 落盘串 + `ALL` + `as_str` +
// `TryFrom<&str>`），不手写 `ALL` 表。规格的逐字块另写了一条「`Clone, Copy, PartialEq, Eq,
// Debug`」的 derive 说明——宏的 derive 面是它的超集（多 `PartialOrd` / `Ord` / `Hash` 与
// serde），故该块在语义上被满足。
//
// 注：宏调用处不挂 `///`（rustdoc 判「宏调用不生成文档」，会报 `unused_doc_comment`），
// 变体文档由宏内 `#[doc]` 统一生成——与 `kernel_schema::material_pack` 的处置同源。
// 宏展开落在私有子模块里：`wire_closed_set!` 生成的 `TryFrom` 实现写的是裸 `Result`，
// 而本模块按规格另有 `chapter_gate::Result`（章节提交结论），同模块内的裸 `Result` 会被
// 遮蔽成那个零泛型枚举（实测 `rustc 1.99.1` 报 E0107 / E0053）。子模块内没有 `Result`
// 条目，展开面因此仍解析到预置的 `std::result::Result`；变体面、落盘串、`ALL`、`as_str`
// 与 `TryFrom` 照旧全部由同一张表展开，再经 `pub use` 原样导出为 `chapter_gate::Why`。
mod why {
    use serde::{Deserialize, Serialize};

    kernel_schema::wire_closed_set!(Why {
        MissingInput => "missing_input",
        CriterionUnavailable => "criterion_unavailable",
        Skipped => "skipped",
    });
}

pub use why::Why;

/// 否决原因闭集：八变体与六闸名 + 两个计划变体一一对应（`novel.md:379-402`）。
///
/// 变体名沿用 §11.12.6 闸名闭集的同名项；`Vec` 外的载荷都是可判别的机器可读说明
/// （`detail` 是说明，不是判据本体）。闭集不加 `#[non_exhaustive]`：新增变体时每一处 `match`
/// 由编译器报出未处理点。
///
/// serde 派生同 [`Outcome`] 的理由（它是 `Outcome::Rejected` / `NeedsDecision` 的载荷）。
/// 唯一需要桥接的字段是 `SixDim.dim`：`narrative_primitives::textsets::Dim` 的 derive 面
/// 逐字固定为 `Clone, Copy, PartialEq, Eq, Debug`（`08-能力-底座与叙事侧.md:1796-1798`），
/// 不带 serde；故该字段经模块内 `dim_wire` 按 `Dim::as_str` / `Dim::try_from` 的落盘串过桥，
/// 不改 L5 的类型面。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Veto {
    /// 成文前置闸：计划缺失。
    PlanMissing {
        /// 缺计划的章号。
        chapter_no: u32,
    },
    /// 成文前置闸：计划存在但 `events` 为空。
    PlanIncomplete {
        /// 计划不完整的章号。
        chapter_no: u32,
    },
    /// 承载力闸：容量撑不起目标字数（内容不合格）。
    Capacity {
        /// 机器可读说明。
        detail: String,
    },
    /// 六维门：某一维度不合格。`dim` 取 `narrative_primitives::textsets::Dim`。
    SixDim {
        /// 不合格的维度（落盘串由 [`Dim::as_str`] 给出，过桥件见模块内 `dim_wire`）。
        #[serde(with = "dim_wire")]
        dim: Dim,
        /// 机器可读说明。
        detail: String,
    },
    /// 对账：覆盖率或幻觉率不达标。
    Reconcile {
        /// 机器可读说明。
        detail: String,
    },
    /// 五维一致性：某一分类下有错误。
    Constory {
        /// 错误所属分类（唯一定义点在 `novel::constory`，`novel.md:402`）。
        category: Grade,
        /// 机器可读说明。
        detail: String,
    },
    /// 规则面 AI 味信号越界。
    Prose {
        /// 机器可读说明。
        detail: String,
    },
    /// 文风走样。
    Style {
        /// 机器可读说明。
        detail: String,
    },
}

/// [`Veto::SixDim`] 的 `dim` 字段与落盘串之间的过桥件。
///
/// `narrative_primitives::textsets::Dim` 的 derive 面逐字固定、不带 serde
/// （`08-能力-底座与叙事侧.md:1796-1798`），而 `Veto` 须随 [`Outcome`] 与
/// `crate::acceptance::Report` 一起可双向序列化。本模块按 L5 已有的 `Dim::as_str` /
/// `Dim::try_from` 逐串过桥（不另立第二份串表），失败即 `serde` 报错——不静默回退到某个维度。
mod dim_wire {
    use narrative_primitives::textsets::Dim;
    use serde::{Deserialize as _, Deserializer, Serializer};

    /// 写入 `Dim::as_str()` 给出的落盘串。
    pub(super) fn serialize<S: Serializer>(dim: &Dim, out: S) -> Result<S::Ok, S::Error> {
        out.serialize_str(dim.as_str())
    }

    /// 读入落盘串并按 `Dim::try_from` 还原；表外串即错误。
    pub(super) fn deserialize<'de, D: Deserializer<'de>>(input: D) -> Result<Dim, D::Error> {
        let wire = String::deserialize(input)?;
        Dim::try_from(wire.as_str())
            .map_err(|()| <D::Error as serde::de::Error>::custom(format!("unknown dim: {wire}")))
    }
}

/// 章级计划：成文前置闸与承载力闸共用的唯一计划面（`05-涌现叙事与小说构造.md:361-369`）。
///
/// 字段闭集五项；「计划不完整」= `events` 为空（计划没有落下一个章级事件条目）。
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    /// 章号。
    pub chapter_no: u32,
    /// 章级事件条目。
    pub events: Vec<String>,
    /// 冲突条目。
    pub conflicts: Vec<String>,
    /// 转折数。
    pub turns: u32,
    /// 对白场数。
    pub dialogues: u32,
}

/// 章节提交结论：两态互斥的枚举形态（`05-涌现叙事与小说构造.md:436-376`）。
///
/// 「哪个闸拒的」是唯一真源，不存在 `state` 与 `gate` 两个可能互相矛盾的字段。
#[derive(Clone, Debug, PartialEq)]
pub enum Result {
    /// 已入账（含「入账待决」）。
    Committed {
        /// 章节标识（由 `chapter.window_no` 派生）。
        chapter_id: String,
    },
    /// 未入账：任一闸 `Rejected` 即此态。
    Rejected {
        /// 章节标识（由 `chapter.window_no` 派生）。
        chapter_id: String,
        /// 否决原因。
        why: Veto,
    },
}

/// 本模块的错误面：唯一变体「闸入参不成形」（`01-契约与错误面.md:194`）。
///
/// 闸本身的失败**不是**失败面——它落 [`Outcome::Rejected`]；本变体只承载「入参本身不成形」
/// （字段缺失 / 章号非法），由 `crate::error::Error::ChapterGate(#[from])` 承载。
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// 入参字段不成形。
    #[error("bad chapter field: {field}")]
    BadChapter {
        /// 不成形的字段名。
        field: &'static str,
    },
}

/// 验收闸统一入口：承载力 + 六维门合成**单一** `Outcome`。
///
/// 依据 `05-涌现叙事与小说构造.md:485`（`09-能力-小说与解构链.md:18-23` 的签名）。只做编排：
/// 承载力与六维的判定逻辑各在 [`capacity_check`] / [`six_dim_check`] 里，各自可单测。
/// 零 LLM 零 IO：签名里无 `Port` 泛型参、无 `async`。
#[must_use]
pub fn check(chapter: &Draft, world: &View, prev: Option<&Draft>, target_words: u32) -> Outcome {
    let mut gates: Vec<Outcome> = Vec::with_capacity(1 + Dim::ALL.len());
    // 落定 1：签名里没有计划面 ⇒ 承载力这一闸「外部数据缺失 = 未执行」。
    // 承载力闸的真实入参面是 `(plan, target_words)`（[`capacity_check`] 的签名），这里只拿得到
    // 后一半，故经 [`capacity_absent`] 显式表达「计划面缺位」——不落 `Passed` 也不落 `Rejected`。
    gates.push(capacity_absent(target_words));
    // 成稿字数带闸（`specs/novel.md:528` 落定 4）：正文可得时并入闸集；`check` 无作者区间入参，
    // 故传 `None` 走内部带 `[ceil(target×0.88), floor(target×1.12)]`。
    if !chapter.body.is_empty() {
        gates.push(length_band_check(&chapter.body, target_words, None));
    }
    gates.extend(six_dim_check(chapter, world, prev));

    // 编排折叠：优先序 Rejected > NeedsDecision > NotExecuted；三态都不出现即 `Passed`。
    // 三段各一次 `find`（不复制整批结论），`**gate` 解掉 `iter()`/`find` 的两层引用。
    if let Some(Outcome::Rejected(veto)) = gates
        .iter()
        .find(|gate| matches!(**gate, Outcome::Rejected(_)))
    {
        return Outcome::Rejected(veto.clone());
    }
    if let Some(Outcome::NeedsDecision(veto)) = gates
        .iter()
        .find(|gate| matches!(**gate, Outcome::NeedsDecision(_)))
    {
        return Outcome::NeedsDecision(veto.clone());
    }
    if let Some(Outcome::NotExecuted(why)) = gates
        .iter()
        .find(|gate| matches!(**gate, Outcome::NotExecuted(_)))
    {
        return Outcome::NotExecuted(*why);
    }
    Outcome::Passed
}

/// 承载力闸在编排入口里的落点：`check` 拿不到计划面 ⇒ `NotExecuted(MissingInput)`（落定 1）。
fn capacity_absent(_target_words: u32) -> Outcome {
    Outcome::NotExecuted(Why::MissingInput)
}

/// 章节提交闸：任一闸 `Rejected` 即 `Rejected`，章节不入账。
///
/// 依据 `05-涌现叙事与小说构造.md:506`。`NeedsDecision` **不是** `Rejected`——含待决的结论集以
/// `Committed` 入账（待决项由报告单列）；`NotExecuted` 同样不阻断入账，但也不算通过。
/// `chapter_id` 由 `chapter.window_no` 派生（**唯一派生点**，落定 2）。
#[must_use]
pub fn commit(chapter: &Draft, gates: &[Outcome]) -> Result {
    let chapter_id = chapter_id_of(chapter);
    for gate in gates {
        if let Outcome::Rejected(veto) = gate {
            return Result::Rejected {
                chapter_id,
                why: veto.clone(),
            };
        }
    }
    Result::Committed { chapter_id }
}

/// 成文前置闸：闸族里唯一跑在 LLM 成文之前的闸。
///
/// 依据 `05-涌现叙事与小说构造.md:377`。判据是结构性的（计划面的字段齐不齐），**零 LLM 零 IO**，
/// 不读正文、不判文风。计划缺失落 `Rejected` 而不落 `NotExecuted`：这里被判的是「本章有没有
/// 计划」本身（被审对象不存在），不是闸的外部输入缺失。
#[must_use]
pub fn precheck_plan(chapter_no: u32, plan: Option<&Plan>) -> Outcome {
    let Some(plan) = plan else {
        return Outcome::Rejected(Veto::PlanMissing { chapter_no });
    };
    if plan.events.is_empty() {
        return Outcome::Rejected(Veto::PlanIncomplete { chapter_no });
    }
    Outcome::Passed
}

/// 承载力闸（4b）：章级计划能否撑起目标字数。
///
/// 依据 `05-涌现叙事与小说构造.md:301`。加权和用 `u32` 算术（`saturating_*` 收窄上界），
/// 比值判定在 `u64` 上做交叉相乘，不用浮点也不用 `as` 截断。`Pass` → `Passed`、
/// `Tight`（比值 ∈ [0.7, 0.9)）→ `NeedsDecision`、`Reject`（比值 < 0.7）→ `Rejected`。
#[must_use]
pub fn capacity_check(plan: &Plan, target_words: u32) -> Outcome {
    let events = u32::try_from(plan.events.len()).unwrap_or(u32::MAX);
    let conflicts = u32::try_from(plan.conflicts.len()).unwrap_or(u32::MAX);
    let capacity = events
        .saturating_mul(CAPACITY_PER_EVENT)
        .saturating_add(conflicts.saturating_mul(CAPACITY_PER_CONFLICT))
        .saturating_add(plan.turns.saturating_mul(CAPACITY_PER_TURN))
        .saturating_add(plan.dialogues.saturating_mul(CAPACITY_PER_DIALOGUE))
        .saturating_add(CAPACITY_BASE);
    let target = target_words.max(1);
    // 比值 >= 0.9 ⇔ capacity * 10 >= target * 9；比值 >= 0.7 ⇔ capacity * 10 >= target * 7。
    let scaled = u64::from(capacity).saturating_mul(10);
    let goal = u64::from(target);
    if scaled >= goal.saturating_mul(9) {
        return Outcome::Passed;
    }
    let detail = capacity_detail(capacity, target, plan.chapter_no);
    if scaled >= goal.saturating_mul(7) {
        return Outcome::NeedsDecision(Veto::Capacity { detail });
    }
    Outcome::Rejected(Veto::Capacity { detail })
}

/// 成稿字数带闸：可见字符口径 `visible_chars_v1`。
///
/// 带面：给了 `author_range` 则作者区间原样优先；否则内部带 `[ceil(target×0.88), floor(target×1.12)]`。
#[must_use]
pub fn length_band_check(
    body: &str,
    target_words: u32,
    author_range: Option<(u32, u32)>,
) -> Outcome {
    if target_words == 0 {
        return Outcome::NotExecuted(Why::MissingInput);
    }
    let visible =
        u64::try_from(body.chars().filter(|ch| !ch.is_whitespace()).count()).unwrap_or(u64::MAX);
    let (lo, hi) = match author_range {
        Some((lo, hi)) => (u64::from(lo), u64::from(hi)),
        None => {
            let target = u64::from(target_words);
            ((target * 88).div_ceil(100), target * 112 / 100)
        }
    };
    if visible >= lo && visible <= hi {
        return Outcome::Passed;
    }
    Outcome::Rejected(Veto::Capacity {
        detail: format!("visible_chars_v1: {visible} not in [{lo}, {hi}]"),
    })
}

/// 六维门（4d）：逐维判一次，恒返回 `Dim::ALL` 的六项（变体序）。
///
/// 依据 `05-涌现叙事与小说构造.md:379`。判据只吃类型面事实，不引用任何词表：
///
/// - `Location`：每个角色行的 `Row.location` 必须在 `View::known_places()` 里
///   （总纲固定的判据口径）。
/// - `Knowledge`：本章事件面的每个参与者都必须能对上角色名册（`View::agents()`）——
///   「引用了不在册的人」即知识越权；事件面为空即材料缺失。
/// - `Timeline`：本章 `window_no` 必须严格大于上一章的（`prev` 缺席 = 无可比材料）。
/// - `Relation`：`View::relations()` 的每个条目键（主体段与客体段以分隔符
///   `crate::REL_KEY_SEP` 相连）两端必须能对上名册；关系面为空即材料缺失。
/// - `Item`：`View::atoms()` 的持有者（`Atom.who`）必须能对上名册；原子面为空即材料缺失。
/// - `Continuity`：草稿三件齐（`title` / `tldr` / `body` 均非空）——缺任一件即断章。
#[must_use]
pub fn six_dim_check(chapter: &Draft, world: &View, prev: Option<&Draft>) -> Vec<Outcome> {
    let mut out: Vec<Outcome> = Vec::with_capacity(Dim::ALL.len());
    for dim in Dim::ALL.iter().copied() {
        out.push(match dim {
            Dim::Location => location_outcome(world),
            Dim::Knowledge => knowledge_outcome(world),
            Dim::Timeline => timeline_outcome(chapter, prev),
            Dim::Relation => relation_outcome(world),
            Dim::Item => item_outcome(world),
            Dim::Continuity => continuity_outcome(chapter),
        });
    }
    out
}

/// 逐维结论：`None` = 该维材料齐备且合格（`Passed`）。
fn dimension(detail: Option<String>, dim: Dim) -> Outcome {
    match detail {
        Some(detail) => Outcome::Rejected(Veto::SixDim { dim, detail }),
        None => Outcome::Passed,
    }
}

/// `Location` 维：角色行的所在场所必须落在已知地点闭集内。
///
/// 已知地点面为空而名册非空时，判据所需的闭集缺席——落 `NotExecuted`（外部数据缺失 = 未执行）。
fn location_outcome(world: &View) -> Outcome {
    let places = world.known_places();
    if places.is_empty() && !world.agents().is_empty() {
        return Outcome::NotExecuted(Why::MissingInput);
    }
    dimension(location_detail(world), Dim::Location)
}

/// `Location` 维的判据面：首个越集角色行。
fn location_detail(world: &View) -> Option<String> {
    let places = world.known_places();
    for row in world.agents() {
        if places.iter().any(|place| place == &row.location) {
            continue;
        }
        return Some(format!("角色 {} 所在场所未知: {}", row.name, row.location));
    }
    None
}

/// `Knowledge` 维：事件面的参与者必须都在名册内；事件面为空即材料缺失。
fn knowledge_outcome(world: &View) -> Outcome {
    if world.events().is_empty() {
        return Outcome::NotExecuted(Why::MissingInput);
    }
    dimension(knowledge_detail(world), Dim::Knowledge)
}

/// `Knowledge` 维的判据面：首个不在册的事件参与者。
fn knowledge_detail(world: &View) -> Option<String> {
    let agents = world.agents();
    for event in world.events() {
        for actor in &event.who {
            if agents.iter().any(|row| &row.name == actor) {
                continue;
            }
            return Some(format!("事件 {} 引用不在册的参与者: {}", event.eid, actor));
        }
    }
    None
}

/// `Relation` 维：关系面的每个条目键都是主体段与客体段以分隔符 `crate::REL_KEY_SEP`
/// 相连的形状，两端必须都对得上名册。
///
/// 关系面为空（`relations()` 不是对象或没有条目）即材料缺失——落 `NotExecuted`，不落 `Passed`。
fn relation_outcome(world: &View) -> Outcome {
    let Some(pairs) = world.relations().as_object() else {
        return Outcome::NotExecuted(Why::MissingInput);
    };
    if pairs.is_empty() {
        return Outcome::NotExecuted(Why::MissingInput);
    }
    let agents = world.agents();
    for key in pairs.keys() {
        let Some((left, right)) = key.split_once(REL_KEY_SEP) else {
            return Outcome::Rejected(Veto::SixDim {
                dim: Dim::Relation,
                detail: format!("关系条目键不成形: {key}"),
            });
        };
        for end in [left, right] {
            if agents.iter().any(|row| row.name == end) {
                continue;
            }
            return Outcome::Rejected(Veto::SixDim {
                dim: Dim::Relation,
                detail: format!("关系条目端点不在册: {end}"),
            });
        }
    }
    Outcome::Passed
}

/// `Item` 维：原子的持有者必须在名册内；原子面为空即材料缺失。
fn item_outcome(world: &View) -> Outcome {
    if world.atoms().is_empty() {
        return Outcome::NotExecuted(Why::MissingInput);
    }
    let agents = world.agents();
    for atom in world.atoms() {
        if agents.iter().any(|row| row.name == atom.who) {
            continue;
        }
        return Outcome::Rejected(Veto::SixDim {
            dim: Dim::Item,
            detail: format!("原子 {} 的持有者不在册: {}", atom.aid, atom.who),
        });
    }
    Outcome::Passed
}

/// `Continuity` 维：草稿三件齐（标题 / 摘要 / 正文）；三件都齐即通过。
fn continuity_outcome(chapter: &Draft) -> Outcome {
    for (field, value) in [
        ("title", chapter.title.as_str()),
        ("tldr", chapter.tldr.as_str()),
        ("body", chapter.body.as_str()),
    ] {
        if value.trim().is_empty() {
            return Outcome::Rejected(Veto::SixDim {
                dim: Dim::Continuity,
                detail: format!("草稿缺件: {field}"),
            });
        }
    }
    Outcome::Passed
}

/// `Timeline` 维：本章窗口号必须严格大于上一章；`prev` 缺席即材料缺失。
fn timeline_outcome(chapter: &Draft, prev: Option<&Draft>) -> Outcome {
    let Some(prev) = prev else {
        return Outcome::NotExecuted(Why::MissingInput);
    };
    if chapter.window_no > prev.window_no {
        return Outcome::Passed;
    }
    Outcome::Rejected(Veto::SixDim {
        dim: Dim::Timeline,
        detail: format!("章窗口倒退: {} -> {}", prev.window_no, chapter.window_no),
    })
}

/// 章节标识派生：`chapter.<window_no>`（唯一派生点，不给 `Draft` 加字段）。
fn chapter_id_of(chapter: &Draft) -> String {
    format!("chapter.{}", chapter.window_no)
}

/// 承载力不足的机器可读说明。
fn capacity_detail(capacity: u32, target: u32, chapter_no: u32) -> String {
    format!(
        "第{chapter_no}章计划容量{capacity}字撑不起目标{target}字: 补事件/冲突/转折，或下调字数"
    )
}
