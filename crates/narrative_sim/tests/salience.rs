//! 显著度策略接线与 `is_major` 派生的验收用例。
//!
//! 断言面：① `select_camera` 同输入两次同结果；② 候选 ≤ 16 全取、> 16 时 `Best` 取显著度前
//! 16、`First` 取时序前 16，且两种策略的输出**恒为时序序**；③ `emphasis_cast` 取显著度前 3
//! 且这些人在 `direct` 的产出里 `tag == Tag::MainShot`；④ `derive_is_major` 的四条分支；
//! ⑤ 显著度单调链；⑥ 事件侧策略只有两变体（`Lru` 在类型层不可写出，见
//! [`eventside_has_exactly_two_variants`]）。
//!
//! 本片零 LLM 零 IO：全部输入是本地字面量，无网络、无文件。
#![expect(clippy::unwrap_used, reason = "测试")]

use kernel_schema::consts::Axis;
use kernel_schema::port::{Ctx, Kind as PortKind, Loud, Sink};
// 定义点在 `kernel_schema::tuning`（单源名 `CAMERA_CAP`，值 `16`）；本文件只 `use`。
use kernel_schema::tuning::CAMERA_CAP;
use narrative_sim::director::{
    Beat, Cast, Config, Kind, MAJOR_FLOOR, Policy, Tag, Verdict, Voted, aggregate_cast,
    derive_is_major, emphasis_cast, salience_base,
};
use narrative_sim::draftkit::{Candidate, select_camera};
use support::assert_matches;

/// 本地 sink：本片只断言投影结果，不查账（只为满足 `direct` 的形参面）。
#[derive(Debug, Default)]
struct Quiet {
    /// 降级次数（只为让账本可观测，不被断言）。
    hits: u64,
}

impl Sink for Quiet {
    fn degrade(&mut self, _kind: PortKind, _ctx: Ctx<'_>, _note: &str) {
        self.hits = self.hits.saturating_add(1);
    }

    fn drop_item(&mut self, _kind: PortKind, _ctx: Ctx<'_>, _note: &str) {
        self.hits = self.hits.saturating_add(1);
    }

    fn tick(&mut self, _kind: PortKind, _n: u64) {}

    fn fail(&mut self, kind: PortKind, _ctx: Ctx<'_>, note: &str) -> Loud {
        Loud {
            kind,
            note: String::from(note),
        }
    }
}

/// 构造一条事件行：其余字段取固定值，测试只关心显著度与回合。
fn beat(eid: i64, kind: Axis, who: &str, turn: u32, salience: f32) -> Beat {
    Beat {
        eid,
        kind,
        salience,
        rank: 0,
        who: who.to_string(),
        r#where: "堂屋".to_string(),
        turn,
        hour: Some(8.0),
        text: format!("e{eid}"),
        cause_eid: None,
        is_major: salience >= MAJOR_FLOOR,
        death: kind == Axis::Death,
        tag: Tag::Narration,
    }
}

/// 候选序列：显著度按 `idx` 递增，回合按 `idx` 递增（两者同序 ⇒ `Best` 与 `First` 会给出
/// 同一组下标，故该夹具只用于「全取 / 上限」类断言）。
fn aligned_candidates(n: usize) -> Vec<Candidate> {
    (0..n)
        .map(|idx| Candidate {
            salience: f32::from(u16::try_from(idx).unwrap_or(0)) / 100.0,
            turn: u32::try_from(idx).unwrap_or(0),
        })
        .collect()
}

/// 候选序列：显著度按时序**倒序**（`Best` 与 `First` 因此给出不同集合）。
fn reversed_candidates(n: usize) -> Vec<Candidate> {
    (0..n)
        .map(|idx| Candidate {
            salience: f32::from(u16::try_from(n - idx).unwrap_or(0)) / 100.0,
            turn: u32::try_from(idx).unwrap_or(0),
        })
        .collect()
}

#[test]
fn select_camera_is_deterministic() {
    let candidates = reversed_candidates(40);
    let first = select_camera(&candidates, Policy::Best);
    let second = select_camera(&candidates, Policy::Best);
    assert_eq!(first, second, "同输入两次 select_camera 必须同结果");
    assert_eq!(first.len(), CAMERA_CAP);
}

#[test]
fn select_camera_takes_everything_under_cap() {
    let candidates = aligned_candidates(CAMERA_CAP);
    assert_eq!(
        select_camera(&candidates, Policy::First),
        (0..CAMERA_CAP).collect::<Vec<_>>()
    );
    assert_eq!(
        select_camera(&candidates, Policy::Best),
        (0..CAMERA_CAP).collect::<Vec<_>>()
    );
}

#[test]
fn select_camera_best_takes_top_salience_in_time_order() {
    let candidates = reversed_candidates(20);
    let picked = select_camera(&candidates, Policy::Best);
    // 显著度倒序 ⇒ 前 16 名恰是下标 0..16。
    assert_eq!(picked, (0..CAMERA_CAP).collect::<Vec<_>>());
    assert!(picked.is_sorted(), "输出恒为时序序");
}

#[test]
fn select_camera_first_takes_earliest_in_time_order() {
    // 显著度与回合**反序**：`Best` 会跳过时序靠后而显著度高的条目，`First` 不会。
    let mut candidates = reversed_candidates(20);
    candidates[19].salience = 1.00;
    let first = select_camera(&candidates, Policy::First);
    assert_eq!(first, (0..CAMERA_CAP).collect::<Vec<_>>());
    assert!(first.is_sorted(), "输出恒为时序序");

    let best = select_camera(&candidates, Policy::Best);
    assert_eq!(best.len(), CAMERA_CAP);
    assert!(best.contains(&19), "Best 取显著度前 16，含最显著者");
    assert!(best.is_sorted(), "输出恒为时序序");
}

#[test]
fn emphasis_cast_takes_top_three_by_salience() {
    let selected = vec![
        beat(1, Axis::Act, "甲", 0, 0.20),
        beat(2, Axis::Finding, "乙", 1, 0.65),
        beat(3, Axis::Remove, "丙", 2, 0.85),
        beat(4, Axis::Act, "丁", 3, 0.20),
        beat(5, Axis::Death, "戊", 4, 1.00),
    ];
    let entries = emphasis_cast(&selected, Policy::Best);
    assert_eq!(entries.len(), 3);
    let names: Vec<&str> = entries.iter().map(|entry| entry.who.as_str()).collect();
    assert_eq!(names, vec!["戊", "丙", "乙"]);
    assert_eq!(entries[0].salience, 1.00);
}

#[test]
fn emphasis_cast_marks_main_shot_in_direct() {
    let events: Vec<Beat> = (0..4)
        .map(|idx| {
            let idx32 = u32::try_from(idx).unwrap_or(0);
            beat(
                i64::from(idx32),
                Axis::Act,
                &format!("角色{idx}"),
                idx32,
                0.20 * f32::from(u16::try_from(idx + 1).unwrap_or(1)),
            )
        })
        .collect();
    let cfg = Config::with_defaults(Policy::Best, Cast::Best);
    let mut sink = Quiet::default();
    let cut = narrative_sim::director::direct(&events, &cfg, &mut sink).unwrap();
    let window = &cut.windows[0];
    assert_eq!(window.cast_emphasis.len(), 3, "四名角色取显著度前 3");
    for entry in &window.cast_emphasis {
        let tagged: Vec<&Beat> = window
            .events
            .iter()
            .filter(|row| row.who == entry.who)
            .collect();
        assert!(!tagged.is_empty());
        for row in tagged {
            assert_eq!(row.tag, Tag::MainShot, "强调者的标签恒为 MainShot");
        }
    }
}

#[test]
fn aggregate_cast_rotates_three_names() {
    // 三名角色各自在 `Best` / `First` / `Lru` 下排第一：这样三策略的差异在一个夹具里可见。
    let events: Vec<Beat> = vec![
        beat(1, Axis::Act, "甲", 0, 0.30),
        beat(2, Axis::Act, "乙", 1, 0.20),
        beat(3, Axis::Act, "丙", 2, 0.40),
        beat(4, Axis::Act, "甲", 3, 0.20),
    ];
    let best = aggregate_cast(&events, Cast::Best);
    assert_eq!(best[0].who, "丙", "Best 取显著度最高者");
    assert_eq!(best[0].salience, 0.40);
    assert_eq!(best.len(), 3);

    let first = aggregate_cast(&events, Cast::First);
    assert_eq!(first[0].who, "甲", "First 取首次出现最早者");

    let lru = aggregate_cast(&events, Cast::Lru);
    assert_eq!(lru[0].who, "乙", "Lru 取最后一次出现最早者（最久未上镜）");

    // 三名都在名册上，只是次序不同。
    for entries in [&best, &first, &lru] {
        let mut names: Vec<&str> = entries.iter().map(|entry| entry.who.as_str()).collect();
        names.sort_unstable();
        assert_eq!(names, vec!["丙", "乙", "甲"]);
    }
}

#[test]
fn derive_is_major_follows_verdict_and_state() {
    let defeat = Verdict {
        kind: Kind::Defeat,
        superego_violation: false,
    };
    let hold_clean = Verdict {
        kind: Kind::Hold,
        superego_violation: false,
    };
    let hold_violation = Verdict {
        kind: Kind::Hold,
        superego_violation: true,
    };

    assert!(derive_is_major(Some(&defeat), Voted::Ok), "判「败」即重大");
    assert!(
        derive_is_major(Some(&hold_violation), Voted::Ok),
        "越超我即重大"
    );
    assert!(!derive_is_major(Some(&hold_clean), Voted::Ok));
    assert!(!derive_is_major(None, Voted::Ok));
    assert!(
        !derive_is_major(Some(&defeat), Voted::NoJudgement),
        "判定缺席时 is_major 不得冒充"
    );
    assert!(!derive_is_major(None, Voted::NoJudgement));
}

#[test]
fn salience_chain_is_monotone() {
    // §8.3 规则 3 的单调链：Death > Remove > major_any(≥ MAJOR_FLOOR) > Finding > Ledger
    // > Speech > Act。`major_any` 的取值由 `direct` 的公式给出（此处用常量下界直接比）。
    assert!(salience_base(Axis::Death) > salience_base(Axis::Remove));
    assert!(salience_base(Axis::Remove) > MAJOR_FLOOR);
    assert!(MAJOR_FLOOR > salience_base(Axis::Finding));
    assert!(salience_base(Axis::Finding) > salience_base(Axis::Ledger));
    assert!(salience_base(Axis::Ledger) > salience_base(Axis::Speech));
    assert!(salience_base(Axis::Speech) > salience_base(Axis::Act));
}

#[test]
fn salience_is_clamped_into_unit_interval() {
    let events = vec![
        beat(1, Axis::Death, "甲", 0, 1.00),
        beat(2, Axis::Act, "乙", 0, 9.00),
    ];
    let cfg = Config::with_defaults(Policy::First, Cast::First);
    let mut sink = Quiet::default();
    let cut = narrative_sim::director::direct(&events, &cfg, &mut sink).unwrap();
    for row in &cut.windows[0].events {
        assert!(
            (0.0..=1.0).contains(&row.salience),
            "显著度一律 clamp 到 0..=1"
        );
    }
}

/// 事件侧策略恰两变体：穷尽 `match` 只有两臂、无通配臂——若有人给 `Policy` 加上 `Lru`，
/// 本函数编译即红（这就是「事件侧传 `Policy::Lru` 在编译期被拒」的判据）。
#[test]
fn eventside_has_exactly_two_variants() {
    fn label(policy: Policy) -> &'static str {
        match policy {
            Policy::First => "first",
            Policy::Best => "best",
        }
    }
    assert_eq!(label(Policy::First), "first");
    assert_eq!(label(Policy::Best), "best");
    assert_eq!(Policy::ALL.len(), 2, "事件侧闭集只有两个变体");
    assert_matches!(Policy::try_from("best"), Ok(Policy::Best));
    assert!(Policy::try_from("lru").is_err(), "Lru 不是事件侧变体");
}
