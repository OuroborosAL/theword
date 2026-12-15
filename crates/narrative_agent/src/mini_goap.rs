//! 龙套微 GOAP：动作闭集 [`Action`] + 抢占 / 回退结果的**唯一生产面**（[`Outcome`] / [`Report`] /
//! [`preempt`]）。
//!
//! 三条硬纪律：
//!
//! - **零 LLM、纯函数**：本模块不读环境、不持全局状态、不发请求（`spec:232`）。
//! - **唯一生产面**：抢占 / 回退结果只在 [`Report`] 上产出，本 crate 别处不另立抢占布尔面
//!   （`02-crate与目标文件.md:296`）；画面层 `Entry.preempted` / `.fallback` 只是它的投影
//!   （`07-画面层.md:193`、`10-能力-画面组合根与门禁.md:145`）。
//! - **无错误面**：三值闭集穷尽，判据外情形编译不过（`08-能力-底座与叙事侧.md:2326`）；
//!   本模块不为抢占 / 回退引入词表（`:2203`）。

use kernel_schema::consts::Axis;
use serde::{Deserialize, Serialize};

kernel_schema::wire_closed_set!(Action {
    Advance => "advance",
    Speak => "speak",
    Strike => "strike",
    Flee => "flee",
    Hold => "hold",
});

/// 抢占 / 回退结果面：三值闭集（不是两个展示用的布尔量）。
///
/// 逐字照抄 `08-能力-底座与叙事侧.md:2273-2188`；**手写**（宏产不出数组型 `ALL` 与 `as_label`，
/// 见模块文档）。闭集 enum 不加 `#[non_exhaustive]`，新增变体时编译器在每处 `match` 报错。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// 抢占成功：当前动作可打断，已改选目标 / 动作。
    Preempted,
    /// 抢占未成：当前动作不可打断，已请求中断，延迟到下次动作切换（不立即重规划）。
    Deferred,
    /// 抢占失败：动作失败回退，失败目标进入冷却窗。
    Fallback,
}

impl Outcome {
    /// 三值闭集的全部取值；画面层只读输入行的判别面取值集合恰是它。
    pub const ALL: [Outcome; 3] = [Outcome::Preempted, Outcome::Deferred, Outcome::Fallback];

    /// canonical JSON 判别字面量：`"preempted"` / `"deferred"` / `"fallback"`。
    #[must_use]
    pub const fn as_label(&self) -> &'static str {
        match *self {
            Outcome::Preempted => "preempted",
            Outcome::Deferred => "deferred",
            Outcome::Fallback => "fallback",
        }
    }
}

/// 一次抢占 / 回退判定的报告。
///
/// 逐字照抄 `08-能力-底座与叙事侧.md:2178-2188`；两个字段公开（规格给的字段面就是公开的）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Report {
    /// 判定结果（三值闭集）。
    pub outcome: Outcome,
    /// 失败冷却到期回合号；`Fallback` 必有值，其余变体为 `None`。
    pub cooldown_until: Option<u64>,
}

/// 抢占 / 回退判定的唯一入口（零 LLM、纯函数，不读环境、不持全局状态）。
///
/// 判据逐字取 `08-能力-底座与叙事侧.md:2190-2199`，优先级即书写序：
///
/// - `current_interruptable == false` ⇒ `Deferred`（延迟到下次动作切换，不立即重规划）；
/// - `failed == true` ⇒ `Fallback`，并给失败目标一个冷却到期回合 `now + error_delay`；
/// - 否则 ⇒ `Preempted`。
///
/// 冷却窗判据「失败目标进冷却窗、冷却期内不重选」由 `cooldown_until` 承载
/// （`02-crate与目标文件.md:562`）：`now < cooldown_until` 即窗内、不重选。
/// 到期回合用饱和加法，避免 `u64` 溢出在 debug 构建 panic（库代码零 panic）。
#[must_use]
pub fn preempt(current_interruptable: bool, failed: bool, now: u64, error_delay: u64) -> Report {
    match (current_interruptable, failed) {
        (false, _) => Report {
            outcome: Outcome::Deferred,
            cooldown_until: None,
        },
        (true, true) => Report {
            outcome: Outcome::Fallback,
            cooldown_until: Some(now.saturating_add(error_delay)),
        },
        (true, false) => Report {
            outcome: Outcome::Preempted,
            cooldown_until: None,
        },
    }
}

/// 微 GOAP 的一步动作：携带**类型化**的动作类别（不是动词词表）。
///
/// 动作类别只有 [`Action`] 一个闭集（`02-crate与目标文件.md:562`）；字段私有 + 访问器
/// （可见性纪律 `02-crate与目标文件.md:16`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Move {
    action: Action,
    goal: Option<String>,
}

impl Move {
    /// 一步动作：`action` 是闭集类别，`goal` 是目标文本（`None` 表示这一拍无指定目标）。
    #[must_use]
    pub fn new(action: Action, goal: Option<String>) -> Self {
        Self { action, goal }
    }

    /// 动作类别。
    #[must_use]
    pub fn action(&self) -> Action {
        self.action
    }

    /// 目标文本；`None` 表示这一拍无指定目标。
    #[must_use]
    pub fn goal(&self) -> Option<&str> {
        self.goal.as_deref()
    }
}

/// 某一事件类别可派生的动作选项（穷尽 `match`，不存在「谓词字符串 → 动作类别」的第二套分类）。
///
/// 依据 `05-涌现叙事与小说构造.md:263`：动作选项从 `Axis` 的穷尽 `match` 派生。
/// `Axis` 是 L1 的六值闭集（`kernel_schema::consts::Axis`），新增变体时本函数编译不过。
#[must_use]
pub fn options(kind: Axis) -> &'static [Action] {
    match kind {
        Axis::Act => &[Action::Advance, Action::Strike, Action::Flee],
        Axis::Speech => &[Action::Speak],
        Axis::Death => &[Action::Flee],
        Axis::Remove => &[Action::Hold],
        Axis::Ledger => &[Action::Hold],
        Axis::Finding => &[Action::Advance],
    }
}

#[cfg(test)]
mod tests {
    use super::{Action, Move, Outcome, options, preempt};
    use kernel_schema::consts::Axis;

    #[test]
    fn preempt_priority_is_interruptable_first() {
        let report = preempt(false, true, 5, 3);
        assert_eq!(report.outcome, Outcome::Deferred);
        assert_eq!(report.cooldown_until, None);
    }

    #[test]
    fn labels_cover_all_variants() {
        // 数组型 `ALL` 与判别字面量逐位对应（顺序即规格书写序）。
        for (outcome, expected) in Outcome::ALL
            .iter()
            .zip(["preempted", "deferred", "fallback"])
        {
            assert_eq!(outcome.as_label(), expected);
        }
    }

    #[test]
    fn every_event_kind_yields_at_least_one_action() {
        for kind in Axis::ALL {
            assert!(
                !options(*kind).is_empty(),
                "事件类别 {kind:?} 必须派生动作选项"
            );
        }
    }

    #[test]
    fn goap_action_carries_typed_action() {
        let step = Move::new(Action::Speak, Some("打招呼".to_owned()));
        assert_eq!(step.action(), Action::Speak);
        assert_eq!(step.goal(), Some("打招呼"));
        assert!(Move::new(Action::Hold, None).goal().is_none());
    }
}
