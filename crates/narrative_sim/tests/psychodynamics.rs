//! 精神分析深化的验收用例。
//!
//! 本片无网络面：随机源是本文件内本地的 [`Fake`]（实现 `narrative_agent::combat::Rng`，
//! 返回固定的取样序列），不引 `rand`、不连网。
#![expect(
    clippy::unwrap_used,
    reason = "测试允许 unwrap；生产面由 workspace lints 拒绝"
)]

use narrative_agent::combat::Rng;
use narrative_sim::agent_state::{Key, States};
use narrative_sim::psychodynamics::{
    Style, attachment_style, attachment_tendency, parapraxis_check, repetition_check,
    resistance_gate, store_unconscious, transference_projection,
};
use support::assert_matches;

/// 确定性随机源：`uniform` 按固定序列取值，序列耗尽后返回 `lo`（`next_u64` 亦按固定序列）。
struct Fake {
    /// `next_u64` 的固定序列（耗尽后恒为末项）。
    words: Vec<u64>,
    /// `uniform` 的固定序列（耗尽后返回 `lo`）。
    samples: Vec<f64>,
    /// 已被消费的取样数（用于断言取样次数恰好一次）。
    used: usize,
}

impl Fake {
    /// 取样序列为 `samples`、`next_u64` 序列为 `words` 的随机源。
    fn new(samples: Vec<f64>, words: Vec<u64>) -> Self {
        Self {
            words,
            samples,
            used: 0,
        }
    }

    /// 只给 `uniform` 取样序列（`next_u64` 取同一序列的位模式）。
    fn sampled(samples: &[f64]) -> Self {
        let words = samples.iter().map(|x| x.to_bits()).collect();
        Self::new(samples.to_vec(), words)
    }
}

impl Rng for Fake {
    fn next_u64(&mut self) -> u64 {
        let idx = self.used.min(self.words.len().saturating_sub(1));
        self.words.get(idx).copied().unwrap_or(0)
    }

    fn uniform(&mut self, lo: f64, _hi: f64) -> f64 {
        let idx = self.used.min(self.samples.len().saturating_sub(1));
        self.used += 1;
        self.samples.get(idx).copied().unwrap_or(lo)
    }
}

/// 浮点比较：状态仓按 `ND` 位取整后可能有末位差，判据取 `1e-6` 容差。
fn close(left: f32, right: f32) -> bool {
    (left - right).abs() < 1e-6
}

/// 带蓄积的角色状态仓：只经 `States::write` 落库（唯一写入口）。
fn states_with_acc(acc: f32) -> States {
    let mut states = States::default();
    states.write("甲", Key::UnconsciousAcc, acc);
    states
}

/// 三补强机制各有分支命中：移情投射两态、强迫性重复两种历史、阻抗闸命中与不命中。
#[test]
fn three_mechanisms_hit_their_branches() {
    // 移情投射：目标与模式都给出 / 都为空（占位口径），两态都产出非空陈述且各不相同。
    let given = transference_projection("乙", "父亲式的严厉");
    let blank = transference_projection("  ", "");
    assert!(given.contains('乙') && given.contains("严厉"), "{given}");
    assert!(blank.contains("未给出"), "{blank}");
    assert_ne!(given, blank);
    assert_eq!(
        given,
        transference_projection("乙", "父亲式的严厉"),
        "同参两次必须逐字相同"
    );

    // 强迫性重复：历史里没有相邻重复对 ⇒ 不成立；有重复对且当前落在模式内 ⇒ 成立。
    let flat = vec![
        "沉默".to_owned(),
        "解释".to_owned(),
        "沉默".to_owned(),
        "让步".to_owned(),
    ];
    assert!(!repetition_check(&flat, "让步"), "无相邻重复对即无重复模式");
    let looped = vec![
        "退让".to_owned(),
        "退让".to_owned(),
        "发火".to_owned(),
        "退让".to_owned(),
    ];
    assert!(repetition_check(&looped, "退让"), "落在既有重复模式内");
    assert!(!repetition_check(&looped, "离开"), "不在模式内");
    assert!(!repetition_check(&looped, "  "), "空行为不构成重复");
    assert!(repetition_check(&looped, " 退让 "), "首尾空白不影响判定");

    // 阻抗闸：取样 0.10 < 0.25 ⇒ 挡下（命中）；取样 0.90 ≥ 0.25 ⇒ 放行（不命中）。
    let mut hit = Fake::sampled(&[0.10, 0.90]);
    assert!(resistance_gate(0.25, &mut hit));
    assert!(
        !resistance_gate(0.25, &mut hit),
        "同一次取样序列的第二项不命中"
    );
    // 概率 0 恒放行、概率 1 恒挡下（钳制后仍是闭区间端点）。
    let mut zero = Fake::sampled(&[0.0]);
    assert!(!resistance_gate(0.0, &mut zero));
    let mut one = Fake::sampled(&[0.999]);
    assert!(resistance_gate(1.0, &mut one), "钳制后概率 1 恒挡下");
    // 越界概率按 0..=1 钳制：-5 等价于 0（放行）。
    let mut under = Fake::sampled(&[0.0]);
    assert!(!resistance_gate(-5.0, &mut under));
}

/// `_unconscious_acc` / `_slip` 落在 `agent_state` 字段上：读的是 `Key` 闭集，不是状态袋字面。
#[test]
fn slip_and_accumulation_live_on_agent_state() {
    let mut states = states_with_acc(0.4);
    assert!(
        parapraxis_check(&mut states, "甲", "提到那把伞"),
        "高蓄积触发口误"
    );
    assert!(
        close(states.read("甲", Key::Slip).unwrap(), 0.4),
        "口误落在 Key::Slip 上"
    );
    assert!(
        close(states.read("甲", Key::UnconsciousAcc).unwrap(), 0.0),
        "口误消费蓄积（同一状态仓的另一个键）"
    );

    // 蓄积不足：不成立，且不写 `Key::Slip`。
    let mut thin = states_with_acc(0.1);
    assert!(!parapraxis_check(&mut thin, "甲", "提到那把伞"));
    assert_eq!(thin.read("甲", Key::Slip), None, "未触发时不写口误键");

    // 探针为空：即使蓄积够也不成立。
    let mut full = states_with_acc(0.9);
    assert!(!parapraxis_check(&mut full, "甲", "   "));
    assert_eq!(full.read("甲", Key::Slip), None);

    // 从未蓄积的角色：读不到值即跳过（let-else 早退），不写任何键。
    let mut empty = States::default();
    assert!(!parapraxis_check(&mut empty, "乙", "提到那把伞"));
    assert_eq!(empty.read("乙", Key::Slip), None);

    // 蓄积写入口：经 `States::bump` 累加，负量与 NaN 不倒扣、不污染。
    let mut acc = States::default();
    store_unconscious(&mut acc, "丙", 0.3);
    store_unconscious(&mut acc, "丙", 0.2);
    assert!(close(acc.read("丙", Key::UnconsciousAcc).unwrap(), 0.5));
    store_unconscious(&mut acc, "丙", -1.0);
    assert!(
        close(acc.read("丙", Key::UnconsciousAcc).unwrap(), 0.5),
        "负量不倒扣"
    );
    store_unconscious(&mut acc, "丙", f32::NAN);
    assert!(
        close(acc.read("丙", Key::UnconsciousAcc).unwrap(), 0.5),
        "NaN 不入库"
    );
}

/// 依恋风格三变体可构造，且两件依恋判据同参两次同结果。
#[test]
fn attachment_styles_are_all_constructible() {
    let secure = vec![
        "+靠近".to_owned(),
        "+坦白".to_owned(),
        "+求助".to_owned(),
        "-争执".to_owned(),
    ];
    let avoidant = vec![
        "-回避".to_owned(),
        "-推开".to_owned(),
        "-冷处理".to_owned(),
        "+一次靠近".to_owned(),
    ];
    let anxious = vec![
        "+靠近".to_owned(),
        "-推开".to_owned(),
        "+示好".to_owned(),
        "-失联".to_owned(),
    ];

    assert_matches!(attachment_style(&secure), Style::Secure);
    assert_matches!(attachment_style(&avoidant), Style::Avoidant);
    assert_matches!(attachment_style(&anxious), Style::Anxious);

    // 三个变体各自由上表构造出来（闭集 `ALL` 的长度与可构造性同时成立）。
    assert_eq!(Style::ALL.len(), 3);
    assert_eq!(Style::WIRE.len(), Style::ALL.len());
    for (variant, wire) in Style::ALL.iter().zip(Style::WIRE.iter().copied()) {
        assert_eq!(variant.as_str(), wire);
        assert_eq!(Style::try_from(wire).unwrap(), *variant);
    }
    assert_matches!(Style::try_from("混乱"), Err(_), "表外风格串不可构造");

    // 空关系表：无证据即不回避（Secure）、安全基底为 0。
    let none: Vec<String> = Vec::new();
    assert_matches!(attachment_style(&none), Style::Secure);
    assert_eq!(attachment_tendency(&none), 0.0);

    // 确定性：同参两次逐位相同。
    for relation in [&secure, &avoidant, &anxious] {
        assert_eq!(
            attachment_style(relation),
            attachment_style(relation),
            "同参两次必须同结果"
        );
        assert_eq!(
            attachment_tendency(relation).to_bits(),
            attachment_tendency(relation).to_bits(),
            "倾向值也必须逐位可复现"
        );
        let tendency = attachment_tendency(relation);
        assert!(
            (0.0..=1.0).contains(&tendency),
            "倾向必须落在 0..=1，实际 {tendency}"
        );
    }

    // 正向为多的关系表，安全基底高于负向为多的同形表。
    let positive = vec!["+信任".to_owned(), "+依赖".to_owned()];
    let negative = vec!["-猜疑".to_owned(), "-疏远".to_owned()];
    assert!(attachment_tendency(&positive) > attachment_tendency(&negative));
}
