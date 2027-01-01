//! 驱力层与洞识回合的验收用例。
//!
//! 本片无网络面、无 LLM：全部用例只做纯数值状态推进（brief「drives 测试只做纯数值状态推进」）。
#![expect(
    clippy::unwrap_used,
    reason = "测试允许 unwrap；生产面由 workspace lints 拒绝"
)]

use mind::sim::agent_state::{Key, States};
use mind::sim::drives::{
    Aim, Drive, Emotion, Kind, Needs, Pad, Plan, Verdict, apply_insight, attitude_note,
    attitude_update, disposition_update, plan_tick, self_report_stall, spawn_goals_if_threshold,
    stall_sources_disagree,
};
use support::assert_matches;

/// 七个隐式状态键：§8.5 边界 2 逐字列出的键面（这里逐项写出，不依赖上游是否给 `ALL`）。
const KEYS: [Key; 7] = [
    Key::Drive,
    Key::Anxiety,
    Key::Need,
    Key::Emotion,
    Key::Attitude,
    Key::UnconsciousAcc,
    Key::Slip,
];

/// 一个可推进的驱力：四个供给量都偏低、无计划。
fn drive() -> Drive {
    Drive {
        agent: "甲".to_owned(),
        needs: Needs {
            food: 0.05,
            rest: 0.05,
            social: 0.05,
            safety: 0.05,
        },
        pad: Pad {
            p: -0.2,
            a: 0.4,
            d: 0.1,
        },
        plan: Plan {
            text: String::new(),
            prog: 0.0,
            stall: false,
            steps: Vec::new(),
            since_replan: 0,
            tried: Vec::new(),
        },
    }
}

/// 浮点比较：状态仓按 `ND` 位取整后可能有末位差，判据取 `1e-6` 容差。
fn close(left: f32, right: f32) -> bool {
    (left - right).abs() < 1e-6
}

/// 读 `drives.rs` 源码文本，用于两条结构判据（本 crate 零模块级 `static`、键面是闭集
/// 而不是字符串键）。
fn source() -> &'static str {
    include_str!("../src/sim/drives.rs")
}

/// ① 键面是闭集、写入点只有一个：七个 `Key` 都能经 `States` 往返，源码里没有字符串键与
///    模块级 `static`（`_unconscious_acc` / `_slip` 只作为闭集变体存在，不作为键字面）。
#[test]
fn every_key_has_a_single_write_entry() {
    let mut states = States::default();
    for (idx, key) in KEYS.iter().copied().enumerate() {
        let raw = f32::from(u8::try_from(idx).unwrap()) / 10.0;
        let landed = states.write("甲", key, raw);
        assert_eq!(
            states.read("甲", key),
            Some(landed),
            "键 {key:?} 的写入口与读入口不一致"
        );
    }
    // 缺值容错：另一个角色没有任何键，读回 `None`（不返回默认表）。
    for key in KEYS {
        assert_eq!(states.read("乙", key), None, "缺值必须返回 None：{key:?}");
    }

    let text = source();
    assert!(
        !text
            .lines()
            .any(|line| line.trim_start().starts_with("static ")),
        "本 crate 零模块级 static（§4.0 只读登记表）"
    );
    assert!(!text.contains("static mut"), "禁 static mut");
    for literal in [
        "\"_unconscious_acc\"",
        "\"_slip\"",
        "\"_attitudes\"",
        "\"_plan\"",
    ] {
        assert!(
            !text.contains(literal),
            "键面必须是闭集 Key，不得出现字符串键 {literal}"
        );
    }
}

/// ② 数值写入口钳制生效：越界值落库后被钳到 `0..=1`，并按 `ND` 位取整。
#[test]
fn write_clamps_and_rounds() {
    let mut states = States::default();
    assert!(
        close(states.write("甲", Key::Drive, 5.0), 1.0),
        "越上界钳到 1"
    );
    assert!(
        close(states.write("甲", Key::Drive, -3.0), 0.0),
        "越下界钳到 0"
    );
    // 增量写同样走钳制：0.7 + 0.7 落库为 1.0，不是 1.4。
    assert!(close(states.write("甲", Key::Anxiety, 0.7), 0.7));
    assert!(
        close(states.bump("甲", Key::Anxiety, 0.7), 1.0),
        "增量也钳制"
    );
    // 取整的判据取「同输入两次落库逐位相等」：f32 的 24 位尾数只有约 7 位有效十进制数字，
    // `ND = 10` 是「不损失精度」的上界，因此取整保证的是可复现而不是可读的小数位。
    // 位数取到 `f32` 能区分的最后一位（24 位尾数 ≈ 7 位十进制有效数字）；多写的位数会被
    // 编译器按最近可表示值截断，触发 `clippy::excessive_precision`。
    let first = states.write("甲", Key::Need, 0.123_456_79);
    let second = states.write("甲", Key::Need, 0.123_456_79);
    assert_eq!(first.to_bits(), second.to_bits(), "取整必须可复现");
    assert_eq!(states.read("甲", Key::Need), Some(first));
}

/// ③ 越阈即生成目标，强度取真值（非零）：四类匮乏都生成，供给已满（强度为零）时一个都不生成。
#[test]
fn spawn_goals_only_from_nonzero_strength() {
    let mut d = drive();
    let spawned = spawn_goals_if_threshold(&mut d, 0.5);
    assert_eq!(spawned.len(), Aim::ALL.len(), "四类匮乏都应生成目标");
    assert_eq!(spawned.len(), 4);
    for (goal, kind) in spawned.iter().zip(Aim::ALL.iter().copied()) {
        assert!(!goal.trim().is_empty(), "目标文案不得为空");
        assert_eq!(goal, kind.as_str(), "目标文案即闭集的落盘串（单源）");
        assert!(
            d.plan.steps.iter().any(|step| step == goal),
            "生成的目标必须写进计划步骤表"
        );
    }
    // 强度取真值：生成即泄压，但四类供给仍处匮乏（真值不为零）。
    for supply in [d.needs.food, d.needs.rest, d.needs.social, d.needs.safety] {
        assert!(supply < 1.0, "泄压后供给仍应低于满值");
    }
    // 同一驱力再生成一次：去重（已生成过的前缀不再生成）。
    assert!(spawn_goals_if_threshold(&mut d, 0.5).is_empty());

    // 供给已满 ⇒ 强度为零 ⇒ 即使阈值为 0 也不生成（零强度目标会被当成免费选项）。
    let mut full = drive();
    full.needs = Needs {
        food: 1.0,
        rest: 1.0,
        social: 1.0,
        safety: 1.0,
    };
    assert!(spawn_goals_if_threshold(&mut full, 0.0).is_empty());

    // 阈值高于全部强度 ⇒ 不生成。
    let mut d = drive();
    assert!(spawn_goals_if_threshold(&mut d, 1.0).is_empty());
}

/// 非有限供给或阈值不得生成目标：强度按 0 处理。
#[test]
fn spawn_goals_rejects_non_finite_supply_or_threshold() {
    let mut nan_food = drive();
    nan_food.needs.food = f32::NAN;
    let spawned = spawn_goals_if_threshold(&mut nan_food, 0.5);
    assert!(
        spawned.iter().all(|goal| goal != Aim::Food.as_str()),
        "NaN 供给不得生成对应目标: {spawned:?}"
    );
    assert_eq!(spawned.len(), 3, "其余有限匮乏仍应生成");

    let mut inf_rest = drive();
    inf_rest.needs.rest = f32::NEG_INFINITY;
    let spawned = spawn_goals_if_threshold(&mut inf_rest, 0.5);
    assert!(
        spawned.iter().all(|goal| goal != Aim::Rest.as_str()),
        "非有限供给不得生成对应目标: {spawned:?}"
    );

    let mut d = drive();
    assert!(
        spawn_goals_if_threshold(&mut d, f32::NAN).is_empty(),
        "NaN 阈值不得生成目标"
    );
    assert!(d.plan.steps.is_empty());
}

/// ④ 停滞双源分别记录且可比对：机械通道看 `Plan::stall`，自报通道看模型答复，两通道不合并。
#[test]
fn stall_has_two_sources() {
    let mut plan = Plan {
        text: "寻求联结: 亲密与被理解".to_owned(),
        prog: 0.2,
        stall: false,
        steps: Vec::new(),
        since_replan: 1,
        tried: Vec::new(),
    };

    // 自报为真而机械尚未判停滞：双源不一致。
    assert!(self_report_stall(&plan, true), "自报通道单独取真值");
    assert!(!plan.stall, "自报不得改写机械通道（两源不合并）");
    assert!(stall_sources_disagree(&plan, true));

    // 两源一致（都判停滞 / 都不判）⇒ 无不一致。
    plan.stall = true;
    assert!(!stall_sources_disagree(&plan, true));
    plan.stall = false;
    assert!(!stall_sources_disagree(&plan, false));

    // 机械判停滞而模型自认正常 ⇒ 不一致。
    plan.stall = true;
    assert!(stall_sources_disagree(&plan, false));

    // 没有在推进的计划时，自报无可指对象（记 false），不制造第二条停滞数。
    let idle = Plan {
        text: String::new(),
        ..plan.clone()
    };
    assert!(!self_report_stall(&idle, true));
}

/// 洞识回合：无判定时显式写「无判定」，有判定时折成记录；本函数只产出记录、不写状态。
#[test]
fn apply_insight_folds_verdict_into_record() {
    let d = drive();
    let none = apply_insight("甲", &d, None, 7);
    assert_eq!(none.agent, "甲");
    assert_eq!(none.round_no, 7);
    assert!(
        none.text.contains("无判定"),
        "无判定必须显式写出：{}",
        none.text
    );
    assert!(!none.drive.is_empty(), "记录必须带驱力真值摘要");

    let defeat = Verdict {
        kind: Kind::Defeat,
        superego_violation: true,
    };
    let rec = apply_insight("甲", &d, Some(&defeat), 8);
    assert!(rec.text.contains('败'), "判定态应进记录：{}", rec.text);
    assert!(
        rec.text.contains("触犯超我"),
        "超我违约应进记录：{}",
        rec.text
    );

    let hold = Verdict {
        kind: Kind::Hold,
        superego_violation: false,
    };
    let rec = apply_insight("甲", &d, Some(&hold), 9);
    assert!(rec.text.contains('持'));
    assert!(rec.text.contains("未触犯超我"));
}

/// 态度 / 倾向三件都只经 `States` 落库（写入点仍是那两处），且注记折叠是确定性的。
#[test]
fn attitude_entries_land_on_states() {
    let mut states = States::default();
    attitude_update(&mut states, "甲", 0.25);
    let after_update = states.read("甲", Key::Attitude).unwrap();
    assert!(after_update > 0.0);

    // 注记折叠：同一条注记两次得同一值（确定性），且写入覆盖为折叠值。
    attitude_note(&mut states, "甲", "++++乙");
    let first = states.read("甲", Key::Attitude).unwrap();
    attitude_note(&mut states, "甲", "++++乙");
    assert_eq!(states.read("甲", Key::Attitude), Some(first));
    assert!(first > 0.0);

    attitude_note(&mut states, "甲", "-丙");
    assert_eq!(
        states.read("甲", Key::Attitude),
        Some(0.0),
        "负向注记折叠为负值，经状态仓的钳制收敛到 0（写入点仍只有一处）"
    );

    disposition_update(&mut states, "甲", 0.1);
    assert!(states.read("甲", Key::Attitude).unwrap() > 0.0);
}

/// 计划节拍：只推进防抖计数 `since_replan`（饱和加法），不写 `prog`——`prog` 是
/// `planning::stall_update` 的进展净值，两处各写一次就是两套口径。
#[test]
fn plan_tick_advances_without_overflow() {
    let mut plan = Plan {
        text: "寻求休息: 睡一觉恢复".to_owned(),
        prog: 0.5,
        stall: false,
        steps: vec!["a".to_owned(), "b".to_owned()],
        since_replan: 3,
        tried: Vec::new(),
    };
    plan_tick(&mut plan);
    assert_eq!(plan.since_replan, 4, "每拍推进防抖计数");
    assert!(
        close(plan.prog, 0.5),
        "节拍不写 prog（口径单源在 planning）"
    );

    plan.stall = true;
    plan_tick(&mut plan);
    assert_eq!(plan.since_replan, 5, "停滞与否都推进防抖计数");

    plan.since_replan = u32::MAX;
    plan_tick(&mut plan);
    assert_eq!(plan.since_replan, u32::MAX, "饱和加法不得溢出");
}

/// 情绪闭集：八变体、词面即落盘串、表外串不可构造。
#[test]
fn emotion_is_a_closed_set() {
    assert_eq!(Emotion::ALL.len(), 8);
    assert_eq!(Emotion::ALL.len(), Emotion::WIRE.len());
    for (variant, wire) in Emotion::ALL.iter().zip(Emotion::WIRE.iter().copied()) {
        assert_eq!(variant.as_str(), wire);
        assert_eq!(Emotion::try_from(wire).unwrap(), *variant);
    }
    assert_matches!(
        Emotion::try_from("发怒"),
        Err(_),
        "表外情绪串必须在 TryFrom 期即拒"
    );
}
