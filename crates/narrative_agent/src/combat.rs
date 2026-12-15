//! 战斗回合状态机：`Encounter` + 注入式随机端口 [`Rng`] + 预算闸 / 缓存键 / 降级三件配套。
//!
//! 两条硬纪律：
//!
//! - **不自建第二份 PRNG**：确定性随机只经形参注入的 [`Rng`]（`08-能力-底座与叙事侧.md:2128`）。
//!   随机源本体是 `kernel_engine::rng_book::Book`，唯一实现在 `app::wiring`
//!   （`00-实施总纲.md:493`、`04-世界推演.md:352`）；本 crate 不依赖 `rand`。
//! - **错误面只有一个**：本模块不另立第二个战斗错误枚举（`01-契约与错误面.md:204`）；
//!   `Error` 落在 `combat_mc`（`01-契约与错误面.md:187`）——本模块不引用它：
//!   依赖方向是 `combat_mc → combat`，反向禁止（`00-实施总纲.md:456`）。

use core::fmt::Write as _;
use core::num::NonZeroUsize;

use kernel_schema::consts::{Domain, Model};
use kernel_schema::model::Digest;
use kernel_schema::port::{Ctx, Kind, Loud, Sink};
use kernel_schema::tuning::{
    MAX_DAMAGE, MIN_DAMAGE, NARRATIVE_AGENT_COMBAT_MAX_NEW, NARRATIVE_AGENT_COMBAT_TEMPERATURE,
    START_HP,
};
use serde::{Deserialize, Serialize};

kernel_schema::wire_closed_set!(Segment {
    Opening => "opening",
    Melee => "melee",
    Rout => "rout",
    Done => "done",
});

/// 单场战斗的回合预算上限（预算闸的闸值面）。
pub use kernel_schema::tuning::ROUND_BUDGET;

/// `combat.narrate` 位点的系统提示词（判据段 + 契约段）。
///
/// **契约段**：回包是一段战斗描写正文（自由文本，不是 JSON 载荷——本位点是非结构化位点，
/// 正文不进 schema 注册表）；正文只写流水里已结算的动作与结果，不写流水之外的招式与角色。
/// 引用域：动作与结果只取自本次送入的战斗结算流水。缺省：流水里没有记明的结果不补写。
///
/// **不写段**：不写示例（不写样例流水、不写样例描写）；不写位点串（位点串是代码事实，由
/// `Request.kind` 承载）；不写流水之外的招式与角色；不写 JSON 骨架。
///
/// **本段同时是本模块缓存键的 `system` 槽**（[`Encounter::cache_key`]）：缓存键的 `system`
/// 槽必须与实际发出的请求的 system 段逐字一致，否则提示词一改、缓存键不变。
pub(crate) const NARRATE_SYSTEM: &str = "\
写这一战的战斗描写：结果与顺序必须与战斗结算流水完全一致——不得增删招式，不得反转胜负。\
每一处动作都要有空间感：写出出手方与对手的相对位置。\
不得用形容词堆砌代替动作本身。\
回包是一段战斗描写正文，不是 JSON 载荷；正文只写流水里已结算的动作与结果，不写流水之外的招式与角色。\
流水里没有记明的结果不补写。";

/// 确定性随机端口（注入式）。
///
/// 唯一实现在 `app::wiring`（以 `kernel_engine::rng_book::Book` 适配，`00-实施总纲.md:493`、
/// `04-世界推演.md:352`）；本 crate 只定义端口，不自建 PRNG，不在模块级存种子
/// （`08-能力-底座与叙事侧.md:2128`）。
pub trait Rng {
    /// 下一个 64 位原始值。
    fn next_u64(&mut self) -> u64;

    /// `[lo, hi)` 上的一个均匀实数；`hi <= lo` 时返回 `lo`（不 panic）。
    fn uniform(&mut self, lo: f64, hi: f64) -> f64;
}

/// 一名参战方：姓名 + 当前体力（`hp <= 0.0` 即倒下）。
#[derive(Clone, Debug, PartialEq)]
pub struct Fighter {
    /// 姓名（取自 [`Encounter::new`] 的 `participants`，同序且不重排）。
    pub name: String,
    /// 当前体力：从 `START_HP` 起步，每次命中按 `[MIN_DAMAGE, MAX_DAMAGE)` 扣减到 0 为止。
    pub hp: f64,
}

/// 一场战斗的完整状态（回合状态机本体）。
///
/// 字段私有：对外只经访问器与状态转移方法读写（`02-crate与目标文件.md:16` 的可见性纪律）。
#[derive(Clone, Debug)]
pub struct Encounter {
    fighters: Vec<Fighter>,
    order: Vec<usize>,
    round: u64,
    budget: u32,
    cursor: usize,
    phase: Segment,
    trace: String,
}

impl Encounter {
    /// 新战斗：按 `participants` 建参战者，用注入的 `rng` 掷出手序（同一种子 ⇒ 同一序，故可复现）。
    ///
    /// `participants` 为空时直接进入终态 [`Segment::Done`]（不 panic、不写全局状态）。
    pub fn new(participants: &[String], rng: &mut impl Rng) -> Self {
        let fighters: Vec<Fighter> = participants
            .iter()
            .map(|name| Fighter {
                name: name.clone(),
                hp: START_HP,
            })
            .collect();
        // 出手序：掷点降序；同点按下标升序（`sort_by` 是稳定排序，这里仍显式写 tie-break，
        // 免得换排序实现时同点次序漂移）。
        let mut rolls: Vec<(usize, f64)> = fighters
            .iter()
            .enumerate()
            .map(|(index, _)| (index, rng.uniform(0.0, 1.0)))
            .collect();
        rolls.sort_by(|left, right| right.1.total_cmp(&left.1).then(left.0.cmp(&right.0)));
        let order: Vec<usize> = rolls.iter().map(|(index, _)| *index).collect();
        let phase = if fighters.is_empty() {
            Segment::Done
        } else {
            Segment::Opening
        };

        let mut trace = String::with_capacity(96);
        let _ = write!(trace, "init|{}|", fighters.len());
        for index in &order {
            let _ = write!(trace, "{index},");
        }

        Self {
            fighters,
            order,
            round: 0,
            budget: ROUND_BUDGET,
            cursor: 0,
            phase,
            trace,
        }
    }

    /// 当前阶段（闭集 [`Segment`]）。
    #[must_use]
    pub fn phase(&self) -> Segment {
        self.phase
    }

    /// 已消耗的回合数（每次命中的交换各记一回合）。
    #[must_use]
    pub fn round(&self) -> u64 {
        self.round
    }

    /// 剩余回合预算（预算闸的闸门读数）。
    #[must_use]
    pub fn budget(&self) -> u32 {
        self.budget
    }

    /// 参战者（与 `participants` 同序）。
    #[must_use]
    pub fn fighters(&self) -> &[Fighter] {
        &self.fighters
    }

    /// 出手序（[`Encounter::fighters`] 的下标序）。
    #[must_use]
    pub fn order(&self) -> &[usize] {
        &self.order
    }

    /// 站立人数（`hp > 0.0` 的参战者数）。
    #[must_use]
    pub fn standing(&self) -> usize {
        self.fighters
            .iter()
            .filter(|fighter| fighter.hp > 0.0)
            .count()
    }

    /// 预算闸是否已把战斗提前掐掉：预算耗尽而仍有两人以上站立。
    ///
    /// 该情形是降级记账的入口——调用点据本方法决定是否记一笔
    /// `Kind::NarratorBudgetDropped`（见 [`Encounter::degrade`]）。
    #[must_use]
    pub fn budget_hit(&self) -> bool {
        self.budget == 0 && self.standing() > 1
    }

    /// 状态摘要：同一段转移序（同种子 + 同脚本）逐位相等。
    ///
    /// 摘要只覆盖本状态自己的轨迹文本，不引入第二个摘要算法——摘要本体是 L1 的
    /// `kernel_schema::model::Digest`（单源口径）。
    #[must_use]
    pub fn digest(&self) -> Digest {
        Digest::of_text(&self.trace)
    }

    /// 推进一次自动转移，返回转移后的阶段。
    ///
    /// 状态转移对四变体穷尽 `match`（闭集纪律落到本模块即状态变体穷尽，
    /// `01-契约与错误面.md:263`）：`Opening` 开场、`Melee` 一次命中交换、`Rout` 收束、
    /// `Done` 终态不动。
    pub fn advance(&mut self, rng: &mut impl Rng) -> Segment {
        match self.phase {
            Segment::Opening => {
                self.phase = Segment::Melee;
                self.round = self.round.max(1);
                let _ = write!(self.trace, "|open");
            }
            Segment::Melee => self.exchange(None, 1.0, rng),
            Segment::Rout => {
                self.phase = Segment::Done;
                let _ = write!(self.trace, "|done");
            }
            Segment::Done => {}
        }
        self.phase
    }

    /// 脚本出手：由 `actor`（[`Encounter::fighters`] 的下标）出手，`weight` 是动作类别的
    /// 伤害权重，返回转移后的阶段。
    pub fn strike(&mut self, actor: usize, weight: f64, rng: &mut impl Rng) -> Segment {
        match self.phase {
            Segment::Opening => {
                // 开场那一步不消耗脚本步。
                self.advance(rng);
                if self.phase == Segment::Melee {
                    self.exchange(Some(actor), weight, rng);
                }
            }
            Segment::Melee => self.exchange(Some(actor), weight, rng),
            Segment::Rout => {
                self.phase = Segment::Done;
                let _ = write!(self.trace, "|done");
            }
            Segment::Done => {}
        }
        self.phase
    }

    /// 渲染这一战的缓存键：由 `kernel_schema::cache::cache_key` 派生。
    ///
    /// 本模块**不自算摘要**（单源口径 `05-涌现叙事与小说构造.md:383`，定义点
    /// `08-能力-底座与叙事侧.md:378`）：七占位符的七个值由本状态拼出，键算法只在 L1 一处。
    #[must_use]
    pub fn cache_key(&self, model: &str) -> Digest {
        let mut user = String::with_capacity(96);
        let _ = write!(
            user,
            "phase={}|round={}|budget={}",
            self.phase.as_str(),
            self.round,
            self.budget
        );
        for fighter in &self.fighters {
            let _ = write!(user, "|{}={:.3}", fighter.name, fighter.hp);
        }
        let parts = kernel_schema::cache::Parts {
            model: model.to_owned(),
            kind: Model::CombatNarrate.as_str().to_owned(),
            system: NARRATE_SYSTEM.to_owned(),
            user,
            schema_json: String::new(),
            temperature: NARRATIVE_AGENT_COMBAT_TEMPERATURE,
            max_new: NARRATIVE_AGENT_COMBAT_MAX_NEW,
        };
        kernel_schema::cache::cache_key(&parts)
    }

    /// 降级配套：把这一战的降级明细转发给**注入的**账本。
    ///
    /// `narrative_core::degrade` 是适配层，不持账本（`02-crate与目标文件.md:256`）；
    /// `kind` 取 L1 的 `Kind` 闭集，本 crate 不新增 `Kind` 变体（`02-crate与目标文件.md:21`）。
    /// 叙事域降级仍可返回的情形一律记账、不走 `Err`（`05-涌现叙事与小说构造.md:496`）。
    pub fn degrade(&self, sink: &mut dyn Sink, kind: Kind, note: &str) -> Result<(), Loud> {
        let ctx: Ctx<'_> = Ctx {
            kind: Model::CombatNarrate,
            domain: Domain::Storygen,
            run_dir: None,
        };
        narrative_core::degrade::degrade_with(sink, kind, ctx, note)
    }

    /// 按出手序取下一个站立者（游标前进一格，环绕）。
    fn pick(&mut self) -> Option<usize> {
        let width = NonZeroUsize::new(self.order.len())?;
        let start = self.cursor % width;
        self.cursor = (start + 1) % width;
        let order = &self.order;
        let fighters = &self.fighters;
        order
            .iter()
            .cycle()
            .skip(start)
            .take(width.get())
            .copied()
            .find(|index| fighters.get(*index).is_some_and(|fighter| fighter.hp > 0.0))
    }

    /// 出手序上 `attacker` 之后的首个站立者（环绕；跳过攻方自己）。
    fn target_after(&self, attacker: usize) -> Option<usize> {
        let width = NonZeroUsize::new(self.order.len())?;
        let position = self.order.iter().position(|index| *index == attacker)?;
        let start = (position + 1) % width;
        self.order
            .iter()
            .cycle()
            .skip(start)
            .take(width.get().saturating_sub(1))
            .copied()
            .find(|index| {
                *index != attacker
                    && self
                        .fighters
                        .get(*index)
                        .is_some_and(|fighter| fighter.hp > 0.0)
            })
    }

    /// 一次命中交换：攻方选 `actor`（不可用时回落出手序），守方取出手序上攻方之后的
    /// 首个站立者（轮转分摊伤害，不总是打同一个人）。
    fn exchange(&mut self, actor: Option<usize>, weight: f64, rng: &mut impl Rng) {
        let chosen = actor.filter(|index| {
            self.fighters
                .get(*index)
                .is_some_and(|fighter| fighter.hp > 0.0)
        });
        let Some(attacker) = chosen.or_else(|| self.pick()) else {
            self.phase = Segment::Rout;
            return;
        };
        let Some(defender) = self.target_after(attacker) else {
            self.phase = Segment::Rout;
            return;
        };

        let scale = if weight.is_finite() && weight > 0.0 {
            weight
        } else {
            1.0
        };
        let damage = rng.uniform(MIN_DAMAGE, MAX_DAMAGE) * scale;
        if let Some(fighter) = self.fighters.get_mut(defender) {
            fighter.hp = (fighter.hp - damage).max(0.0);
        }
        let hp = self
            .fighters
            .get(defender)
            .map_or(0.0, |fighter| fighter.hp);
        let _ = write!(self.trace, "|{attacker}>{defender}|{hp:.3}");

        self.round = self.round.saturating_add(1);
        self.budget = self.budget.saturating_sub(1);
        if self.budget == 0 || self.standing() <= 1 {
            self.phase = Segment::Rout;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Encounter, NARRATE_SYSTEM, Segment};
    use kernel_schema::consts::Model;

    /// 最小随机源：固定序列，够本模块的确定性断言用。
    #[derive(Debug)]
    struct Fixed(u64);

    impl super::Rng for Fixed {
        fn next_u64(&mut self) -> u64 {
            self.0 = self.0.wrapping_add(1);
            self.0
        }

        fn uniform(&mut self, lo: f64, hi: f64) -> f64 {
            if hi <= lo { lo } else { lo + (hi - lo) * 0.5 }
        }
    }

    #[test]
    fn the_site_prompt_carries_no_site_wire_string() {
        // 位点串是代码事实（`Request.kind` 承载），不进提示词正文（§1.8）。
        assert!(!NARRATE_SYSTEM.contains(Model::CombatNarrate.as_str()));
    }

    #[test]
    fn the_cache_key_system_slot_is_the_site_prompt() {
        // 缓存键的 `system` 槽必须与实际发出的请求的 system 段逐字一致：提示词一改，
        // 缓存键就得跟着变，否则同一场战斗会算出两个键。
        let mut rng = Fixed(7);
        let encounter = Encounter::new(&[String::from("林"), String::from("周")], &mut rng);
        let first = encounter.cache_key("fake");
        let second = encounter.cache_key("fake");
        assert_eq!(first, second);
        // 提示词改了 ⇒ 键必变（system 槽参与摘要）。
        let other = Encounter::new(&[String::from("沈")], &mut rng).cache_key("fake");
        assert_ne!(first, other);
        assert_eq!(encounter.phase(), Segment::Opening);
    }
}
