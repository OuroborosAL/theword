//! Monte Carlo 战斗预演：`preview` 五形参同步函数 + 模块级错误闭集 [`Error`]。
//!
//! 纪律：
//!
//! - **同步函数**：无 `async`、无 `Port` 泛型参（`05-涌现叙事与小说构造.md:34` 的零 LLM 纪律）。
//!   「从 `spawn_blocking` 调用」指**调用方**用 `tokio::task::spawn_blocking` 包装本函数——
//!   本 crate 的第三方表里没有 `tokio`（`02-crate与目标文件.md:284`），库 crate 不建 runtime。
//! - **并发走 `rayon`**：并行展开在本 crate 内完成（`02-crate与目标文件.md:299`），
//!   不自造线程池。
//! - **随机只经注入端口**：每局消耗的随机字全部从形参 `rng` 顺序取出，再分发给并行任务；
//!   本模块不自建 PRNG（`08-能力-底座与叙事侧.md:2128`），也不在模块级存种子。

use core::fmt::Write as _;

use kernel_schema::model::Digest;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::combat::{Encounter, ROUND_BUDGET, Rng, Segment};

// 本模块只做**路径再导出**，既有引用路径 `narrative_agent::combat_mc::<常量名>` 不变，
// 定义点与文档正文见 [`kernel_schema::tuning`]。

/// 预演局数的上界（限额闸的闸值面）。
pub use kernel_schema::tuning::MAX_SAMPLES;
/// 单局回合数的下界（含）。
pub use kernel_schema::tuning::MIN_ROUNDS;
/// 预演局数的下界（含）。
pub use kernel_schema::tuning::MIN_SAMPLES;

/// 战斗预演的错误面（定义点本模块，`01-契约与错误面.md:187`）。
///
/// 出现在 `pub fn preview` 的公开签名上 ⇒ 加 `#[non_exhaustive]`
/// （`01-契约与错误面.md:233`）；禁 `Other(String)` 兜底。
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// 限额越界：`field` 是被越界的限额字段名（`"samples"` / `"rounds"`）。
    #[error("预演限额越界：{field}")]
    BadLimit {
        /// 被越界的限额字段名。
        field: &'static str,
    },
    /// 参与者为空：没有可展开的参战方。
    #[error("预演参与者为空：至少需要一名参战方")]
    NoParticipants,
}

/// 脚本里的一步：谁出手、这一动作类别的伤害权重。
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Step {
    /// 出手者（`participants` 的下标）。
    pub actor: usize,
    /// 伤害权重（`1.0` 是常规一击；`<= 0` 或非有限值按 `1.0` 处理，不 panic）。
    pub weight: f64,
}

/// 目标结局：要谁赢、胜率至少多少。
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Goal {
    /// 目标赢家（`participants` 的下标）；`None` 表示不设目标。
    pub winner: Option<usize>,
    /// 目标胜率下界。
    pub min_share: f64,
}

/// 预演限额：局数与单局回合上限。
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Limits {
    /// 预演局数。
    pub samples: usize,
    /// 单局回合上限（不超过 [`ROUND_BUDGET`]）。
    pub rounds: u32,
}

/// 预演报告：胜率分布 + 达成判定 + 可复算摘要。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Forecast {
    /// 实际预演局数。
    pub samples: usize,
    /// 每个参战者的胜局数（与 `participants` 同序）。
    pub wins: Vec<usize>,
    /// 每个参战者的胜率（与 `wins` 逐项对应）。
    pub shares: Vec<f64>,
    /// 未决局数（脚本走完仍有两人以上站立）。
    pub unresolved: usize,
    /// 相邻胜率桶的最大断层（降序排列后相邻两桶之差的最大值；不足两桶时为 `0.0`）。
    pub margin: f64,
    /// 目标是否达成：`spec.winner == None` 恒为 `false`（无目标即无达成）。
    pub goal_met: bool,
    /// 报告摘要：覆盖上面全部字段的 canonical 文本摘要。
    pub digest: Digest,
}

/// 一局的结果：赢家下标（`None` 表示未决）与本局消耗的回合数。
type Tally = (Option<usize>, u32);

/// Monte Carlo 战斗预演：并行展开 `limits.samples` 局，返回胜率分布报告。
///
/// 形参集恰为上列五个（`spec:306`）；随机经形参 [`Rng`] 注入而非自建。
pub fn preview(
    participants: &[String],
    script: &[Step],
    spec: &Goal,
    limits: &Limits,
    rng: &mut impl Rng,
) -> Result<Forecast, Error> {
    if participants.is_empty() {
        return Err(Error::NoParticipants);
    }
    if !(MIN_SAMPLES..=MAX_SAMPLES).contains(&limits.samples) {
        return Err(Error::BadLimit { field: "samples" });
    }
    if !(MIN_ROUNDS..=ROUND_BUDGET).contains(&limits.rounds) {
        return Err(Error::BadLimit { field: "rounds" });
    }

    // 每局消耗的随机字：出手序每人一字 + 脚本每步一字 + 收束推进每步一字 + 余量。
    // 收束步数由状态机自己的预算闸（`ROUND_BUDGET`）封顶，故不计入 `limits.rounds`。
    // 全部在主线程上从注入端口顺序取出 ⇒ 并行调度不影响随机序列（可复算）。
    let per_sample = participants
        .len()
        .saturating_add(script.len())
        .saturating_add(usize::try_from(ROUND_BUDGET).unwrap_or(0).saturating_mul(2))
        .saturating_add(8);
    let total = per_sample.saturating_mul(limits.samples);
    let mut words: Vec<u64> = Vec::with_capacity(total);
    for _ in 0..total {
        words.push(rng.next_u64());
    }

    let tallies: Vec<Tally> = words
        .par_chunks(per_sample.max(1))
        .map(|chunk| {
            let mut source = Words::new(chunk);
            run_once(participants, script, limits.rounds, &mut source)
        })
        .collect();

    let mut wins = vec![0usize; participants.len()];
    let mut unresolved = 0usize;
    for (winner, _) in &tallies {
        match winner {
            Some(index) => {
                if let Some(counter) = wins.get_mut(*index) {
                    *counter = counter.saturating_add(1);
                }
            }
            None => unresolved = unresolved.saturating_add(1),
        }
    }

    let samples = tallies.len();
    let shares: Vec<f64> = wins
        .iter()
        .map(|count| {
            let numerator = f64::from(u32::try_from(*count).unwrap_or(u32::MAX));
            let denominator = f64::from(u32::try_from(samples).unwrap_or(u32::MAX).max(1));
            numerator / denominator
        })
        .collect();
    let margin = largest_gap(&shares);
    let goal_met = spec
        .winner
        .and_then(|index| shares.get(index))
        .is_some_and(|share| *share >= spec.min_share);

    let mut seed_text = String::with_capacity(256);
    let _ = write!(seed_text, "mc|{}|{}|", samples, limits.rounds);
    // 摘要覆盖**逐局结果序**（不只是聚合计数）：同输入 ⇒ 逐局相同 ⇒ 摘要相同；
    // 换随机序列 ⇒ 逐局序不同 ⇒ 摘要不同。聚合计数本身可能偶然相同，逐局序不会。
    for (winner, spent) in &tallies {
        match winner {
            Some(index) => {
                let _ = write!(seed_text, "w{index}.{spent};");
            }
            None => {
                let _ = write!(seed_text, "u.{spent};");
            }
        }
    }
    for (name, count) in participants.iter().zip(&wins) {
        let _ = write!(seed_text, "|{name}={count};");
    }
    let _ = write!(
        seed_text,
        "|unresolved={unresolved}|margin={margin:.6}|goal={}",
        u8::from(goal_met)
    );
    let digest = Digest::of_text(&seed_text);

    Ok(Forecast {
        samples,
        wins,
        shares,
        unresolved,
        margin,
        goal_met,
        digest,
    })
}

/// 跑一局：按脚本逐步出手，脚本走完后按同一状态机推进到收束。
fn run_once(
    participants: &[String],
    script: &[Step],
    rounds: u32,
    source: &mut Words<'_>,
) -> Tally {
    let mut state = Encounter::new(participants, &mut *source);
    for step in script {
        if state.phase() == Segment::Done {
            break;
        }
        // 显式再借用：`source` 之后还要接着用作推进的随机源。
        state.strike(step.actor, step.weight, &mut *source);
    }
    // 收束推进：状态机的预算闸自己会把阶段推到 `Rout` / `Done`，这里只按有限步数兜底。
    let mut guard = usize::try_from(rounds).unwrap_or(0).saturating_add(4);
    while state.phase() != Segment::Done && guard > 0 {
        let phase = state.advance(&mut *source);
        if phase == Segment::Rout {
            state.advance(&mut *source);
        }
        guard = guard.saturating_sub(1);
    }

    let winner = if state.standing() == 1 {
        state.fighters().iter().position(|fighter| fighter.hp > 0.0)
    } else {
        None
    };
    let spent = u32::try_from(state.round()).unwrap_or(u32::MAX);
    (winner, spent)
}

/// 相邻胜率桶的最大断层：降序排列后相邻两桶之差的最大值。
///
/// 相邻遍历用 `array_windows::<2>()`，不手写下标（`RUST-FEATURES.md`）。
fn largest_gap(shares: &[f64]) -> f64 {
    let mut sorted: Vec<f64> = shares.to_vec();
    sorted.sort_by(|left, right| right.total_cmp(left));
    sorted
        .array_windows::<2>()
        .map(|pair| (pair[0] - pair[1]).max(0.0))
        .fold(0.0, f64::max)
}

/// 从注入端口取出的随机字列表的**回放器**（不是 PRNG：无状态演化、无新随机源）。
///
/// 它只把主线程上按序抽到的字按序吐出，使并行任务共享同一条可复算的随机序列。
#[derive(Debug)]
struct Words<'a> {
    words: &'a [u64],
    cursor: usize,
}

impl<'a> Words<'a> {
    /// 绑定一段已抽出的随机字。
    const fn new(words: &'a [u64]) -> Self {
        Self { words, cursor: 0 }
    }
}

impl Rng for Words<'_> {
    fn next_u64(&mut self) -> u64 {
        let word = self.words.get(self.cursor).copied();
        self.cursor = self.cursor.saturating_add(1);
        // 取尽时回落到最后一个字（不 panic、不引入新随机源）。
        word.unwrap_or_else(|| self.words.last().copied().unwrap_or(0))
    }

    fn uniform(&mut self, lo: f64, hi: f64) -> f64 {
        // 退化区间（含任一为 NaN 时 `partial_cmp` 返回 `None`）一律回落到下界，
        // 与 `Rng::uniform` 的端口语义一致：不 panic、不产生区间外取值。
        let Some(ordering) = hi.partial_cmp(&lo) else {
            return lo;
        };
        if ordering != core::cmp::Ordering::Greater {
            return lo;
        }
        let word = self.next_u64();
        // 取高 32 位做 [0, 1] 上的定点映射：截断走 `try_from`，不用 `as`。
        let Ok(high) = u32::try_from(word >> 32) else {
            return lo;
        };
        let unit = f64::from(high) / f64::from(u32::MAX);
        lo + (hi - lo) * unit
    }
}
