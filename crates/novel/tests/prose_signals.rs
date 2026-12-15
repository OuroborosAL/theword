//! `novel::prose_signals` 的公式闸自证：四路公式信号、不可判即 `None`、键面闭合、
//! 升级出口唯一。
//!
//! 全部用例是纯计算：不联网、不读文件、不落盘。

#![expect(clippy::unwrap_used, reason = "测试")]
#![expect(clippy::panic, reason = "断言失败即 panic（含 assert_matches 宏展开）")]

use serde_json::json;
use support::assert_matches;

use novel::prose_signals::{
    Bands, PROSE_SIGNAL_KEYS, Signals, analyze, human_band, needs_llm_pass,
};

/// 四句等长（各 5 字）：句长标准差为 0，CV 恰为 0.0。
const EVEN: &str = "他走进客栈。他走进客栈。他走进客栈。他走进客栈。";

/// 五句长短悬殊（13 / 6 / 13 / 5 / 18 字，均 ≥4 字故都计入样本）：CV 明显 > 0。
const UNEVEN: &str = "他走进客栈，四下里扫了一眼。雨忽然停了。她抬头，望向门外的青石路。夜风忽起。灯影摇晃，他慢慢坐下，把伞靠在桌角。";

/// 浮点近似比较的容差（比对照口径 1e-6 更松一档，仍远窄于任何判据间距）。
const EPS: f32 = 1e-5;

/// 浮点近似相等。
fn close(a: f32, b: f32) -> bool {
    (a - b).abs() <= EPS
}

#[test]
fn burstiness_is_coefficient_of_variation() {
    // 等长句：CV = 0.0（可判，不是不可判）。
    let even = analyze(EVEN, None);
    assert_matches!(even.burstiness_cv, Some(v) if close(v, 0.0));

    // 长短悬殊：CV > 0，且句式越不齐 CV 越大。
    let uneven = analyze(UNEVEN, None);
    let Some(uneven_cv) = uneven.burstiness_cv else {
        panic!("四句不同长应可判：{uneven:?}");
    };
    assert!(uneven_cv > 0.3, "长短悬殊的 CV 应显著大于 0：{uneven_cv}");
    assert!(uneven_cv > 0.0);
}

#[test]
fn repeated_ngrams_counts_kinds() {
    // 同一 8-gram 出现两次 → 记 1 种。
    let once = analyze("一二三四五六七八一二三四五六七八", None);
    assert_matches!(once.repeated_ngrams, Some(v) if close(v, 1.0));

    // 无复读：随机不重复的长句 → 0 种（可判为 0，而不是不可判）。
    let fresh = analyze("甲乙丙丁戊己庚辛壬癸子丑寅卯辰巳午未申酉", None);
    assert_matches!(fresh.repeated_ngrams, Some(v) if close(v, 0.0));

    // 净文本不足 2×8 字 → 不可判。
    let short = analyze("一二三四五六七八九", None);
    assert_matches!(short.repeated_ngrams, None);
}

#[test]
fn dialogue_ratio_counts_dialogue_lines() {
    let text = "「你来了。」\n他点头。\n「坐吧。」\n雨一直下。\n屋外风大。";
    let signals = analyze(text, None);
    // 5 段中 2 段以「 起头 → 0.4。
    assert_matches!(signals.dialogue_ratio, Some(v) if close(v, 0.4));

    // 无段可数（全是空白）→ 不可判。
    assert_matches!(analyze("   \n\n  ", None).dialogue_ratio, None);
}

#[test]
fn punct_tic_rate_counts_ellipsis_and_dash() {
    // 两字文本里恰一个省略号 → 每千字 500。
    let signals = analyze("……", None);
    assert_matches!(signals.punct_tic_rate, Some(v) if close(v, 500.0));

    // 破折号同样计入。
    let dash = analyze("——", None);
    assert_matches!(dash.punct_tic_rate, Some(v) if close(v, 500.0));

    // 空文本不可判。
    assert_matches!(analyze("", None).punct_tic_rate, None);
}

#[test]
fn burstiness_is_none_when_unjudgeable() {
    // 三句（少于判据的四句）→ None，而不是 NaN 或 0。
    let short = analyze("他走进客栈。雨停了。风起云涌。", None);
    assert_matches!(short.burstiness_cv, None);

    // 空文本同样不可判。
    let empty = analyze("", None);
    assert_matches!(empty.burstiness_cv, None);

    // 任何不可判项都不是 NaN：`Option<f32>` 里一旦有值就必须有限。
    for value in [
        short.burstiness_cv,
        short.repeated_ngrams,
        short.dialogue_ratio,
        short.punct_tic_rate,
        short.ai_taste_risk,
    ]
    .into_iter()
    .flatten()
    {
        assert!(value.is_finite(), "信号值必须是有限数，得到 {value}");
        assert!(!value.is_nan());
    }
}

#[test]
fn ai_taste_risk_is_none_when_nothing_is_judgeable() {
    // 空文本：四路信号全不可判 → 综合分也「无从判」，不是 0。
    let signals = analyze("", None);
    assert_matches!(signals.ai_taste_risk, None);
    assert_matches!(
        signals,
        Signals {
            ai_taste_risk: None,
            ..
        }
    );
}

#[test]
fn key_face_equals_signal_keys() {
    // 输出键面 = 结构体序列化后的键集，与 `PROSE_SIGNAL_KEYS` 逐键相等（两侧都排序后比）。
    let value = serde_json::to_value(Signals::default()).unwrap();
    let object = value.as_object().unwrap();
    let mut emitted: Vec<&str> = object.keys().map(String::as_str).collect();
    emitted.sort_unstable();
    let mut expected: Vec<&str> = PROSE_SIGNAL_KEYS.to_vec();
    expected.sort_unstable();
    assert_eq!(
        emitted, expected,
        "输出键面必须与 PROSE_SIGNAL_KEYS 逐键相等"
    );
    assert_eq!(PROSE_SIGNAL_KEYS.len(), 5);
}

#[test]
fn bands_are_optional_and_keyed() {
    let bands = Bands {
        value: json!({
            "burstiness_cv": { "p5": 0.2, "p95": 0.8 },
            "dialogue_ratio": { "p5": 0.1, "p95": 0.5 },
        }),
    };
    let band = human_band(&bands, "burstiness_cv").unwrap();
    assert!(close(band.lo, 0.2) && close(band.hi, 0.8));

    // 缺带 → None（回退固定阈值，不是失败面）。
    assert_matches!(human_band(&bands, "punct_tic_rate"), None);
    // 表外键 → None（带面不得引入 PROSE_SIGNAL_KEYS 之外的键）。
    assert_matches!(human_band(&bands, "cliche_density"), None);
    // 上下界倒置 → 归一为缺带。
    let inverted = Bands {
        value: json!({ "burstiness_cv": { "p5": 0.9, "p95": 0.1 } }),
    };
    assert_matches!(human_band(&inverted, "burstiness_cv"), None);
    // 缺分位点 → 同样按缺带处理。
    let partial = Bands {
        value: json!({ "burstiness_cv": { "p95": 0.8 } }),
    };
    assert_matches!(human_band(&partial, "burstiness_cv"), None);
}

#[test]
fn one_weight_table_serves_both_branches() {
    // 同一份文本、同一张权重表：带覆盖 `burstiness_cv` 时，该行的回退得分（0.25）不再计入，
    // 其余行（对话占比、节奏标点、复读）逐项不变——两套分支是同一张表的两列。
    let without = analyze(EVEN, None).ai_taste_risk.unwrap();
    let bands = Bands {
        value: json!({ "burstiness_cv": { "p5": 0.0, "p95": 1.0 } }),
    };
    let with = analyze(EVEN, Some(&bands)).ai_taste_risk.unwrap();
    assert!(
        close(without - with, 0.25),
        "带内应恰好去掉 0.25 的回退得分：无带 {without} vs 有带 {with}"
    );
    assert!(with < without);
}

#[test]
fn needs_llm_pass_is_the_only_escalation_exit() {
    let hot = Signals {
        burstiness_cv: Some(0.0),
        repeated_ngrams: Some(5.0),
        dialogue_ratio: Some(0.0),
        punct_tic_rate: Some(99.0),
        ai_taste_risk: Some(0.62),
    };
    assert!(needs_llm_pass(&hot, 0.25));
    // 阈值抬到风险之上即不升级。
    assert!(!needs_llm_pass(&hot, 0.65));

    // 只读 `ai_taste_risk`：其余四路再极端，`ai_taste_risk` 为 None 也不升级。
    let loud = Signals {
        ai_taste_risk: None,
        ..hot.clone()
    };
    assert!(!needs_llm_pass(&loud, 0.0), "不可判不等于命中");

    // 反之：其余四路都「正常」，只有 `ai_taste_risk` 高 → 仍升级（不新增键，不看别的键）。
    let quiet = Signals {
        burstiness_cv: Some(1.0),
        repeated_ngrams: Some(0.0),
        dialogue_ratio: Some(0.9),
        punct_tic_rate: Some(0.0),
        ai_taste_risk: Some(0.9),
    };
    assert!(needs_llm_pass(&quiet, 0.25));
}
