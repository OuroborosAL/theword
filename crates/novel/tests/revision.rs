//! `novel::revision` 的验收：九道闸各有独立用例、三类几何护栏（超长 / 删穿 / 不变）、
//! 回调异常保留原文、指令常量单源。

#![expect(
    clippy::panic,
    reason = "闸 9 的用例要在回调里真抛 panic，断言失败亦 panic"
)]

use novel::revision::{
    Candidate, Error, Mode, Outcome, Policy, REVISION_DIRECTIVE, Result, guarded_revise,
};
use support::assert_matches;

/// 原文：10 个字符（长度护栏的算术都以它为准）。
const ORIGINAL: &str = "甲乙丙丁戊己庚辛壬癸";

/// 通过全部判决闸的候选（长度与保留率都在护栏内、与原文不同）。
fn adopted_candidate() -> Candidate {
    Candidate {
        anchor: Some(String::from("甲乙丙丁戊己庚辛壬改")),
    }
}

/// 默认策略：×1.25 与 90% 删减帽。
fn policy() -> Policy {
    Policy::default()
}

/// 闸结论的可判别标签：`match` 穷尽 ⇒ 新增闸种时本函数编译失败（测试清单第 1 条）。
fn label(gate: &Result) -> &'static str {
    match gate {
        Result::NoAnchor => "gate2-no-anchor",
        Result::Empty => "gate2-empty",
        Result::TooLong { .. } => "gate3-too-long",
        Result::OverRemoved { .. } => "gate4-over-removed",
        Result::Identical => "gate5-identical",
        Result::Failed { .. } => "gate9-failed",
    }
}

/// 闸 1「闭式检测先行」是调用方职责：本层对每次调用恰调一次回调，不重复判、不重试。
#[test]
fn gate1_revise_runs_exactly_once() {
    let calls = core::cell::Cell::new(0_u32);
    let outcome = guarded_revise(
        ORIGINAL,
        |_original| {
            calls.set(calls.get() + 1);
            Ok(adopted_candidate())
        },
        &policy(),
    );
    assert_eq!(
        calls.get(),
        1,
        "回调恰被调用一次（有检测信号才调修订是调用方职责）"
    );
    assert!(outcome.adopted);
}

/// 闸 2（结构化态）：缺锚点键 ⇒ `NoAnchor`，原文照旧。
#[test]
fn gate2_missing_anchor_keeps_original() {
    let outcome = guarded_revise(
        ORIGINAL,
        |_original| Ok(Candidate { anchor: None }),
        &policy(),
    );
    assert_eq!(outcome.gates.len(), 1);
    assert_matches!(&outcome.gates[0], Result::NoAnchor);
    assert_eq!(label(&outcome.gates[0]), "gate2-no-anchor");
    assert!(!outcome.adopted);
    assert_eq!(outcome.text, ORIGINAL);
}

/// 闸 2（文本态）：去首尾空白后正文为空 ⇒ `Empty`。
#[test]
fn gate2_empty_candidate_keeps_original() {
    let outcome = guarded_revise(
        ORIGINAL,
        |_original| {
            Ok(Candidate {
                anchor: Some(String::from("  \n\t ")),
            })
        },
        &policy(),
    );
    assert_matches!(&outcome.gates[0], Result::Empty);
    assert!(!outcome.adopted);
    assert_eq!(outcome.text, ORIGINAL);
}

/// 闸 3：结果长度 > 原文 × 1.25 ⇒ `TooLong { got, cap }`（cap 是向下取整的 12）。
#[test]
fn gate3_too_long_reports_got_and_cap() {
    // 原文 10 字符 × 1.25 = 12.5 ⇒ cap = 12。
    let candidate = "甲乙丙丁戊己庚辛壬癸子丑"; // 12 字符：恰在上限上，不拒
    let at_cap = guarded_revise(
        ORIGINAL,
        |_original| {
            Ok(Candidate {
                anchor: Some(String::from(candidate)),
            })
        },
        &policy(),
    );
    assert!(at_cap.adopted, "12 字符不越 12.5 的护栏");

    let too_long = String::from(candidate) + "寅"; // 13 字符
    let outcome = guarded_revise(
        ORIGINAL,
        move |_original| {
            Ok(Candidate {
                anchor: Some(too_long.clone()),
            })
        },
        &policy(),
    );
    match &outcome.gates[0] {
        Result::TooLong { got, cap } => {
            assert_eq!((*got, *cap), (13, 12), "got/cap 逐字为 13/12");
        }
        other => panic!("应落闸 3，实际 {other:?}"),
    }
    assert_eq!(label(&outcome.gates[0]), "gate3-too-long");
    assert!(!outcome.adopted);
    assert_eq!(outcome.text, ORIGINAL);
}

/// 闸 4：保留率低于 `1 − 删减帽` ⇒ `OverRemoved { got, floor }`。
#[test]
fn gate4_over_removed_reports_got_and_floor() {
    // 二十字的原文配一字的候选：保留率 0.05 明显低于 1 − 0.90。
    let long = String::from("甲乙丙丁戊己庚辛壬癸甲乙丙丁戊己庚辛壬癸");
    let outcome = guarded_revise(
        &long,
        |_original| {
            Ok(Candidate {
                anchor: Some(String::from("甲")),
            })
        },
        &policy(),
    );
    match &outcome.gates[0] {
        Result::OverRemoved { got, floor } => {
            assert!(got < floor, "got {got} 与 floor {floor}");
            assert!((*got - 0.05).abs() < 1e-3, "got {got}");
        }
        other => panic!("应落闸 4，实际 {other:?}"),
    }
    assert!(!outcome.adopted);
    assert_eq!(outcome.text, long);
}

/// 闸 5：结果与原文逐字相同 ⇒ `Identical` 且 `adopted == false`。
#[test]
fn gate5_identical_candidate_is_not_adopted() {
    let outcome = guarded_revise(
        ORIGINAL,
        |original| {
            Ok(Candidate {
                anchor: Some(original.to_string()),
            })
        },
        &policy(),
    );
    assert_matches!(&outcome.gates[0], Result::Identical);
    assert_eq!(label(&outcome.gates[0]), "gate5-identical");
    assert!(!outcome.adopted, "与原文相同不产生版本事件");
    assert_eq!(outcome.text, ORIGINAL);
}

/// 闸 6：采纳 = 一次版本事件 ⇒ `adopted == true` 且 `gates` 为空（无闸拦下）。
#[test]
fn gate6_adoption_is_a_version_event() {
    let outcome = guarded_revise(ORIGINAL, |_original| Ok(adopted_candidate()), &policy());
    assert!(outcome.adopted);
    assert!(
        outcome.gates.is_empty(),
        "未拦下即无闸结论：{:?}",
        outcome.gates
    );
    assert_eq!(outcome.text, "甲乙丙丁戊己庚辛壬改");
}

/// 闸 7：remove 优先于 rewrite ⇒ 指令常量单源，长度指令按 `Mode` 生成。
#[test]
fn gate7_instruction_is_directive_plus_length_mode() {
    let capped = policy();
    let instruction = capped.instruction(1000);
    assert!(instruction.starts_with(REVISION_DIRECTIVE));
    assert!(
        instruction.contains("450-900"),
        "长度区间随 max_new 派生：{instruction}"
    );

    let uncapped = Policy {
        length: Mode::Uncapped,
        ..capped
    };
    let bare = uncapped.instruction(1000);
    assert!(bare.starts_with(REVISION_DIRECTIVE));
    assert!(!bare.contains("[长度]"), "不限长档不带长度指令：{bare}");
    assert_eq!(Mode::Uncapped.instruction(1000), "");
}

/// `REVISION_DIRECTIVE` 是全 crate 唯一的指令常量源（判据：命中恰 1 处定义）。
#[test]
fn gate7_directive_has_a_single_definition() {
    let text = include_str!("../src/revision.rs");
    assert_eq!(
        text.matches("pub const REVISION_DIRECTIVE").count(),
        1,
        "REVISION_DIRECTIVE 的定义点恰一处"
    );
}

/// 闸 8「对照集截止」是调用方职责：本层不读任何对照集，采纳路径不产生额外结论。
#[test]
fn gate8_makes_no_reference_set_decisions() {
    let outcome = guarded_revise(ORIGINAL, |_original| Ok(adopted_candidate()), &policy());
    assert!(outcome.gates.is_empty(), "本层不产对照集结论");
    assert!(outcome.adopted);
}

/// 闸 9：回调抛异常 ⇒ 保留原文、`adopted == false`、不冒泡 panic。
#[test]
fn gate9_panic_keeps_original() {
    let outcome = guarded_revise(
        ORIGINAL,
        |_original| -> core::result::Result<Candidate, novel::error::Error> {
            panic!("模拟修订回调内部的异常")
        },
        &policy(),
    );
    assert!(!outcome.adopted);
    assert_eq!(outcome.text, ORIGINAL);
    assert_matches!(&outcome.gates[0], Result::Failed { .. });
    assert_eq!(label(&outcome.gates[0]), "gate9-failed");
    match &outcome.gates[0] {
        Result::Failed { why } => {
            assert!(
                why.contains("模拟修订回调内部的异常"),
                "why 携带异常说明：{why}"
            );
        }
        other => panic!("应落闸 9，实际 {other:?}"),
    }
}

/// 闸 9 的另一支：回调返回 `Err` ⇒ 同样保留原文，`why` 取错误的显示串。
#[test]
fn gate9_error_keeps_original() {
    let outcome = guarded_revise(
        ORIGINAL,
        |_original| {
            Err(novel::error::Error::Revision(Error::BadCandidate {
                field: "anchor",
            }))
        },
        &policy(),
    );
    assert!(!outcome.adopted);
    assert_eq!(outcome.text, ORIGINAL);
    match &outcome.gates[0] {
        Result::Failed { why } => {
            assert!(why.contains("anchor"), "why 携带字段名：{why}");
        }
        other => panic!("应落闸 9，实际 {other:?}"),
    }
}

/// 护栏常量落在 `Policy` 上，不散落在函数体里：改策略即改判据。
#[test]
fn policy_carries_both_guardrails() {
    assert!((Policy::MAX_RATIO - 1.25).abs() < f32::EPSILON);
    assert!((Policy::REMOVE_CAP - 0.90).abs() < 1e-6);
    assert_eq!(policy().max_ratio, Policy::MAX_RATIO);
    assert_eq!(policy().remove_cap, Policy::REMOVE_CAP);

    // 放宽长度比到 2.0：同一 13 字符候选不再触闸 3。
    let loose = Policy {
        max_ratio: 2.0,
        ..policy()
    };
    let thirteen = String::from("甲乙丙丁戊己庚辛壬癸子丑寅");
    let outcome: Outcome = guarded_revise(
        ORIGINAL,
        move |_original| {
            Ok(Candidate {
                anchor: Some(thirteen.clone()),
            })
        },
        &loose,
    );
    assert!(
        outcome.adopted,
        "放宽护栏后 13 字符通过：{:?}",
        outcome.gates
    );
}

/// 原文为空且候选非空：不判删减帽（分母为 0），长度帽为 0 而候选非空 ⇒ 闸 3。
#[test]
fn empty_original_reports_too_long() {
    let outcome = guarded_revise(
        "",
        |_original| {
            Ok(Candidate {
                anchor: Some(String::from("甲")),
            })
        },
        &policy(),
    );
    match &outcome.gates[0] {
        Result::TooLong { got, cap } => assert_eq!((*got, *cap), (1, 0), "got/cap 逐字为 1/0"),
        other => panic!("应落闸 3，实际 {other:?}"),
    }
    assert!(!outcome.adopted);
    assert_eq!(outcome.text, "");
}
