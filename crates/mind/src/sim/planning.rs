//! 计划层：可做之事枚举 → 目标阶梯排序 → 停滞与防抖 → CEM 选优（零 LLM）。
//!
//! 三条纪律：
//!
//! - **零 LLM 零 IO**：本模块零 `async`、零端口泛型参、零 `Path`，全部是纯计算。
//! - **排序键单源**：[`rank_goals`] 的排序键只有一处定义（[`rank_key`]）；并列（键完全
//!   相等）由稳定排序保持输入序，不写第二份比较式。
//! - **跳过 `as` 截断**：浮点 → 整数的名额换算改成整数计数（[`elite_quota`]），
//!   `usize` / `u32` → `f32` 一律走 `try_from` + `f32::from`。

use kernel::schema::tuning::{DEBOUNCE, NARRATIVE_SIM_PLANNING_PROG_STEP, STALL_LIMIT};
use serde::{Deserialize, Serialize};

use crate::sim::agent_state::{Key, States};
use crate::sim::drives::Plan;

/// 候选行动（闭集 `enum`，不是动词词表）。
///
/// 变体与 §8.6 边界 5 的行动类别一一对应：事件在诞生处已经是类型，不存在「谓词字符串 →
/// 动作类别」的第二套分类。落盘串由 [`kernel::wire_closed_set!`] 的同一张表给出。
#[derive(Clone, Debug)]
pub struct Candidate {
    /// 行动类别（闭集）。
    pub kind: Action,
    /// 该候选的分数（越高越优先；来源由调用点决定，本模块只做排序与截断）。
    pub score: f32,
}

kernel::wire_closed_set!(Action {
    Attack => "attack",
    Defend => "defend",
    Move => "move",
    Talk => "talk",
    Observe => "observe",
    Rest => "rest",
});

/// CEM 选优的统计面（`rounds` / `elite_frac` / `samples` 三项即入参回显）。
#[derive(Clone, Copy, Debug)]
pub struct Info {
    /// 实际跑过的轮数（候选 ≤ 1 时为 0）。
    pub rounds: usize,
    /// 精英占比（每轮保留 `floor(len × elite_frac)` 个，至少 1 个）。
    pub elite_frac: f32,
    /// 每轮采样条数。
    pub samples: usize,
}

/// 可做之事 → 状态键的单源映射（表序即产出序）。
///
/// 依据 §8.6 边界 5「行动集是类型不是词表」：选项**全部从当前可做之事派生**——读不到某个
/// 状态键就没有那一类选项（缺失纪律：不拿默认值造一条选项）。`UnconsciousAcc` / `Slip`
/// 不是可做之事，故不在表内。
const OPTIONS: &[(Key, Action)] = &[
    (Key::Drive, Action::Attack),
    (Key::Anxiety, Action::Defend),
    (Key::Need, Action::Move),
    (Key::Emotion, Action::Talk),
    (Key::Attitude, Action::Observe),
];

/// 可做之事枚举 → 候选选项（确定性，零 LLM）。
///
/// 每个状态键至多产出一条选项，分数就是该键的当前值（`States` 已在写入口钳制到 `0..=1`）。
/// 读不到任何状态键 ⇒ 空表（此刻没有可做之事，不返回默认选项表）。
pub fn action_options(states: &States, agent: &str) -> Vec<Candidate> {
    let mut options: Vec<Candidate> = Vec::with_capacity(OPTIONS.len());
    for (key, action) in OPTIONS {
        let Some(score) = states.read(agent, *key) else {
            continue;
        };
        options.push(Candidate {
            kind: *action,
            score,
        });
    }
    options
}

/// 排序键（**唯一**一处定义）：分数降序 ⇒ 键取相反数。
///
/// [`rank_goals`] 的 `sort_by` 用的就是它；并列（键完全相等）由稳定排序保持输入序，故
/// 「并列打散」不需要第二份比较式（§8.6「排序键单源：`rank_goals` 与并列打散的排序键
/// 必须同式」）。
fn rank_key(goal: &(String, f32)) -> f32 {
    -goal.1
}

/// 目标阶梯排序（排序键单源）。
///
/// 分数降序；键相等时**保持输入序**（`Vec::sort_by` 是稳定排序），因此并列目标不会被
/// 某个隐式次序打散。`f32` 用 `total_cmp` 比较（NaN 也不 panic）。
pub fn rank_goals(goals: &[(String, f32)]) -> Vec<(String, f32)> {
    let mut ranked: Vec<(String, f32)> = goals.to_vec();
    ranked.sort_by(|left, right| rank_key(left).total_cmp(&rank_key(right)));
    ranked
}

/// 选目标：取排序后的第一名；空表 ⇒ `None`（不返回默认目标）。
pub fn pick_goal(goals: &[(String, f32)]) -> Option<(String, f32)> {
    rank_goals(goals).into_iter().next()
}

/// 候选预览：分数降序后按行动类别去重，取前 `k` 条。
///
/// **邻接判定单源**：去重只看「排序后相邻两条是否同类」（`slice::array_windows::<2>()`，
/// 禁手写下标）。`k == 0` ⇒ 空表。
pub fn preview_candidates(candidates: &[Candidate], k: usize) -> Vec<Candidate> {
    if k == 0 {
        return Vec::new();
    }
    let mut ranked: Vec<Candidate> = candidates.to_vec();
    ranked.sort_by(|left, right| right.score.total_cmp(&left.score));
    let mut preview: Vec<Candidate> = Vec::with_capacity(k);
    let Some(first) = ranked.first() else {
        return preview;
    };
    preview.push(first.clone());
    if preview.len() >= k {
        return preview;
    }
    for window in ranked.array_windows::<2>() {
        let (previous, next) = (&window[0], &window[1]);
        if next.kind != previous.kind {
            preview.push(next.clone());
            if preview.len() >= k {
                break;
            }
        }
    }
    preview
}

/// 将 `Plan::prog` 钳到停滞净值合同：非有限值回落 `0.0`，否则落在
/// `[-STALL_LIMIT, STALL_LIMIT]`。
///
/// 上限与下限对称，避免成功回合把净值抬到无界、随后要用同样多的停滞拍才能触发
/// [`STALL_LIMIT`]。落盘往返与 [`stall_update`] 共用这一处。
#[must_use]
pub(crate) fn clamp_prog(value: f32) -> f32 {
    if !value.is_finite() {
        return 0.0;
    }
    let limit = f32::from(STALL_LIMIT);
    value.clamp(-limit, limit)
}

/// 停滞更新（滞后式：有进展 +1、无进展 −1，净值钳在 `[-STALL_LIMIT, STALL_LIMIT]`）。
///
/// 计数落在 `Plan::prog` 上（**进展净值**：正 = 有进展的回合净多，负 = 连续停滞的深度），
/// 只有连续停滞深度达到 [`STALL_LIMIT`] 才把 `Plan::stall` 置真——单次误判（这一步恰好
/// 没推动）不会把计划判死，这正是滞后（hysteresis）的含义。
pub fn stall_update(plan: &mut Plan, stalled: bool) {
    let floor = -f32::from(STALL_LIMIT);
    let ceiling = f32::from(STALL_LIMIT);
    let current = clamp_prog(plan.prog);
    if stalled {
        plan.prog = (current - NARRATIVE_SIM_PLANNING_PROG_STEP).max(floor);
        plan.stall = plan.prog <= floor;
        return;
    }
    plan.prog = (current + NARRATIVE_SIM_PLANNING_PROG_STEP).clamp(0.0, ceiling);
    plan.stall = false;
}

/// 是否重规划：受滞后停滞与防抖**双条件**约束。
///
/// ① 滞后停滞：`plan.stall`（只在连续停滞达 [`STALL_LIMIT`] 后由 [`stall_update`] 置真）
/// 且本轮仍报停滞（`stalled`）；
/// ② 防抖：距上次换计划的回合数（`plan.since_replan`）需达 [`DEBOUNCE`]——刚换过计划的
/// 最初几拍再停也不换（第二道闸；`DEBOUNCE < STALL_LIMIT` 时它在常态下不会先触发，但
/// 阈值若被调小它就是唯一拦住抖动的那道）。
///
/// 无计划（`text` 与 `steps` 皆空）⇒ `true`（参照实现 `storygen/sim/planning.py:213`：
/// 无计划即需要规划）。
pub fn should_replan(plan: &Plan, stalled: bool) -> bool {
    if plan.text.trim().is_empty() && plan.steps.is_empty() {
        return true;
    }
    let hysteretic = plan.stall;
    let debounced = plan.since_replan >= DEBOUNCE;
    hysteretic && stalled && debounced
}

/// CEM 选优：采样 → 展开打分 → 保留精英 → 用精英的行动类别收缩候选池。
///
/// 展开失败**记 `f64::NEG_INFINITY`**（不当 `0.0`，也不写 `-1.0` 之类魔数）：零分会被选成
/// 精英。判定口径：`rollout` 返回非有限值（`NaN` / `±inf`）即视为「展开失败」，该候选的
/// 分数按 `-inf` 记，且**不进入精英集**（§8.6 边界 2）。
///
/// 返回 `(最优候选, 最优分数, 统计面)`；所有候选都展开失败 ⇒ `(None, -inf, ..)`。
/// `seed` 是本模块唯一的随机入口，用确定性混排（xorshift64 变体）产生采样序——同一 `seed`
/// 与同一候选表恒得同一结果。
pub fn cem_plan(
    candidates: &[Candidate],
    rollout: &mut dyn FnMut(&Candidate) -> f64,
    score: &mut dyn FnMut(&Candidate) -> f64,
    rounds: usize,
    elite_frac: f32,
    samples: usize,
    seed: u64,
) -> (Option<Candidate>, f64, Info) {
    let info = Info {
        rounds,
        elite_frac,
        samples,
    };
    let Some(first) = candidates.first() else {
        return (None, f64::NEG_INFINITY, stats(info, 0));
    };
    if candidates.len() == 1 {
        let single = evaluate(first, rollout, score);
        return (Some(first.clone()), single, stats(info, 0));
    }
    let mut mixer = Mixer::new(seed);
    let mut pool: Vec<Candidate> = candidates.to_vec();
    let mut best: Option<Candidate> = None;
    let mut best_score = f64::NEG_INFINITY;
    for _ in 0..rounds.max(1) {
        let draws = samples.max(1);
        let mut scored: Vec<(f64, Candidate)> = Vec::with_capacity(draws);
        for _ in 0..draws {
            let Some(pick) = pool.get(mixer.index(pool.len())) else {
                continue;
            };
            let value = evaluate(pick, rollout, score);
            if value > best_score {
                best_score = value;
                best = Some(pick.clone());
            }
            scored.push((value, pick.clone()));
        }
        if scored.is_empty() {
            break;
        }
        scored.sort_by(|left, right| right.0.total_cmp(&left.0));
        let quota = elite_quota(scored.len(), elite_frac);
        let mut kinds: Vec<Action> = Vec::with_capacity(quota);
        for (value, candidate) in scored.iter().take(quota) {
            // 展开失败项不进精英集（`-inf` 不是「很差的可行解」，是「不可行」）。
            if *value == f64::NEG_INFINITY {
                continue;
            }
            if !kinds.contains(&candidate.kind) {
                kinds.push(candidate.kind);
            }
        }
        if kinds.is_empty() {
            break;
        }
        pool = candidates
            .iter()
            .filter(|candidate| kinds.contains(&candidate.kind))
            .cloned()
            .collect();
        if pool.is_empty() {
            break;
        }
    }
    (best, best_score, stats(info, rounds.max(1)))
}

/// 单条候选的展开 + 打分（非有限值一律记作「不可行」）。
fn evaluate(
    candidate: &Candidate,
    rollout: &mut dyn FnMut(&Candidate) -> f64,
    score: &mut dyn FnMut(&Candidate) -> f64,
) -> f64 {
    let expanded = rollout(candidate);
    if !expanded.is_finite() {
        return f64::NEG_INFINITY;
    }
    let value = score(candidate);
    if value.is_finite() {
        value
    } else {
        f64::NEG_INFINITY
    }
}

/// 精英名额：`floor(总数 × elite_frac)`，至少 1。
///
/// 参照实现 `storygen/sim/planning.py:265` 是 `max(1, int(len(scored) * elite_frac))`
/// （`int()` 截断 ⇒ 下取整）。本件用整数计数实现（`i / total <= frac` 的最大 `i`），
/// 不走浮点 → 整数截断；`usize → u32 → f32` 走 `try_from` / `From`，不用 `as`。
fn elite_quota(total: usize, elite_frac: f32) -> usize {
    if total == 0 {
        return 0;
    }
    let frac = if elite_frac.is_nan() {
        0.0
    } else {
        elite_frac.clamp(0.0, 1.0)
    };
    let count = u32::try_from(total).unwrap_or(u32::MAX);
    // 比较在 `f64` 上做：`u32 → f64` 与 `f32 → f64` 都是**无损加宽**（`u32` 没有
    // `From<u32> for f32`，故取 `f64` 这条既有 `From` 实现的路），全程不用 `as`。
    let counted = f64::from(count);
    let frac = f64::from(frac);
    let mut quota = 0_u32;
    for rank in 1..=count {
        if f64::from(rank) / counted <= frac {
            quota = rank;
        }
    }
    usize::try_from(quota).unwrap_or(1).max(1)
}

/// 统计面回填（`rounds` 用实际轮数，其余原样回显）。
fn stats(mut info: Info, rounds: usize) -> Info {
    info.rounds = rounds;
    info
}

/// 确定性混排器（xorshift64 变体；种子 0 先混一次，避免全零状态恒定输出 0）。
struct Mixer {
    state: u64,
}

impl Mixer {
    /// 以调用方给出的 `seed` 建一个混排器。
    fn new(seed: u64) -> Self {
        Self {
            state: seed ^ 0x9e37_79b9_7f4a_7c15,
        }
    }

    /// 下一个 64 位伪随机数。
    fn next(&mut self) -> u64 {
        let mut state = self.state;
        state ^= state >> 12;
        state ^= state << 25;
        state ^= state >> 27;
        self.state = state;
        state.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    /// `0..len` 内的一个下标（`len == 0` 时返回 0，由调用方用 `get` 兜住）。
    ///
    /// `usize → u64` 走 `try_from`（宽化也不写 `as`）：取模结果落在 `0..len`，
    /// 回转 `usize` 恒成功。
    fn index(&mut self, len: usize) -> usize {
        let Ok(width) = u64::try_from(len) else {
            return 0;
        };
        if width == 0 {
            return 0;
        }
        usize::try_from(self.next() % width).unwrap_or(0)
    }
}
