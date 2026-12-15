//! 精神分析深化：依恋风格、移情投射、强迫性重复、阻抗闸、无意识蓄积与口误回归。
//!
//! 三条硬边界：
//!
//! 错误面：无。§3.2.1 表二未登记 `psychodynamics` 的错误类型，方法不返回 `Result`。
//!
//! - [`attachment_style`] / [`attachment_tendency`] 的判据：以关系记录条目的首字符
//!   `+` / `-` / 其它为载体，按「负向过半 → 回避」「符号翻转过多 → 焦慮」两条件派生
//!   （规格未给判据，此处取不依赖词表的确定式规则）。
//! - [`resistance_gate`] 的取样口径：`rng.uniform(0.0, 1.0) < probability`（越界概率按
//!   `0..=1` 钳制）。
//! - [`store_unconscious`] 的蓄积形态与 [`parapraxis_check`] 的消费阈值见各自文档。

use core::fmt::Write as _;

// `wire_closed_set!` 的展开点须在作用域内可解析这两个 derive 名（`#[serde(rename)]` 同理）。
use kernel_schema::tuning::{NARRATIVE_SIM_PSYCHODYNAMICS_VOLATILITY_WEIGHT, SLIP_FLOOR};
use serde::{Deserialize, Serialize};

use crate::agent_state::{Key, States};

// `uniform`）。此处只引用、不定义：本模块不提供第二份 PRNG，也不另立同名 trait。
use narrative_agent::combat::Rng;

// 依恋风格闭集（三变体）。
//
// 与变体名同源。枚举自身的文档由宏展开产出，故此处用行注释。
kernel_schema::wire_closed_set!(Style {
    Secure => "secure",
    Avoidant => "avoidant",
    Anxious => "anxious",
});

/// 移情投射：把对象特征投射到关系对象上。
#[must_use]
pub fn transference_projection(target: &str, pattern: &str) -> String {
    let who = filled(target);
    let how = filled(pattern);
    let mut out = String::with_capacity(who.len() + how.len() + 24);
    // `fmt::Write for String` 的 `write_str` 恒为 `Ok`，`Err` 不可达；库代码禁
    // `unwrap` / `expect`，按本 crate 既有写法丢弃这个不可达的 `Err`。
    let _ = write!(out, "把「{how}」投射到「{who}」身上");
    out
}

/// 强迫性重复：判定当前行为是否落在既有重复模式内。
#[must_use]
pub fn repetition_check(history: &[String], current: &str) -> bool {
    let now = current.trim();
    if now.is_empty() {
        return false;
    }
    // 既有重复模式：相邻两拍是同一行为（`array_windows::<2>()`，不手写下标）。
    let mut repeated = false;
    for pair in history.array_windows::<2>() {
        if pair[0].trim() == pair[1].trim() {
            repeated = true;
            break;
        }
    }
    // 当前行为必须落在那个重复模式里——既是历史中出现过的，且历史确有重复对。
    repeated && history.iter().any(|line| line.trim() == now)
}

/// 阻抗闸：随机源显式注入，不是模块级全局（§8.5 边界 3）。
pub fn resistance_gate(probability: f32, rng: &mut dyn Rng) -> bool {
    // `Rng::uniform` 的值域是 `f64`：概率先钳到 `0..=1` 再**无损加宽**到 `f64`（`f32 → f64`
    // 精确，不是截断，故用 `f64::from` 也不用 `as`），比较在 `f64` 上做。
    let p = f64::from(probability.clamp(0.0, 1.0));
    let sample = rng.uniform(0.0, 1.0);
    sample < p
}

/// 无意识蓄积：落在 `agent_state` 的 `Key::UnconsciousAcc` 上。
pub fn store_unconscious(states: &mut States, agent: &str, amount: f32) {
    let delta = if amount.is_finite() {
        amount.max(0.0)
    } else {
        0.0
    };
    states.bump(agent, Key::UnconsciousAcc, delta);
}

/// 口误回归：落在 `agent_state` 的 `Key::Slip` 上。
pub fn parapraxis_check(states: &mut States, agent: &str, probe: &str) -> bool {
    let Some(acc) = states.read(agent, Key::UnconsciousAcc) else {
        return false;
    };
    if acc < SLIP_FLOOR || probe.trim().is_empty() {
        return false;
    }
    states.write(agent, Key::UnconsciousAcc, 0.0);
    states.write(agent, Key::Slip, acc);
    true
}

/// 依恋风格：按关系记录的符号构成派生三变体之一。
#[must_use]
pub fn attachment_style(relation: &[String]) -> Style {
    let total = relation.len();
    if total == 0 {
        return Style::Secure;
    }
    let negative = relation
        .iter()
        .filter(|line| sign(line.as_str()) < 0)
        .count();
    if negative * 2 > total {
        return Style::Avoidant;
    }
    let flips = relation
        .array_windows::<2>()
        .filter(|pair| {
            let (left, right) = (sign(pair[0].as_str()), sign(pair[1].as_str()));
            left != 0 && right != 0 && left != right
        })
        .count();
    if flips * 2 > total {
        return Style::Anxious;
    }
    Style::Secure
}

/// 依恋倾向：`0..=1` 的安全基底强度（越高越安全）。
#[must_use]
pub fn attachment_tendency(relation: &[String]) -> f32 {
    let Some(count) = u16::try_from(relation.len()).ok().filter(|n| *n > 0) else {
        return 0.0;
    };
    let negative = relation
        .iter()
        .filter(|line| sign(line.as_str()) < 0)
        .count();
    let negative = u16::try_from(negative).unwrap_or(count);
    // 正向占比：`1 - 负向占比`（中性条目计入「不算负」一侧）。
    let positive_share = 1.0 - (f32::from(negative) / f32::from(count));
    let flips = relation
        .array_windows::<2>()
        .filter(|pair| {
            let (left, right) = (sign(pair[0].as_str()), sign(pair[1].as_str()));
            left != 0 && right != 0 && left != right
        })
        .count();
    let flips = u16::try_from(flips).unwrap_or(count);
    let volatility = f32::from(flips) / f32::from(count);
    (positive_share - volatility * NARRATIVE_SIM_PSYCHODYNAMICS_VOLATILITY_WEIGHT).clamp(0.0, 1.0)
}

/// 关系记录条目的符号：`-` / `−` / `－` 为负向，`+` / `＋` 为正向，其余为中性 `0`。
fn sign(line: &str) -> i8 {
    match line.trim().chars().next() {
        Some('+') | Some('＋') => 1,
        Some('-') | Some('−') | Some('－') => -1,
        _ => 0,
    }
}

/// 输入段的占位口径：空白输入填「未给出」，其余取去首尾空白后的原文。
///
/// 规格未定此处的字面；最小实现使空输入与真实输入在输出里可区分（空输入填「未给出」，
/// 与本模块其它占位处同一口径）。
fn filled(text: &str) -> &str {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        "（未给出）"
    } else {
        trimmed
    }
}
