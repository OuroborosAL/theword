//! `novel::stylechain` 的闭环自证：抽取 → 编译 → 检测三步闭合、源书自身特征落在剖面内、
//! 比率类越界判 warning、仅 `ai_taste_risk` 判 error。
//!
//! 全部用例是纯计算：不联网、不读文件、不落盘（剖面不落盘本身是源码级判据，见本片报告）。

#![expect(clippy::unwrap_used, reason = "测试")]
#![expect(clippy::panic, reason = "断言失败即 panic（含 assert_matches 宏展开）")]

use core::fmt::Write as _;

use support::assert_matches;

use novel::stylechain::{Kind, Profile, Range, compile_profile, detect, extract};
use novel::writers_room::Severity;

/// 浮点近似比较的容差。
const EPS: f32 = 1e-5;

/// 浮点近似相等。
fn close(a: f32, b: f32) -> bool {
    (a - b).abs() <= EPS
}

/// 源书样本：长短悬殊的叙述句，无对话、无省略号 / 破折号、无复读（> 200 字）。
///
/// 逐句长度取 3 / 5 / 9 / 22 / 27 / 14 / 8 / 19 / 6 / 25 / 11 / 17 字，故 burstiness CV
/// 明显高于回退阈值 0.15；句句不同，故复读 n-gram 为 0。
fn source() -> String {
    let lines = [
        "雨落在青石板上。",
        "他推门进来。",
        "灯影一晃，墙上的人影便歪了。",
        "柜台后的掌柜抬眼看了看他，又低头去拨算盘，木珠碰撞的声响细碎而连续。",
        "他把伞靠在门边，抖了抖袖口的雨水，慢慢走到靠窗的位子坐下，目光越过窗棂投向街面。",
        "街对面卖糖人的老者正在收摊。",
        "风从门缝里钻进来。",
        "远处更夫的梆子敲过三响，声音被雨幕滤得发闷，像是从水底浮上来的。",
        "她始终没有说话。",
        "茶汤渐渐凉了，浮在面上的那层油花凝成一小片一小片的暗色斑块，映着灯，看不出原来颜色。",
        "窗外有人跑过。",
        "而后一切都安静下来，只剩下雨点敲打瓦檐的节奏，一下一下，密得几乎没有间隙。",
    ];
    let mut out = String::with_capacity(320);
    for line in lines {
        let _ = writeln!(out, "{line}");
    }
    out
}

/// 对话占比偏高的稿件：多数段以「 起头（> 200 字）。
///
/// 每段都在 20 字以上：短段会被 `extract` 的 `SENT_MIN`/`PARA_MIN` 过滤掉，
/// 段落数不足 200 字就整份拒收（`extract` 的样本量闸）。
fn talky() -> String {
    let lines = [
        "「你来得倒早，外头的雨看样子一时半会儿停不了。」",
        "「路上没耽搁，只是巷口的积水漫过脚踝，走起来费劲。」",
        "「雨这么大，伞倒是没带？我记得你出门总是带着的。」",
        "「带了，落在门外了，靠在门边那根柱子上，走的时候再拿。」",
        "「坐吧，茶还热着，先暖暖手，这一路冻得够呛吧。」",
        "「多谢，确实冻得不轻，手指头到现在还僵着，握不拢。」",
        "「听说北边的事了吗？昨儿夜里过来的客商说了几句。」",
        "「听了一耳朵，说得含糊，前后对不上，多半是添了油。」",
        "「那你信几分？这种话传来传去，总是越传越离谱的。」",
        "「一分也不信，我只信自己亲眼看见的，别的一概不动。」",
        "「也是，这种年月，信什么都比信人话强些，人心隔肚皮。」",
        "「话不能这么说，总还是有几个能交底的人的，别一竿子。」",
        "「那该怎么说？你倒是教教我，我这些年就没学会。」",
        "「不必我教，你心里早有数，只是不愿意说出口罢了。」",
    ];
    let mut out = String::with_capacity(400);
    for line in lines {
        let _ = writeln!(out, "{line}");
    }
    out
}

/// 复读严重的稿件：同一句话反复出现（句长完全均匀、n-gram 大量复用，> 200 字）。
fn monotone() -> String {
    let mut out = String::with_capacity(320);
    for _ in 0..16 {
        let _ = writeln!(out, "夜色沉沉，他站在廊下看雨落不停。");
    }
    out
}

#[test]
fn extract_rejects_short_sample() {
    // 少于 200 字即拒（抽取空转没有意义）；错误走 crate 的 `Error`。
    assert_matches!(
        extract("太短的一段文字，不足以抽取文风特征。", 200),
        Err(novel::error::Error::Io(_))
    );
}

#[test]
fn extract_reports_all_stat_fields() {
    let stats = extract(&source(), 200_000).unwrap();
    assert!(stats.sent_len_median > 0.0, "句长中位须为正：{stats:?}");
    assert!(
        stats.sent_len_p90 >= stats.sent_len_median,
        "P90 不低于中位：{stats:?}"
    );
    assert!(stats.para_len_median > 0.0);
    assert_matches!(stats.dialogue_ratio, v if close(v, 0.0));
    assert_matches!(stats.ellipsis_per_k, v if close(v, 0.0));
    assert_matches!(stats.dash_per_k, v if close(v, 0.0));
    assert_matches!(stats.burstiness_cv, Some(v) if v > 0.15);
    assert_matches!(stats.repeated_ngrams, Some(v) if close(v, 0.0));
    assert_matches!(stats.ai_taste_risk, Some(_));

    // 样本上限按字截断：只取 220 字仍应成功，取 100 字则拒。
    assert!(extract(&source(), 220).is_ok());
    assert!(extract(&source(), 100).is_err());
}

#[test]
fn three_steps_close_and_source_fits_its_own_profile() {
    // 步 1 → 步 2 → 步 3 三步闭合：源书对照自己的剖面，逐项落在带内且正中靶心，
    // 故不出任何意见（`05-涌现叙事与小说构造.md:437` 的构造器不变量）。
    let stats = extract(&source(), 200_000).unwrap();
    let profile = compile_profile(&stats);
    assert!(!profile.metrics.is_empty(), "剖面不得为空");
    let opinions = detect(&source(), &profile);
    assert!(
        opinions.is_empty(),
        "源书自身特征必落在剖面内，不应出走样意见：{opinions:?}"
    );

    // 每个 `target` 都夹在 `[lo, hi]` 内（同一不变量的直接断言）。
    for (key, kind, range) in &profile.metrics {
        assert!(
            range.lo <= range.target && range.target <= range.hi,
            "{key}（{kind:?}）的 target 越出 [{}, {}]：{range:?}",
            range.lo,
            range.hi
        );
    }
}

#[test]
fn profile_groups_ranges_by_kind() {
    let stats = extract(&source(), 200_000).unwrap();
    let profile = compile_profile(&stats);
    for (key, kind, range) in &profile.metrics {
        match kind {
            Kind::Median => {
                assert_ne!(key.as_str(), "dialogue_ratio");
                assert_matches!(*range, r if close(r.lo, r.target * 0.6));
                assert_matches!(*range, r if close(r.hi, r.target * 1.6));
            }
            Kind::Ratio => {
                assert_eq!(key, "dialogue_ratio");
                // 比率类区间按 `[0, 1.5x]`：下界恒为 0，上界不超过 1。
                assert_matches!(*range, r if close(r.lo, 0.0));
                assert!(range.hi <= 1.0 + EPS, "比率类上界不超过 1：{range:?}");
            }
            Kind::Rate => {
                assert_matches!(*range, r if close(r.lo, 0.0));
            }
        }
    }
}

#[test]
fn ratio_out_of_band_is_warning() {
    // 剖面取自几乎无对话的源书（对话占比 0 → 比率类区间 [0, 0.3]）；
    // 对话为主体的稿件越过 `hi` → 判 warning，绝不是 error。
    let profile = compile_profile(&extract(&source(), 200_000).unwrap());
    let opinions = detect(&talky(), &profile);
    let talky_opinion = opinions
        .iter()
        .find(|o| o.key == "dialogue_ratio")
        .unwrap_or_else(|| panic!("对话占比越界应出走样意见：{opinions:?}"));
    assert_matches!(talky_opinion.severity, Severity::Warn);
    assert!(talky_opinion.issue.contains("dialogue_ratio"));
}

#[test]
fn only_ai_taste_risk_can_be_error() {
    // 复读严重的稿件把 `ai_taste_risk` 顶出剖面 → 该键判 error。
    let profile = compile_profile(&extract(&source(), 200_000).unwrap());
    let opinions = detect(&monotone(), &profile);
    let errors: Vec<&novel::stylechain::Opinion> = opinions
        .iter()
        .filter(|o| matches!(o.severity, Severity::Error))
        .collect();
    assert!(
        errors.iter().any(|o| o.key == "ai_taste_risk"),
        "ai_taste_risk 带外应判 error：{opinions:?}"
    );

    // 反向：除 `ai_taste_risk` 外，任何键都不判 error（规格的「仅」字）。
    for opinion in &opinions {
        if matches!(opinion.severity, Severity::Error) {
            assert_eq!(
                opinion.key, "ai_taste_risk",
                "只有 ai_taste_risk 允许判 error：{opinion:?}"
            );
        }
        // 其余带外一律 warning / info，不存在别的档位。
        assert_matches!(
            opinion.severity,
            Severity::Error | Severity::Warn | Severity::Info
        );
    }
}

#[test]
fn short_prose_and_empty_profile_yield_no_opinion() {
    let profile = compile_profile(&extract(&source(), 200_000).unwrap());
    // 短稿不测：风格对照需要样本量。
    assert!(detect("太短。", &profile).is_empty());
    // 空剖面不测。
    let empty = Profile {
        metrics: Vec::new(),
    };
    assert!(detect(&monotone(), &empty).is_empty());
    // 手搭剖面：把 dialogue_ratio 的 `hi` 压到 0，任何非零对话占比都越界。
    let tight = Profile {
        metrics: vec![(
            String::from("dialogue_ratio"),
            Kind::Ratio,
            Range {
                lo: 0.0,
                hi: 0.0,
                target: 0.0,
            },
        )],
    };
    assert_matches!(
        detect(&talky(), &tight).as_slice(),
        [only] if matches!(only.severity, Severity::Warn)
    );
}
