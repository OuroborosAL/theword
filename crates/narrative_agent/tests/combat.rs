//! 战斗结算与蒙特卡洛预演的集成测试（`cargo test -p narrative_agent --test combat`）。
//!
//! - 同 seed + 同 script 的 replay 两次结果逐字段相等（摘要 `digest` 相等）；
//! - 不同 seed 的胜率分布不同；
//! - 限额越界 ⇒ `Err(Error::BadLimit { .. })`；参与者为空 ⇒ `Err(Error::NoParticipants)`；
//! - 同 seed + 同 script 的预演两次结果逐字段相等。
//!
//! 随机一律走测试内的 [`Fake`]（自实现 [`Rng`] 的确定性序列）：不引 `rand`、不触网络、不读环境。

#![expect(clippy::unwrap_used, reason = "测试")]
#![expect(clippy::expect_used, reason = "测试")]
#![expect(clippy::panic, reason = "测试")]

use narrative_agent::combat::ROUND_BUDGET;
use narrative_agent::combat_mc::{MAX_SAMPLES, preview};
use narrative_agent::{Encounter, Error, Goal, Limits, Rng, Step};
use support::assert_matches;

/// 确定性假随机源：xorshift 混合的 LCG（只在本测试内存在，不引 `rand`、不碰生产随机源）。
#[derive(Debug)]
struct Fake {
    state: u64,
}

impl Fake {
    /// 以 `seed` 建源：先做一次 LCG 预热，避免相邻种子给出结构相同的头几个字。
    fn new(seed: u64) -> Self {
        let warmed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        Self { state: warmed }
    }
}

impl Rng for Fake {
    fn next_u64(&mut self) -> u64 {
        self.state = self
            .state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let mut mixed = self.state;
        mixed ^= mixed >> 33;
        mixed = mixed.wrapping_mul(0xff51_afd7_ed55_8ccd);
        mixed ^= mixed >> 33;
        mixed
    }

    fn uniform(&mut self, lo: f64, hi: f64) -> f64 {
        // 与 `hi > lo` 逐值等价（含 NaN ⇒ 假），写成方法调用以过
        // `clippy::neg_cmp_op_on_partial_ord`（语义不变）。
        if !hi.gt(&lo) {
            return lo;
        }
        let high = u32::try_from(self.next_u64() >> 32).unwrap_or(0);
        let unit = f64::from(high) / f64::from(u32::MAX);
        lo + (hi - lo) * unit
    }
}

/// 两名参战方。
fn duo() -> Vec<String> {
    vec!["甲".to_string(), "乙".to_string()]
}

/// 一段两人对称出手的脚本（双方步数相同、权重相同）：无论谁先站上风，胜率都由随机决定，
/// 正好让「不同 seed ⇒ 不同胜率分布」这条断言有意义。
fn script() -> Vec<Step> {
    vec![
        Step {
            actor: 0,
            weight: 1.0,
        },
        Step {
            actor: 1,
            weight: 1.0,
        },
        Step {
            actor: 0,
            weight: 1.0,
        },
        Step {
            actor: 1,
            weight: 1.0,
        },
    ]
}

/// 只出分布、不设目标的结局规格。
fn goal() -> Goal {
    Goal {
        winner: None,
        min_share: 0.0,
    }
}

/// 限额：8 局、每局 8 回合（两者都在闸内）。
fn limits(samples: usize, rounds: u32) -> Limits {
    Limits { samples, rounds }
}

#[test]
fn encounter_replay_is_bit_identical() {
    let script = script();

    let mut first_state = Encounter::new(&duo(), &mut Fake::new(11));
    let mut second_state = Encounter::new(&duo(), &mut Fake::new(11));
    assert_eq!(
        first_state.order(),
        second_state.order(),
        "出手序必须同种子同序"
    );

    let mut first_rng = Fake::new(29);
    let mut second_rng = Fake::new(29);
    for step in &script {
        // 逐步比较转移后的阶段：任何一步漂移都当场暴露。
        assert_eq!(
            first_state.strike(step.actor, step.weight, &mut first_rng),
            second_state.strike(step.actor, step.weight, &mut second_rng)
        );
    }

    assert_eq!(
        first_state.digest(),
        second_state.digest(),
        "摘要必须逐位相等"
    );
    assert_eq!(first_state.fighters(), second_state.fighters());
    assert_eq!(first_state.round(), second_state.round());
    assert_eq!(first_state.phase(), second_state.phase());
}

#[test]
fn preview_replay_is_field_identical() {
    let players = duo();
    let script = script();

    let first = preview(
        &players,
        &script,
        &goal(),
        &limits(64, 8),
        &mut Fake::new(7),
    )
    .unwrap();
    let second = preview(
        &players,
        &script,
        &goal(),
        &limits(64, 8),
        &mut Fake::new(7),
    )
    .unwrap();

    assert_eq!(first, second, "同输入 ⇒ 报告逐字段相等");
    assert_eq!(first.digest, second.digest, "摘要 digest 相等");
    assert_eq!(first.samples, 64);
    assert_eq!(first.wins.len(), players.len());
    assert_eq!(first.shares.len(), players.len());
}

#[test]
fn different_seeds_give_different_win_distributions() {
    let players = duo();
    let script = script();

    // 逐对比较：每一对的摘要必不同（摘要覆盖逐局结果序）；胜局计数只要有一对不同即可。
    // 这样既钉住「不同 seed 的胜率分布不同」，又不因某个种子对的两项计数偶然相等而偶发失败。
    let mut any_count_differs = false;
    for (left_seed, right_seed) in [(1u64, 2u64), (3, 4), (5, 6)] {
        let left = preview(
            &players,
            &script,
            &goal(),
            &limits(256, 8),
            &mut Fake::new(left_seed),
        )
        .unwrap();
        let right = preview(
            &players,
            &script,
            &goal(),
            &limits(256, 8),
            &mut Fake::new(right_seed),
        )
        .unwrap();

        assert_ne!(
            left.digest, right.digest,
            "seed {left_seed} 与 {right_seed} 的逐局结果序不应相同"
        );
        any_count_differs |= left.wins != right.wins;
    }
    assert!(any_count_differs, "不同 seed 的胜局计数不应三对全部相等");
}

#[test]
fn bad_limits_are_rejected_field_by_field() {
    let players = duo();
    let script = script();

    // 局数下界越界。
    let too_few = preview(&players, &script, &goal(), &limits(0, 8), &mut Fake::new(3));
    assert_matches!(too_few, Err(Error::BadLimit { field: "samples" }));

    // 局数上界越界。
    let too_many = preview(
        &players,
        &script,
        &goal(),
        &limits(MAX_SAMPLES.saturating_add(1), 8),
        &mut Fake::new(3),
    );
    assert_matches!(too_many, Err(Error::BadLimit { field: "samples" }));

    // 回合数下界越界。
    let no_rounds = preview(&players, &script, &goal(), &limits(8, 0), &mut Fake::new(3));
    assert_matches!(no_rounds, Err(Error::BadLimit { field: "rounds" }));
}

#[test]
fn empty_participants_are_rejected() {
    let outcome = preview(&[], &script(), &goal(), &limits(8, 8), &mut Fake::new(5));
    assert_matches!(outcome, Err(Error::NoParticipants));
}

#[test]
fn goal_met_reads_the_share_of_the_named_winner() {
    let players = duo();
    let script = script();
    let report = preview(
        &players,
        &script,
        &Goal {
            winner: Some(0),
            min_share: 0.0,
        },
        &limits(32, 8),
        &mut Fake::new(13),
    )
    .unwrap();
    // `min_share == 0.0` 的判据是 `share >= 0.0`，胜率恒非负 ⇒ 必成立。
    assert!(report.goal_met, "胜率下界为零时目标必达成");

    // 无目标 ⇒ 恒不达成（不猜一个赢家出来）。
    let open = preview(
        &players,
        &script,
        &goal(),
        &limits(32, 8),
        &mut Fake::new(13),
    )
    .expect("同限额的第二次预演应成功");
    if open.goal_met {
        panic!("无目标时 goal_met 必须为 false，实际为 true");
    }
    assert_eq!(open.samples, 32);
}

#[test]
fn budget_gate_ends_the_encounter() {
    // 空参战方 ⇒ 直接终态，不 panic（`Encounter::new` 无失败出口）。
    let empty = Encounter::new(&[], &mut Fake::new(0));
    assert_eq!(empty.standing(), 0);
    assert_eq!(empty.budget(), ROUND_BUDGET);

    // 正常两人对打：预算闸读数只降不升，且降级路径可记账（走注入的账本）。
    let mut state = Encounter::new(&duo(), &mut Fake::new(4));
    let mut rng = Fake::new(17);
    let before = state.budget();
    state.advance(&mut rng);
    assert_eq!(
        state.fighters().first().expect("两名参战方").name,
        "甲",
        "参战者顺序与输入一致"
    );
    state.advance(&mut rng);
    assert!(state.budget() <= before, "预算闸读数不得回升");
    assert!(state.round() >= 1, "推进后至少过了一回合");
}
