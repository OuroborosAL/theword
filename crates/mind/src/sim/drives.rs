//! 驱力层 + 洞识回合：`Drive` / `Needs` / `Pad` / `Plan` / `Emotion` / `Record`。
//!
//! 三条硬边界：
//!
//! 1. **角色状态只有一个写入口。** 本模块不持状态仓，一切数值写入都经
//!    [`States::write`] / [`States::bump`]（§8.5 边界 1）；`Key::UnconsciousAcc` /
//!    `Key::Slip` 的写入点同理落在 `agent_state` 的字段上，不散在状态袋里。
//! 2. **键面是闭集。** 七个隐式状态键由 [`Key`] 承载，运行期键面校验退化为类型
//!    （§8.5 边界 2）；本模块不传 `&str` 键。
//! 3. **目标生成单源。** 目标文本表与前缀表合并为一张 [`Aim`] 闭集 + 文案表
//!    （§8.5 边界 6）：文本即该闭集的落盘串，前缀由同一串派生，强度读取取真值
//!    （`goal_strength`）；不在其它模块另立第二份生成源。
//!
//! 错误面：无。§3.2.1 表二未登记 `drives` 的错误类型，因此本模块全部函数不返回
//! `Result`；强度读取取真值、越阈即生成，不报错（§3 `drives.rs` 错误面段）。
//!
//! - [`Aim`] 的落盘串 = 目标文案本身，前缀取首段 `:` 之前的部分（依据 §8.5 边界 6
//!   「目标文本表与前缀表合并为一张枚举 + 文案表」，未给具体文本）。
//! - 生成即泄压的幅度取私有常量 `RELIEF`（依据 legacy `spawn_goals_if_threshold` 的
//!   「生成即泄压」，规格只规定「越阈即生成」，未给幅度）。
//! - [`attitude_note`] 的注记折叠式、[`disposition_update`] 的键面落点、[`plan_tick`] 的
//!   推进公式见各自文档。

use core::fmt::Write as _;

// `wire_closed_set!` 的展开点须在作用域内可解析这两个 derive 名（`#[serde(rename)]` 同理），
// 与 `kernel::schema::consts` 内各闭集展开点的做法一致。
use kernel::schema::tuning::{NARRATIVE_SIM_DRIVES_MAG_SCALE, RELIEF};
use serde::{Deserialize, Serialize};

use crate::sim::agent_state::{Key, States};

/// 判定结果的叙事侧只读投影（自原 `director.rs` 迁入，避免为两个类型保留整文件）。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// 判「败」。
    Defeat,
    /// 维持（未判败）。
    Hold,
}

/// 判定结果的叙事侧只读投影（字段面见 [`Kind`] 的说明）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Verdict {
    /// 判定结论。
    pub kind: Kind,
    /// 是否越过超我约束。
    pub superego_violation: bool,
}

// 情绪闭集（八变体；变体名用中文词面是既有契约，落盘串与词面同源）。
//
// 悲伤, 羞耻 }`）。闭集由 `kernel::wire_closed_set!` 展开：变体 / 落盘串 / `ALL` /
// `WIRE` / `as_str` / `TryFrom<&str>` 出自同一张表，表外串在 `TryFrom` 期即拒，
// 情绪不以字符串或整数码承载（禁「Emotion 写成字符串或整数码」）。
// 枚举自身的文档由宏展开产出（`#[doc = concat!(...)]`），故此处用行注释而非文档注释。
kernel::wire_closed_set!(Emotion {
    愤怒 => "愤怒",
    恐惧 => "恐惧",
    焦虑 => "焦虑",
    渴望 => "渴望",
    喜悦 => "喜悦",
    平静 => "平静",
    悲伤 => "悲伤",
    羞耻 => "羞耻",
});

// 涌现目标的类别闭集：目标文本表与前缀表的**唯一**载体（§8.5 边界 6）。
//
// 四个变体与 [`Needs`] 的四个供给量一一对应：匮乏越阈即生成该类目标，强度取真值
// （见 `goal_strength`）。落盘串即目标文案（"前缀: 正文" 形态），前缀由同一串派生
// （见 `prefix_of`），因此不存在第二份前缀表。
//
// 待定口径：§8.5 只规定「目标文本表与前缀表合并为一张 `Aim` 枚举 + 文案表」，
// 未给定文案字句；此处按四个供给量的语义逐项取定。
// 枚举自身的文档由宏展开产出，故此处用行注释而非文档注释。
kernel::wire_closed_set!(Aim {
    Food => "寻求补给: 觅食与进食",
    Rest => "寻求休息: 睡一觉恢复",
    Social => "寻求联结: 亲密与被理解",
    Safety => "寻求安全: 退到有遮挡处",
});

/// 四个 0..1 供给量。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Needs {
    /// 食物供给量（`0..=1`；越低越匮乏）。
    pub food: f32,
    /// 休息供给量（`0..=1`）。
    pub rest: f32,
    /// 社交供给量（`0..=1`）。
    pub social: f32,
    /// 安全供给量（`0..=1`）。
    pub safety: f32,
}

/// PAD 情绪空间。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pad {
    /// 愉悦度（pleasure）。
    pub p: f32,
    /// 唤醒度（arousal）。
    pub a: f32,
    /// 支配度（dominance）。
    pub d: f32,
}

/// 计划状态（§8.5 公开面表给定的字段面）。
///
/// 六个字段即 §8.5 逐字给出的 `struct Plan { text, prog, stall, steps, since_replan, tried }`；
/// 本模块不增字段（新增语义维度需要规格变更）。
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    /// 当前计划文本（空串表示尚未立计划）。
    pub text: String,
    /// 计划完成度（`0..=1`）。
    pub prog: f32,
    /// **机械停滞**通道：由行动是否踩中计划派生（第二通道见 [`self_report_stall`]）。
    pub stall: bool,
    /// 计划步骤表；目标生成写在这里（见 [`spawn_goals_if_threshold`]）。
    pub steps: Vec<String>,
    /// 距上次重规划的回合数（防抖计数，由 [`plan_tick`] 推进）。
    pub since_replan: u32,
    /// 已试过的目标（换目标时用于排除）。
    pub tried: Vec<String>,
}

/// 角色驱力。
#[derive(Clone, Debug, PartialEq)]
pub struct Drive {
    /// 角色名（状态仓的键）。
    pub agent: String,
    /// 四个 0..1 供给量。
    pub needs: Needs,
    /// PAD 情绪空间。
    pub pad: Pad,
    /// 计划状态。
    pub plan: Plan,
}

/// 洞识回合产物。
#[derive(Clone, Debug)]
pub struct Record {
    /// 角色名。
    pub agent: String,
    /// 本回合的驱力摘要（真值读取，不是派生分）。
    pub drive: String,
    /// 回合号。
    pub round_no: i64,
    /// 洞识文本（判定结果折叠成的审计记录）。
    pub text: String,
}

/// 目标强度：该类目标对应的供给匮乏量（真值，恒在 `0..=1`）。
///
/// 供给非有限（`NaN` / `±inf`）时强度记 `0`，不生成目标。
fn goal_strength(drive: &Drive, kind: Aim) -> f32 {
    let supply = supply_of(drive.needs, kind);
    if !supply.is_finite() {
        return 0.0;
    }
    (1.0 - supply).clamp(0.0, 1.0)
}

/// 洞识回合：把一次判定折成驱力增量，返回洞识记录。
///
/// `drive: &Drive` 是不可变借用（签名事实）：本函数**只产出记录、不写状态**——驱力增量的
/// 落地点是调用方经 [`States::write`] / [`States::bump`] 的写入（§8.5 边界 1：唯一写入口）。
/// `None` 表示本轮没有判定，记录里显式写出「无判定」，不伪造结论（叙事侧不造事实）。
#[must_use]
pub fn apply_insight(
    agent: &str,
    drive: &Drive,
    verdict: Option<&Verdict>,
    round_no: i64,
) -> Record {
    let line = drive_line(drive);
    let mut text = String::with_capacity(line.len() + 48);
    match verdict {
        None => {
            // `fmt::Write for String` 的 `write_str` 恒为 `Ok`，`Err` 不可达；库代码禁
            // `unwrap` / `expect`，按本 crate 既有写法丢弃这个不可达的 `Err`。
            let _ = write!(text, "无判定（本轮未取得洞识）：{line}");
        }
        Some(v) => {
            let outcome = match v.kind {
                Kind::Defeat => "败",
                Kind::Hold => "持",
            };
            let _ = write!(text, "洞识：判定{outcome}");
            if v.superego_violation {
                text.push_str("，触犯超我（需悔意 / 补偿 / 压抑之一）");
            } else {
                text.push_str("，未触犯超我");
            }
            let _ = write!(text, "；{line}");
        }
    }
    Record {
        agent: agent.to_owned(),
        drive: line,
        round_no,
        text,
    }
}

/// 越阈即生成目标，强度取真值（非零）。
///
/// `threshold` 越界（`< 0` 或 `> 1`）按闭区间钳制；返回本轮真正新生成的目标文案（顺序
/// 即 [`Aim::ALL`] 的表序，确定性）。
pub fn spawn_goals_if_threshold(drive: &mut Drive, threshold: f32) -> Vec<String> {
    if !threshold.is_finite() {
        return Vec::new();
    }
    let floor = threshold.clamp(0.0, 1.0);
    let mut spawned: Vec<String> = Vec::new();
    for kind in Aim::ALL.iter().copied() {
        let strength = goal_strength(drive, kind);
        // 强度取真值：零强度（供给已满或非有限）不生成；未越阈不生成。
        if !strength.is_finite() || strength <= 0.0 || strength < floor {
            continue;
        }
        let prefix = prefix_of(kind);
        let already = drive.plan.steps.iter().any(|step| step.starts_with(prefix));
        if already {
            continue;
        }
        let text = kind.as_str();
        drive.plan.steps.push(text.to_owned());
        spawned.push(text.to_owned());
        vent(&mut drive.needs, kind);
    }
    spawned
}

/// 态度更新：对 `agent` 的态度键做一次增量写。
pub fn attitude_update(states: &mut States, agent: &str, delta: f32) {
    states.bump(agent, Key::Attitude, delta);
}

/// 态度记录：把一条注记折成态度值落库。
pub fn attitude_note(states: &mut States, agent: &str, note: &str) {
    let folded = fold_note(note);
    states.write(agent, Key::Attitude, folded);
}

/// 性格倾向更新：人际倾向的单点落账。
pub fn disposition_update(states: &mut States, agent: &str, delta: f32) {
    states.bump(agent, Key::Attitude, delta);
}

/// 停滞自报通道：模型自报的 `isInLoop`。
#[must_use]
pub fn self_report_stall(plan: &Plan, reported: bool) -> bool {
    reported && !plan.text.trim().is_empty()
}

/// 停滞双源比对：两通道不一致即为 `true`（不一致时记事件，不二选一）。
#[must_use]
pub fn stall_sources_disagree(plan: &Plan, reported: bool) -> bool {
    let mechanical = plan.stall;
    let said = self_report_stall(plan, reported);
    mechanical != said
}

/// 计划节拍推进。
pub fn plan_tick(plan: &mut Plan) {
    plan.since_replan = plan.since_replan.saturating_add(1);
}

/// 将标量钳制至 `[0.0, 1.0]`，非有限值（`NaN` / `±inf`）统一回落 `0.0`。
fn clamp_unit_f64(value: f64) -> f64 {
    if !value.is_finite() {
        return 0.0;
    }
    value.clamp(0.0, 1.0)
}

/// 创伤应激衰减：`stress * (1.0 - decay)`（双参先经非有限护栏并钳制到 `[0.0, 1.0]`）。
#[must_use]
pub fn apply_trauma_decay(stress: f64, decay: f64) -> f64 {
    let s = clamp_unit_f64(stress);
    let d = clamp_unit_f64(decay);
    (s * (1.0 - d)).clamp(0.0, 1.0)
}

/// 同场情绪传染：将自身焦虑向在场同伴焦虑均值（忽略非有限样本）按 `weight` 混合，钳制到 `[0.0, 1.0]`。
#[must_use]
pub fn emotion_contagion(self_anxiety: f64, peer_anxieties: &[f64], weight: f64) -> f64 {
    let own = clamp_unit_f64(self_anxiety);
    let w = clamp_unit_f64(weight);
    if w <= 0.0 || peer_anxieties.is_empty() {
        return own;
    }
    let mut sum = 0.0_f64;
    let mut count = 0_u32;
    for &peer in peer_anxieties {
        if peer.is_finite() {
            sum += peer.clamp(0.0, 1.0);
            count = count.saturating_add(1);
        }
    }
    if count == 0 {
        return own;
    }
    let mean = sum / f64::from(count);
    (own * (1.0 - w) + mean * w).clamp(0.0, 1.0)
}

/// 创伤对驱力/风险偏好的非线性偏置（`stress^2`，低应激扰动小、重创伤偏置强），钳制到 `[0.0, 1.0]`。
#[must_use]
pub fn trauma_drive_bias(stress: f64) -> f64 {
    let s = clamp_unit_f64(stress);
    (s * s).clamp(0.0, 1.0)
}

/// `Aim` → 对应供给量（只读）。
fn supply_of(needs: Needs, kind: Aim) -> f32 {
    match kind {
        Aim::Food => needs.food,
        Aim::Rest => needs.rest,
        Aim::Social => needs.social,
        Aim::Safety => needs.safety,
    }
}

/// `Aim` → 对应供给量（可变借用；写回只经 `vent`）。穷尽 `match`：新增类必须在此加臂。
fn supply_mut(needs: &mut Needs, kind: Aim) -> &mut f32 {
    match kind {
        Aim::Food => &mut needs.food,
        Aim::Rest => &mut needs.rest,
        Aim::Social => &mut needs.social,
        Aim::Safety => &mut needs.safety,
    }
}

/// 生成即泄压：把对应供给量抬升 `RELIEF`，并钳制在 `0..=1`。
fn vent(needs: &mut Needs, kind: Aim) {
    let supply = supply_mut(needs, kind);
    *supply = (*supply + RELIEF).clamp(0.0, 1.0);
}

/// 目标前缀：文案串首个 `:` 之前的部分（与文案同源，不另立前缀表）。
fn prefix_of(kind: Aim) -> &'static str {
    let text = kind.as_str();
    match text.split_once(':') {
        Some((prefix, _)) => prefix,
        None => text,
    }
}

/// 把一条态度注记折成 `[-1, 1]` 的确定性数值（见 [`attitude_note`] 的待定口径）。
fn fold_note(note: &str) -> f32 {
    let trimmed = note.trim();
    let mut chars = trimmed.chars();
    let Some(mark) = chars.next() else {
        return 0.0;
    };
    let sign: f32 = match mark {
        '+' | '＋' => 1.0,
        '-' | '－' => -1.0,
        _ => return 0.0,
    };
    let len = u16::try_from(trimmed.chars().count()).unwrap_or(u16::MAX);
    let magnitude = f32::from(len.min(NARRATIVE_SIM_DRIVES_MAG_SCALE))
        / f32::from(NARRATIVE_SIM_DRIVES_MAG_SCALE);
    (sign * magnitude).clamp(-1.0, 1.0)
}

/// 驱力摘要：真值逐项列出（供洞识记录引用，不做派生分）。
fn drive_line(drive: &Drive) -> String {
    let mut out = String::with_capacity(128);
    let plan_text = if drive.plan.text.trim().is_empty() {
        "无"
    } else {
        drive.plan.text.as_str()
    };
    let _ = write!(
        out,
        "需求(food={:.2} rest={:.2} social={:.2} safety={:.2}) \
         PAD(p={:.2} a={:.2} d={:.2}) 计划[{plan_text}] 进度={:.2} 停滞={}",
        drive.needs.food,
        drive.needs.rest,
        drive.needs.social,
        drive.needs.safety,
        drive.pad.p,
        drive.pad.a,
        drive.pad.d,
        drive.plan.prog,
        drive.plan.stall,
    );
    out
}

#[cfg(test)]
mod trauma_tests {
    use super::{apply_trauma_decay, emotion_contagion, trauma_drive_bias};

    #[test]
    fn trauma_decay_clamps_and_guards_non_finite() {
        assert!((apply_trauma_decay(0.8, 0.25) - 0.6).abs() < 1e-12);
        assert!((apply_trauma_decay(0.5, 0.0) - 0.5).abs() < 1e-12);
        assert!((apply_trauma_decay(0.5, 1.0) - 0.0).abs() < 1e-12);
        assert!((apply_trauma_decay(2.0, -0.5) - 1.0).abs() < 1e-12);
        assert!((apply_trauma_decay(f64::NAN, 0.2) - 0.0).abs() < 1e-12);
        assert!((apply_trauma_decay(0.7, f64::INFINITY) - 0.7).abs() < 1e-12);
    }

    #[test]
    fn emotion_contagion_blends_valid_peers_and_ignores_nan() {
        assert!((emotion_contagion(0.2, &[0.8, 0.8], 0.5) - 0.5).abs() < 1e-12);
        assert!((emotion_contagion(0.2, &[f64::NAN, 1.0], 0.5) - 0.6).abs() < 1e-12);
        assert!((emotion_contagion(0.4, &[f64::NAN, f64::INFINITY], 0.5) - 0.4).abs() < 1e-12);
        assert!((emotion_contagion(0.3, &[], 0.8) - 0.3).abs() < 1e-12);
        assert!((emotion_contagion(f64::NEG_INFINITY, &[1.5], 1.0) - 1.0).abs() < 1e-12);
    }

    #[test]
    fn trauma_drive_bias_is_monotonic_and_bounded() {
        assert!((trauma_drive_bias(0.0) - 0.0).abs() < 1e-12);
        assert!((trauma_drive_bias(0.5) - 0.25).abs() < 1e-12);
        assert!((trauma_drive_bias(1.0) - 1.0).abs() < 1e-12);
        assert!((trauma_drive_bias(f64::NAN) - 0.0).abs() < 1e-12);
        assert!((trauma_drive_bias(5.0) - 1.0).abs() < 1e-12);
        assert!(trauma_drive_bias(0.8) > trauma_drive_bias(0.3));
    }
}
