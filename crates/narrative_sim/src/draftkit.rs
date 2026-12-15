//! 写作面三件：显著度策略本体、镜头选取、散文包。
//!
//! 三条边界：
//!
//! 1. **两套策略不可互相代用**：事件侧策略是 [`director::Policy`]（只有 `First` / `Best`），
//!    角色侧策略是 [`director::Cast`]（另有 `Lru`），本模块另持三策略的**本体**
//!    [`Strategy`]。三者是不同枚举，混用编译不过。
//! 2. **零词表**：反 AI 契约与情绪策略在本模块只给**行为**（本轮能看几条事件、多少字），
//!    措辞级检查在 `novel::prose_signals` 侧；本 crate 不持任何词表（§8.9 零词表条款）。
//! 3. **指纹单源**：散文包的指纹由 `kernel_schema::cache::cache_key` 派生，本模块不自算摘要。
//!
//! 落点口径（§11.11.6 签名块 vs §5 登记行）：`emphasis_cast` 与 `Entry` 的定义点在
//! `narrative_sim::director`，本模块**不设转发函数**；本模块持策略本体与 `select_camera`。

use core::cell::RefCell;
use core::fmt::Write as _;

use kernel_schema::cache::{Parts, cache_key};
use kernel_schema::consts::Axis;
use kernel_schema::model::Digest;
use kernel_schema::tuning::CAMERA_CAP;
use serde::{Deserialize, Serialize};

use crate::director;

// 三策略的**本体**：`director::Policy`（事件侧两变体）与 `director::Cast`（角色侧三变体）
// 是两处接线点的策略类型，本枚举是它们共同的本体，三者不可互相代用。
kernel_schema::wire_closed_set!(Strategy {
    First => "first",
    Best => "best",
    Lru => "lru",
});

/// 镜头候选：`select_camera` 的入参元素类型。
///
/// 字段面只含验收断言直接涉及的两个量：显著度（`Best` 的排序键）与回合（时序序的来源）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Candidate {
    /// 显著度（`0.0..=1.0`，由 [`director::salience_base`] 与 `major_floor` 派生）。
    pub salience: f32,
    /// 回合号（时序序的排序键）。
    pub turn: u32,
}

/// 散文事件：散文包里的单条事件素材。
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    /// 事件号。
    pub eid: i64,
    /// 事件种类闭集。
    pub kind: Axis,
    /// 事件主体。
    pub who: String,
    /// 事件文本。
    pub text: String,
}

/// 散文意图：本拍要写到的目标。
#[derive(Clone, Debug, PartialEq)]
pub struct Intent {
    /// 目标文本。
    pub goal: String,
}

/// 散文包：写手这一拍能看见的全部材料（刻意收窄，每项带预算）。
///
/// 六字段面依据 §3 `draftkit.rs` 的签名块（`chapter_no` / `events` / `intent` /
/// `memory_packet` / `word_budget` / `reveal_budget`），一字不多。§8.7 要求「包的指纹由
/// `kernel_schema::cache::cache_key` 派生，不自算摘要」：指纹用 [`Packet::key`] 取，**不**
/// 加第七个字段——字段面是跨 crate 的构造面，属规格已定项，不在本模块扩展。
///
/// 五项行为面依据 §8.7：字数预算（`word_budget`）、揭示预算（`reveal_budget`）、反 AI 契约、
/// 情绪策略、素材收窄（`events` 只留本拍可叙述的条目）。反 AI 契约与情绪策略在本 crate 只
/// 以行为表达（见 [`build_prose_packet`]），词面检查在 `novel::prose_signals` 侧。
#[derive(Clone, Debug, PartialEq)]
pub struct Packet {
    /// 章号。
    pub chapter_no: u32,
    /// 本拍可叙述的事件（已按揭示预算收窄）。
    pub events: Vec<Event>,
    /// 本拍意图。
    pub intent: Option<Intent>,
    /// 记忆包文本（来自 `story_memory`）。
    pub memory_packet: String,
    /// 字数预算。
    pub word_budget: usize,
    /// 揭示预算（本拍最多让读者消化几条新信息）。
    pub reveal_budget: usize,
}

impl Packet {
    /// 包指纹：内容确定性派生，同参两次调用逐字相等。
    ///
    /// 依据 §8.7「包指纹由 `kernel_schema::cache::cache_key` 派生，不自算摘要」——本方法只做
    /// 内容渲染，摘要一律走 [`cache_key`]。
    #[must_use]
    pub fn key(&self) -> Digest {
        fingerprint(
            self.chapter_no,
            &self.events,
            self.intent.as_ref(),
            &self.memory_packet,
            self.word_budget,
            self.reveal_budget,
        )
    }
}

/// 可插拔的选择 / 回填接口。
///
/// 两个方法收 `&self`：回填（`was_selected`）是本体的固有状态，实现方自行用内部可变性承载，
/// 调用面因此不必持 `&mut`。
pub trait Policy {
    /// 选取：返回入选候选的下标（升序，即时序序）。
    fn select(&self, candidates: &[Candidate]) -> Vec<usize>;

    /// 回填（`ContentWasSelected` 回调）：报告下标 `idx` 已被选中。
    fn was_selected(&self, idx: usize) -> bool;
}

/// 策略本体的默认实现：把 [`Strategy`] 接到 [`Policy`] 上，并记住回填过的下标。
///
/// `Lru` 的「最近使用」只在有回填时有意义（不回填的 `Lru` 退化为时序序）。
///
/// 私有：规格的公开面只有 [`Strategy`] 与 [`Policy`]（`select` / `was_selected` 两个方法），
/// 本类型只是它们的一处内部接线，不作为公开接口。
///
/// 内部状态用 `RefCell` 承载（trait 方法收 `&self`），借用失败时退化为「无历史」而不是
/// `panic!`——库代码零 panic 是硬纪律。
#[derive(Debug, Clone)]
struct Picker {
    strategy: Strategy,
    seen: RefCell<Vec<usize>>,
}

impl Picker {
    /// 由本体策略构造（模块内部用，唯一调用点是 [`select_camera`]）。
    fn new(strategy: Strategy) -> Self {
        Self {
            strategy,
            seen: RefCell::new(Vec::new()),
        }
    }

    /// 本体的选取实现（供 [`Policy::select`] 与 [`select_camera`] 共用）。
    fn pick(&self, candidates: &[Candidate]) -> Vec<usize> {
        if candidates.len() <= CAMERA_CAP {
            // 全取，但输出仍是时序序（§8.3「入选」的末条约束）。
            let mut all: Vec<usize> = (0..candidates.len()).collect();
            all.sort_by_key(|&idx| (candidates[idx].turn, idx));
            return all;
        }
        // 借用冲突时退化为「无回填历史」——不 `panic!`（库代码零 panic 是硬纪律）。
        let seen: Vec<usize> = match self.seen.try_borrow() {
            Ok(rows) => rows.clone(),
            Err(_) => Vec::new(),
        };
        let mut ids: Vec<usize> = (0..candidates.len()).collect();
        match self.strategy {
            Strategy::First => {
                ids.sort_by(|&a, &b| candidates[a].turn.cmp(&candidates[b].turn).then(a.cmp(&b)));
                ids.truncate(CAMERA_CAP);
            }
            Strategy::Best => {
                ids.sort_by(|&a, &b| {
                    candidates[b]
                        .salience
                        .total_cmp(&candidates[a].salience)
                        .then(candidates[a].turn.cmp(&candidates[b].turn))
                        .then(a.cmp(&b))
                });
                ids.truncate(CAMERA_CAP);
            }
            Strategy::Lru => {
                // 最久未被回填者优先；同组内按回合序。
                ids.sort_by(|&a, &b| {
                    let (ua, ub) = (usage(&seen, a), usage(&seen, b));
                    ua.cmp(&ub)
                        .then(candidates[a].turn.cmp(&candidates[b].turn))
                        .then(a.cmp(&b))
                });
                ids.truncate(CAMERA_CAP);
            }
        }
        // 输出恒为时序序（§8.3「入选」）：按 `(turn, 下标)` 升序，不假设调用方已按回合排好。
        ids.sort_by_key(|&idx| (candidates[idx].turn, idx));
        ids
    }
}

impl Policy for Picker {
    fn select(&self, candidates: &[Candidate]) -> Vec<usize> {
        self.pick(candidates)
    }

    /// 回填（`ContentWasSelected`）：把 `idx` 记进使用史，并回答「**此前**是否被选过」。
    ///
    /// 两个语义一并给足，调用方据需要读其一：回填是 `Lru` 的唯一状态来源（不回填的 `Lru`
    /// 退化为时序序），返回值则回答回填之前的选取状态。借用冲突时返回 `false` 且不记录——
    /// 不 `panic!`（库代码零 panic 是硬纪律）。
    fn was_selected(&self, idx: usize) -> bool {
        match self.seen.try_borrow_mut() {
            Ok(mut seen) => {
                let already = seen.contains(&idx);
                seen.push(idx);
                already
            }
            Err(_) => false,
        }
    }
}

/// 下标在回填历史里的最后一次位置（从未回填 ⇒ 0，即最久未用）。
fn usage(seen: &[usize], idx: usize) -> usize {
    seen.iter()
        .rposition(|row| *row == idx)
        .map_or(0, |pos| pos + 1)
}

/// 镜头选取：候选不超过 16 条全取；超过时 `Best` 取显著度前 16、`First` 取时序前 16。
/// **输出恒为时序序**（升序下标）。
///
/// `policy` 取事件侧闭集 [`director::Policy`]——它只有 `First` / `Best`，事件侧传 `Lru`
/// 在类型层不可写出（§8.3「三策略接线」）。
#[must_use]
pub fn select_camera(candidates: &[Candidate], policy: director::Policy) -> Vec<usize> {
    let strategy = match policy {
        director::Policy::First => Strategy::First,
        director::Policy::Best => Strategy::Best,
    };
    Picker::new(strategy).pick(candidates)
}

/// 散文包：字数预算、揭示预算、反 AI 契约、情绪策略、素材收窄五项。
///
/// 收窄口径：事件按 `reveal_budget * 2` 条取前段，剔空文本后再截到 `reveal_budget` 条——
/// 「这一拍读者最多消化两条新信息」是写作约束，不是技术限制（§8.7「散文包」）。
/// 反 AI 契约与情绪策略在本模块只给行为面（条数与字数），词面检查在 `novel::prose_signals`。
///
/// 指纹由 `kernel_schema::cache::cache_key` 派生（不自算摘要），经 [`Packet::key`] 取。
#[must_use]
pub fn build_prose_packet(
    chapter_no: u32,
    events: &[Event],
    intent: Option<&Intent>,
    memory_packet: &str,
    word_budget: usize,
    reveal_budget: usize,
) -> Packet {
    let mut narrowed: Vec<Event> = Vec::with_capacity(reveal_budget);
    for event in events.iter().take(reveal_budget.saturating_mul(2)) {
        if narrowed.len() >= reveal_budget {
            break;
        }
        if event.text.trim().is_empty() {
            continue;
        }
        narrowed.push(event.clone());
    }

    Packet {
        chapter_no,
        events: narrowed,
        intent: intent.cloned(),
        memory_packet: memory_packet.to_string(),
        word_budget,
        reveal_budget,
    }
}

/// 包内容的确定性渲染（指纹的输入面）。
fn render(
    chapter_no: u32,
    events: &[Event],
    intent: Option<&Intent>,
    memory_packet: &str,
    word_budget: usize,
    reveal_budget: usize,
) -> String {
    let mut text = String::with_capacity(128 + events.len() * 64);
    let _ = writeln!(text, "ch|{chapter_no}|w|{word_budget}|r|{reveal_budget}");
    for event in events {
        let _ = writeln!(
            text,
            "{eid}|{kind}|{who}|{body}",
            eid = event.eid,
            kind = event.kind.as_str(),
            who = event.who.as_str(),
            body = event.text.as_str(),
        );
    }
    if let Some(intent) = intent {
        let _ = writeln!(text, "goal|{}", intent.goal.as_str());
    }
    let _ = writeln!(text, "mem|{memory_packet}");
    text
}

/// 指纹：走 `kernel_schema::cache::cache_key` 的七占位符闭集串（不自算摘要）。
fn fingerprint(
    chapter_no: u32,
    events: &[Event],
    intent: Option<&Intent>,
    memory_packet: &str,
    word_budget: usize,
    reveal_budget: usize,
) -> Digest {
    let user = render(
        chapter_no,
        events,
        intent,
        memory_packet,
        word_budget,
        reveal_budget,
    );
    let mut kind = String::with_capacity(32);
    let _ = write!(kind, "draftkit.prose_packet.ch{chapter_no}");
    cache_key(&Parts {
        model: "draftkit".to_string(),
        kind,
        system: String::new(),
        user,
        schema_json: String::new(),
        temperature: 0.0,
        max_new: u32::try_from(word_budget).unwrap_or(u32::MAX),
    })
}
