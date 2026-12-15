//! 引语归属规则路的测试：闭集面、纯函数面（确定性、零 LLM）与各条归属路。

use std::sync::atomic::{AtomicUsize, Ordering};

use kernel_schema::chat_json::Reply;
use kernel_schema::port::{Ctx, Kind, Loud, Port, Request};
use narrative_core::quote_attr::{Method, Ownership, Quote, attribute_quotes, same_speaker};
use support::assert_matches;

/// 会计数的假推理端口：规则路不该触发它（三个出口都记账）。
#[derive(Debug, Default)]
struct Counter {
    calls: AtomicUsize,
}

impl Counter {
    /// 已触发次数。
    fn calls(&self) -> usize {
        self.calls.load(Ordering::Relaxed)
    }
}

impl Port for Counter {
    async fn chat_json(&self, _req: &Request, _ctx: &Ctx<'_>) -> Result<Reply, Loud> {
        self.calls.fetch_add(1, Ordering::Relaxed);
        Err(Loud {
            kind: Kind::JsonCallError,
            note: String::from("计数端口：规则路不应触发"),
        })
    }

    async fn chat_text(&self, _req: &Request, _ctx: &Ctx<'_>) -> Result<String, Loud> {
        self.calls.fetch_add(1, Ordering::Relaxed);
        Err(Loud {
            kind: Kind::JsonCallError,
            note: String::from("计数端口：规则路不应触发"),
        })
    }

    async fn chat_select(&self, _req: &Request, _ctx: &Ctx<'_>) -> Result<Option<usize>, Loud> {
        self.calls.fetch_add(1, Ordering::Relaxed);
        Err(Loud {
            kind: Kind::JsonCallError,
            note: String::from("计数端口：规则路不应触发"),
        })
    }
}

/// 造一份人物名单。
fn persons(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| String::from(*name)).collect()
}

/// 定位引语在原文里的字节下标（测试串里必须含有它）。
fn offset_of(text: &str, body: &str) -> usize {
    assert!(text.contains(body), "测试串里必须含有待定位的引语");
    text.find(body).unwrap_or(0)
}

/// 造一条引语（正文 + 它在原文里的字节下标）。
fn quote(text: &str, body: &str) -> Quote {
    Quote {
        text: String::from(body),
        offset: offset_of(text, body),
    }
}

#[test]
fn method_closed_set_has_six_variants_with_exact_wire_strings() {
    assert_eq!(Method::ALL.len(), 6);
    // 变体序即归属路序。
    assert_eq!(Method::ALL[0], Method::Pattern);
    assert_eq!(Method::ALL[1], Method::Global);
    assert_eq!(Method::ALL[2], Method::Qa);
    assert_eq!(Method::ALL[3], Method::Same);
    assert_eq!(Method::ALL[4], Method::Candidate);
    assert_eq!(Method::ALL[5], Method::Llm);
    // 落盘串逐字取参照实现的既有串名（`storygen/quote_attr.py:224` 等）。
    assert_eq!(Method::Pattern.as_str(), "speaker_pattern");
    assert_eq!(Method::Global.as_str(), "global_pronoun");
    assert_eq!(Method::Qa.as_str(), "qa_alternation");
    assert_eq!(Method::Same.as_str(), "same_speaker");
    assert_eq!(Method::Candidate.as_str(), "candidate_window");
    assert_eq!(Method::Llm.as_str(), "llm");
}

#[test]
fn method_match_is_exhaustive() {
    let mut count = 0usize;
    for method in Method::ALL {
        match method {
            Method::Pattern
            | Method::Global
            | Method::Qa
            | Method::Same
            | Method::Candidate
            | Method::Llm => count += 1,
        }
    }
    assert_eq!(count, 6);
}

#[test]
fn rule_path_never_touches_the_llm_port() {
    let port = Counter::default();
    let text = "林风说：「你终于来了。」";
    let items = vec![quote(text, "你终于来了。")];
    let owned = attribute_quotes(&items, &persons(&["林风"]), text);
    assert_eq!(owned.len(), 1);
    // 规则路的签名里根本没有端口入参：计数端口一次都不该被触发。
    assert_eq!(port.calls(), 0);
}

#[test]
fn attribution_is_field_by_field_equal_across_two_runs() {
    let text = "林风问：「你来吗？」\n屋里没有人应声，窗外的雨声很密。\n苏白在门口站了很久，没有说话。\n「我来了。」";
    let items = vec![quote(text, "你来吗？"), quote(text, "我来了。")];
    let roster = persons(&["林风", "苏白"]);
    let first = attribute_quotes(&items, &roster, text);
    let second = attribute_quotes(&items, &roster, text);
    assert_eq!(first.len(), 2);
    assert_eq!(first.len(), second.len());
    for (left, right) in first.iter().zip(second.iter()) {
        assert_eq!(left.item, right.item);
        assert_eq!(left.speaker, right.speaker);
        assert_eq!(left.confidence, right.confidence);
        assert_eq!(left.method, right.method);
    }
}

#[test]
fn sole_candidate_in_the_window_attributes_the_quote() {
    let text = "林风独自走在长廊上。\n「你终于来了。」";
    let items = vec![quote(text, "你终于来了。")];
    let owned = attribute_quotes(&items, &persons(&["林风"]), text);
    assert_eq!(owned.len(), 1);
    assert_eq!(owned[0].item, 0);
    assert_eq!(owned[0].speaker, "林风");
    assert_matches!(owned[0].method, Method::Candidate);
}

#[test]
fn speaker_pattern_attributes_the_subject_of_the_speech_verb() {
    let text = "林风说：「你终于来了。」\n苏白说：「我等了很久。」";
    let items = vec![quote(text, "你终于来了。"), quote(text, "我等了很久。")];
    let owned = attribute_quotes(&items, &persons(&["林风", "苏白"]), text);
    assert_eq!(owned.len(), 1);
    assert_eq!(owned[0].item, 1);
    assert_eq!(owned[0].speaker, "苏白");
    assert_matches!(owned[0].method, Method::Pattern);
}

#[test]
fn question_and_answer_alternation_attributes_the_respondent() {
    let text = "林风问：「你来吗？」\n屋里没有人应声，窗外的雨声很密。\n苏白在门口站了很久，没有说话。\n「我来了。」";
    let items = vec![quote(text, "你来吗？"), quote(text, "我来了。")];
    let owned = attribute_quotes(&items, &persons(&["林风", "苏白"]), text);
    assert_eq!(owned.len(), 2);
    assert_eq!(owned[0].item, 0);
    assert_eq!(owned[0].speaker, "林风");
    assert_matches!(owned[0].method, Method::Pattern);
    assert_eq!(owned[1].item, 1);
    assert_eq!(owned[1].speaker, "苏白");
    assert_matches!(owned[1].method, Method::Qa);
}

#[test]
fn pronoun_quote_in_a_single_speaker_burst_uses_global_inference() {
    let head = "林风说：「你终于来了。」";
    let filler = "夜风穿过长廊，脚步声在墙根下回响。".repeat(10);
    let tail = "王五与苏白站在门口。「我等了很久。」";
    let text = format!("{head}{filler}{tail}");
    let items = vec![quote(&text, "你终于来了。"), quote(&text, "我等了很久。")];
    let owned = attribute_quotes(&items, &persons(&["林风", "王五", "苏白"]), &text);
    assert_eq!(owned.len(), 2);
    assert_eq!(owned[0].item, 0);
    assert_eq!(owned[0].speaker, "林风");
    assert_matches!(owned[0].method, Method::Candidate);
    assert_eq!(owned[1].item, 1);
    assert_eq!(owned[1].speaker, "林风");
    assert_matches!(owned[1].method, Method::Global);
}

#[test]
fn unknown_speaker_yields_empty_ownership_without_panicking() {
    let text = "林风说：「你终于来了。」";
    let items = vec![quote(text, "你终于来了。")];
    let owned = attribute_quotes(&items, &persons(&["不存在的人"]), text);
    // 未定归属不是错误：返回空向量，不 panic。
    assert!(owned.is_empty());
}

#[test]
fn same_speaker_is_stable_and_reads_the_speaker_name() {
    let left = Ownership {
        item: 0,
        speaker: String::from("林风"),
        confidence: 0.9,
        method: Method::Candidate,
    };
    let right = Ownership {
        item: 1,
        speaker: String::from("林风"),
        confidence: 0.85,
        method: Method::Pattern,
    };
    let other = Ownership {
        item: 2,
        speaker: String::from("苏白"),
        confidence: 0.8,
        method: Method::Qa,
    };
    let first = same_speaker(&left, &right);
    let second = same_speaker(&left, &right);
    assert_eq!(first, second);
    assert!(first.same);
    assert_eq!(first.method, Method::Candidate);
    assert!(!same_speaker(&left, &other).same);
    // 未归属（说话人为空）不给结论。
    let blank = Ownership {
        item: 3,
        speaker: String::new(),
        confidence: 0.0,
        method: Method::Llm,
    };
    assert!(!same_speaker(&left, &blank).same);
}
