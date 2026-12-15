//! `novel::polish` 的验收：三路各自可达、外层键集相同、打回轮数不超上限、薄稿六标记。
//!
//! 全部夹具在测试内构造：感知端口由本文件的 `Fake` 实现（记调用次数、回预置载荷或回硬失败），
//! 零网络、零 IO。执行器是本地最小 `block_on`（仓库内禁用 `tokio::runtime::block_on` 于库代码，
//! 测试侧同样不引 runtime，与 `narrative_sim/tests/planning.rs:29` 同形）。

#![expect(clippy::unwrap_used, reason = "测试")]

use std::future::Future;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::{Context, Poll, Waker};

use kernel_schema::chat_json::{Reply, Usage};
use kernel_schema::port::{Ctx, Kind, Loud, Port, Request};
use kernel_schema::{Digest, chat_json};
use narrative_sim::narrator::{Aside, Draft, State};
use novel::polish::{
    Action, Config, Disabled, Outcome, THIN_MARKERS, Verdict, is_thin_prose, polish,
};
use support::assert_matches;

/// 最小执行器：把端口的 future 跑到就绪。
fn block_on<F: Future>(future: F) -> F::Output {
    // 空唤醒器取标准库 `Waker::noop()`（`RUST-FEATURES.md` 铁律 1：能用新特性就不写旧写法）。
    let mut cx = Context::from_waker(Waker::noop());
    let mut future = std::pin::pin!(future);
    loop {
        match future.as_mut().poll(&mut cx) {
            Poll::Ready(value) => return value,
            Poll::Pending => std::thread::yield_now(),
        }
    }
}

/// 推理端口夹具的三种预设结局。
#[derive(Clone, Copy, Debug)]
enum Mood {
    /// 回固定 JSON 载荷。
    Json,
    /// 回 L1 的空态（合法空值，不是失败面）。
    Empty,
    /// 端口硬失败。
    Broken,
}

/// 本地假端口：`chat_json` 计次并回预置结局；另两个出口不是本模块的路径，回固定值。
#[derive(Debug)]
struct Fake {
    /// 预置结局。
    mood: Mood,
    /// 回包的 JSON 文本。
    payload: String,
    /// `chat_json` 的调用次数。
    calls: Arc<AtomicUsize>,
}

impl Fake {
    /// 回一段给定 JSON 载荷。
    fn replying(payload: &str) -> Self {
        Self {
            mood: Mood::Json,
            payload: payload.to_string(),
            calls: Arc::new(AtomicUsize::new(0)),
        }
    }

    /// 端口硬失败。
    fn broken() -> Self {
        Self {
            mood: Mood::Broken,
            payload: String::new(),
            calls: Arc::new(AtomicUsize::new(0)),
        }
    }

    /// 回 L1 的空态（`State::Empty`）。
    fn empty() -> Self {
        Self {
            mood: Mood::Empty,
            payload: String::new(),
            calls: Arc::new(AtomicUsize::new(0)),
        }
    }

    /// 调用次数句柄（与 `self` 共享同一计数器）。
    fn counter(&self) -> Arc<AtomicUsize> {
        Arc::clone(&self.calls)
    }
}

impl Port for Fake {
    async fn chat_json(&self, _req: &Request, _ctx: &Ctx<'_>) -> Result<Reply, Loud> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        match self.mood {
            Mood::Json => {
                let raw = serde_json::value::RawValue::from_string(self.payload.clone())
                    .unwrap_or_default();
                Ok(Reply::ok(
                    raw,
                    self.payload.clone(),
                    Usage::default(),
                    1,
                    1,
                    Vec::new(),
                ))
            }
            Mood::Broken => Err(Loud {
                kind: Kind::LlmTimeout,
                note: "升华请求超时".to_string(),
            }),
            Mood::Empty => Ok(Reply::empty("", Usage::default(), 1)),
        }
    }

    async fn chat_text(&self, _req: &Request, _ctx: &Ctx<'_>) -> Result<String, Loud> {
        Ok(String::new())
    }

    async fn chat_select(&self, _req: &Request, _ctx: &Ctx<'_>) -> Result<Option<usize>, Loud> {
        Ok(None)
    }
}

/// 九字段 `Draft` 夹具：正文够长（非薄稿），标题与提要固定。
fn draft() -> Draft {
    let body = "甲推门而入，乙抬头看他。".repeat(20);
    Draft {
        state: State::Composed,
        title: "第三章".to_string(),
        tldr: "甲与乙会面".to_string(),
        body,
        asides: vec![Aside {
            text: "旁注".to_string(),
        }],
        whisper_options: vec!["低语".to_string()],
        window_no: 3,
        cut_digest: Digest::of_text("cut"),
        dropped: 0,
    }
}

/// 一行行动：行动文本即事件（对账基准），另带台词与三声部素材。
fn actions() -> Vec<Action> {
    vec![Action {
        name: "甲".to_string(),
        action: "甲推门而入".to_string(),
        dialogue: "我回来了".to_string(),
        inner: "我怕他不认我".to_string(),
    }]
}

/// 配好模型名的缺省配置。
fn cfg() -> Config {
    Config {
        model: "fake-model".to_string(),
        ..Config::default()
    }
}

/// 八字段逐一解开：用于证明成功与失败两路的键集相同。
///
/// 这是一条**编译期**判据——少一个字段或多一个字段，这条 destructuring 都编译不过；
/// 运行期返回值恒为 8，断言它即断言「两路共用同一套八键」。
fn keys(outcome: &Outcome) -> usize {
    let Outcome {
        title,
        body,
        hook,
        score,
        rewrites,
        violations,
        drift,
        verdict,
    } = outcome;
    let _ = (
        title, body, hook, score, rewrites, violations, drift, verdict,
    );
    8
}

/// `Verdict` 的穷尽 `match`：新增变体时本函数编译报错（规格的「新增变体所有 match 报错」判据）。
fn tag(verdict: &Verdict) -> &'static str {
    match verdict {
        Verdict::Rewritten { .. } => "rewritten",
        Verdict::Skipped(why) => match why {
            Disabled::ConfigDisabled => "skipped-config",
            Disabled::ThinProse => "skipped-thin",
            Disabled::UpstreamRejected => "skipped-upstream",
        },
        Verdict::Failed(_) => "failed",
    }
}

#[test]
fn rewritten_route_is_reachable() {
    let fake = Fake::replying(
        r#"{"title":"第三章·改","body":"甲推门而入，乙抬头看他。","hook":"门外有人"}"#,
    );
    let counter = fake.counter();
    let outcome = block_on(polish(&fake, &draft(), &actions(), &cfg())).unwrap();
    // 首稿即达标 ⇒ `passes == 0`（`Verdict::Rewritten` 的 `passes` 是实际打回轮数）。
    assert_matches!(&outcome.verdict, Verdict::Rewritten { passes: 0 });
    assert_eq!(outcome.rewrites, 0);
    assert_eq!(outcome.title, "第三章·改");
    assert_eq!(outcome.hook.as_deref(), Some("门外有人"));
    assert_eq!(counter.load(Ordering::SeqCst), 1);
}

#[test]
fn skipped_route_config_disabled() {
    let fake = Fake::replying("{}");
    let counter = fake.counter();
    let mut config = cfg();
    config.enabled = false;
    let outcome = block_on(polish(&fake, &draft(), &actions(), &config)).unwrap();
    assert_matches!(&outcome.verdict, Verdict::Skipped(Disabled::ConfigDisabled));
    assert_eq!(counter.load(Ordering::SeqCst), 0);
}

#[test]
fn skipped_route_thin_prose() {
    let fake = Fake::replying("{}");
    let counter = fake.counter();
    let mut chapter = draft();
    chapter.body = "无事件。".to_string();
    let outcome = block_on(polish(&fake, &chapter, &actions(), &cfg())).unwrap();
    assert_matches!(&outcome.verdict, Verdict::Skipped(Disabled::ThinProse));
    assert_eq!(counter.load(Ordering::SeqCst), 0);
}

#[test]
fn skipped_route_upstream_rejected() {
    let fake = Fake::replying("{}");
    let counter = fake.counter();
    let mut config = cfg();
    config.upstream_rejected = true;
    let outcome = block_on(polish(&fake, &draft(), &actions(), &config)).unwrap();
    assert_matches!(
        &outcome.verdict,
        Verdict::Skipped(Disabled::UpstreamRejected)
    );
    assert_eq!(counter.load(Ordering::SeqCst), 0);
}

#[test]
fn failed_route_has_non_empty_entries() {
    let fake = Fake::broken();
    let counter = fake.counter();
    let outcome = block_on(polish(&fake, &draft(), &actions(), &cfg())).unwrap();
    assert_matches!(&outcome.verdict, Verdict::Failed(_));
    let Verdict::Failed(entries) = &outcome.verdict else {
        return;
    };
    assert!(!entries.is_empty());
    assert_eq!(entries.len(), outcome.violations.len());
    assert_eq!(counter.load(Ordering::SeqCst), 1);
}

#[test]
fn success_and_failure_share_the_same_key_set() {
    let ok = block_on(polish(
        &Fake::replying(r#"{"title":"t","body":"甲推门而入","hook":"h"}"#),
        &draft(),
        &actions(),
        &cfg(),
    ))
    .unwrap();
    let bad = block_on(polish(&Fake::broken(), &draft(), &actions(), &cfg())).unwrap();
    assert_eq!(keys(&ok), keys(&bad));
    assert_eq!(keys(&ok), 8);
}

#[test]
fn below_threshold_rewrites_at_most_max_rewrites() {
    // 正文不含事件 ⇒ 覆盖率为 0 ⇒ 每轮都不达标，打回到上限。
    let fake = Fake::replying(r#"{"title":"t","body":"与事件无关的段落。","hook":"h"}"#);
    let counter = fake.counter();
    let outcome = block_on(polish(&fake, &draft(), &actions(), &cfg())).unwrap();
    assert_matches!(&outcome.verdict, Verdict::Failed(_));
    assert_eq!(outcome.rewrites, u32::from(Config::MAX_REWRITES));
    assert_eq!(
        counter.load(Ordering::SeqCst),
        usize::from(Config::MAX_REWRITES) + 1
    );
    assert_eq!(Config::MAX_REWRITES, 2);
    assert!((Config::SCORE_THRESHOLD - 0.7).abs() < f32::EPSILON);
}

#[test]
fn thin_markers_are_substring_hits() {
    let pad = "正".repeat(200);
    for marker in THIN_MARKERS {
        let prose = format!("{pad}{marker}{pad}");
        assert!(is_thin_prose(&prose, 200), "标记 {marker} 应判薄稿");
    }
    assert_eq!(THIN_MARKERS.len(), 6);
}

#[test]
fn below_floor_is_thin_and_normal_prose_is_not() {
    assert!(is_thin_prose("短句。", 200));
    let normal = "甲推门而入，乙抬头看他。".repeat(20);
    assert!(!is_thin_prose(&normal, 200));
    // 去首尾空白后计数：两侧空白不计入字数。
    assert!(is_thin_prose("  短句。  ", 200));
}

#[test]
fn length_judgement_and_marker_judgement_are_independent() {
    // 长度达标但含标记 ⇒ 仍判薄稿（子串判据与长度判据是两条独立判据）。
    let marked = format!("{}占位{}", "正".repeat(300), "文".repeat(300));
    assert!(is_thin_prose(&marked, 200));
    // 无标记且长度达标 ⇒ 非薄稿。
    let clean = "正".repeat(600);
    assert!(!is_thin_prose(&clean, 200));
}

#[test]
fn verdict_is_an_exhaustive_closed_set() {
    assert_eq!(tag(&Verdict::Rewritten { passes: 1 }), "rewritten");
    assert_eq!(
        tag(&Verdict::Skipped(Disabled::ConfigDisabled)),
        "skipped-config"
    );
    assert_eq!(tag(&Verdict::Skipped(Disabled::ThinProse)), "skipped-thin");
    assert_eq!(
        tag(&Verdict::Skipped(Disabled::UpstreamRejected)),
        "skipped-upstream"
    );
    let entry = kernel_schema::port::Entry {
        kind: Kind::JudgeVoteFailed,
        ns: kernel_schema::port::Ns::Degrade,
        ctx: "c".to_string(),
        note: "n".to_string(),
    };
    assert_eq!(tag(&Verdict::Failed(vec![entry])), "failed");
}

/// 载荷里的 `State::Empty` 是合法空值、不是失败面：不算达标，继续打回。
#[test]
fn empty_state_is_not_a_failure() {
    let fake = Fake::empty();
    let counter = fake.counter();
    let outcome = block_on(polish(&fake, &draft(), &actions(), &cfg())).unwrap();
    // 空载荷没有 `body` ⇒ 每轮都 miss，最后落 `Failed`（说明行非空），不是 `Err`。
    assert_matches!(&outcome.verdict, Verdict::Failed(_));
    assert_eq!(
        counter.load(Ordering::SeqCst),
        usize::from(Config::MAX_REWRITES) + 1
    );
}

/// 真实 `chat_json::Reply` 的空态构造：确认测试走的是 L1 的三态而不是自造形状。
#[test]
fn empty_reply_constructor_is_empty_state() {
    let reply = chat_json::Reply::empty("", Usage::default(), 1);
    assert_eq!(reply.state(), chat_json::State::Empty);
}
