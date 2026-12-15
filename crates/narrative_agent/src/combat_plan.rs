//! 战斗机器可算面：候选动作 → 出手序（零 LLM、零文件写、零全局状态）。
//!
//! 三条硬约束：
//!
//! - **可算面**：本模块不发生模型调用、不发生文件写——签名里没有 `Port` 泛型参、没有
//!   `async`、不持全局状态（`05-涌现叙事与小说构造.md:34` 的零 LLM 纪律）。
//! - **动作面取 `mini_goap`**：动作类别只有 [`Action`] 一个闭集，本模块**不另立第二套动作
//!   类别**、不引入谓词字符串 → 动作类别的第二套分类（`05-涌现叙事与小说构造.md:263`）。
//! - **错误面归 crate 根**：本模块不新增错误枚举（`01-契约与错误面.md:173`），也无可失败的
//!   出口——排序失败不改变输入，直接产出计划。

use crate::mini_goap::Action;

/// 战斗出手序：已排序的动作类别序列。
///
/// 只承载动作类别本身，不携带伤害数值（数值面在 [`crate::combat`] 的回合结算里）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    /// 出手序，按 [`arrange`] 的排序规则排定。
    pub steps: Vec<Action>,
}

/// 把候选动作排成出手序：同一动作类别不连续出手（同序候选保持输入序）。
///
/// 纯函数：只读输入、返回新值；不读环境、不持全局状态、不调用模型。
#[must_use]
pub fn arrange(candidates: &[Action]) -> Plan {
    let mut steps: Vec<Action> = Vec::with_capacity(candidates.len());
    for action in candidates {
        // let-chain：只在「上一个同类」成立时跳过，不做嵌套 if。
        if let Some(last) = steps.last()
            && last == action
        {
            continue;
        }
        steps.push(*action);
    }
    Plan { steps }
}

/// 相邻重复的步数：`0` 表示出手序已满足 [`arrange`] 的排序规则。
///
/// 相邻元素遍历用 `array_windows::<2>()`，不手写下标（`RUST-FEATURES.md`「`array_windows::<N>()`」）。
#[must_use]
pub fn repeats(plan: &Plan) -> usize {
    plan.steps
        .array_windows::<2>()
        .filter(|pair| pair[0] == pair[1])
        .count()
}
