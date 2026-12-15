//! ConStory 五维一致性（§11.12.4）的验收用例：五分类穷尽、`ced` 每千字口径、
//! 单维失败走降级记账而不静默跳过、`by_category` 五键恒在。
//!
//! 零网络零文件：`Port` 与 `Sink` 都由本文件的替身顶替，`Reply` 只在内存里构造。
#![expect(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "测试允许 unwrap/expect；生产面由 workspace lints 拒绝"
)]

use std::future::Future;
use std::pin::pin;
use std::sync::atomic::{AtomicU32, Ordering};
use std::task::{Context, Poll, Waker};

use kernel_schema::chat_json::{Reply, Usage};
use kernel_schema::model::Digest;
use kernel_schema::port::{Ctx, Kind, Loud, Port, Request, Sink};
use narrative_primitives::models::Agenda;
use narrative_sim::narrator::{Draft, State};
use novel::constory::{Grade, Issue, Report, five_dims};
use support::assert_matches;

// ---------------------------------------------------------------------------
// 单线程执行器：假端口的 future 首次 poll 即 Ready，故不需要运行时依赖
// ---------------------------------------------------------------------------

/// 把立即就绪的 future 轮到底（最多 64 次；挂起即断言失败，不静默等）。
///
/// 空唤醒器取标准库 `Waker::noop()`（`RUST-FEATURES.md` 铁律 1：能用新特性就不写旧写法）。
fn block<F: Future>(fut: F) -> F::Output {
    let mut cx = Context::from_waker(Waker::noop());
    let mut fut = pin!(fut);
    let mut out = None;
    for _ in 0..64 {
        if let Poll::Ready(value) = fut.as_mut().poll(&mut cx) {
            out = Some(value);
            break;
        }
    }
    assert!(
        out.is_some(),
        "假端口的 future 应当立即 Ready（测试内没有真挂起点）"
    );
    out.unwrap()
}

// ---------------------------------------------------------------------------
// 替身：Sink 记调用、Port 按维度回预置包
// ---------------------------------------------------------------------------

/// 记账替身：只记录 `degrade` 的 (kind, note)。
#[derive(Debug, Default)]
struct Ledger {
    /// `degrade` 的 (kind, note)。
    degraded: Vec<(Kind, String)>,
    /// `drop_item` 的 (kind, note)。
    dropped: Vec<(Kind, String)>,
    /// `tick` 的 (kind, n)。
    ticked: Vec<(Kind, u64)>,
}

impl Sink for Ledger {
    fn degrade(&mut self, kind: Kind, _ctx: Ctx<'_>, note: &str) {
        self.degraded.push((kind, note.to_string()));
    }

    fn drop_item(&mut self, kind: Kind, _ctx: Ctx<'_>, note: &str) {
        self.dropped.push((kind, note.to_string()));
    }

    fn tick(&mut self, kind: Kind, n: u64) {
        self.ticked.push((kind, n));
    }

    fn fail(&mut self, kind: Kind, _ctx: Ctx<'_>, note: &str) -> Loud {
        Loud {
            kind,
            note: note.to_string(),
        }
    }
}

/// 推理替身：数调用次数，按请求 `system` 段里的维度名回预置包（零网络）。
#[derive(Debug)]
struct Fake {
    calls: AtomicU32,
}

impl Fake {
    /// 构造一具 Fake。
    fn new() -> Self {
        Self {
            calls: AtomicU32::new(0),
        }
    }

    /// 调用次数。
    fn calls(&self) -> u32 {
        self.calls.load(Ordering::SeqCst)
    }

    /// 按维度回包：时间线出两条错误、人物塑造零错误、世界观硬失败、事实维度缺 `quote`、
    /// 叙事风格回空态（缺 `errors` 键）。
    fn reply(&self, req: &Request) -> Result<Reply, Loud> {
        let by = |category: Grade| req.system.contains(category.as_str());
        if by(Grade::Timeline) {
            return Ok(ok_reply(
                r#"{"errors":[{"quote":"她先到了客栈","理由":"与上一章的时序冲突"},
                              {"quote":"刀还在鞘中","理由":"与上一章已出鞘矛盾"}]}"#,
            ));
        }
        if by(Grade::Character) {
            return Ok(ok_reply(r#"{"errors":[]}"#));
        }
        if by(Grade::Worldview) {
            return Err(Loud {
                kind: Kind::LlmTimeout,
                note: "fake: 该维硬失败".to_string(),
            });
        }
        if by(Grade::Fact) {
            return Ok(ok_reply(r#"{"errors":[{"理由":"缺原文引证"}]}"#));
        }
        Ok(Reply::empty("{}", Usage::default(), 1))
    }
}

impl Port for Fake {
    async fn chat_json(&self, req: &Request, _ctx: &Ctx<'_>) -> Result<Reply, Loud> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.reply(req)
    }

    async fn chat_text(&self, _req: &Request, _ctx: &Ctx<'_>) -> Result<String, Loud> {
        Ok(String::new())
    }

    async fn chat_select(&self, _req: &Request, _ctx: &Ctx<'_>) -> Result<Option<usize>, Loud> {
        Ok(None)
    }
}

/// `Ok` 态结果体。
fn ok_reply(payload: &str) -> Reply {
    let raw = serde_json::value::RawValue::from_string(payload.to_string()).unwrap();
    Reply::ok(
        raw,
        payload.to_string(),
        Usage::default(),
        1,
        32,
        Vec::new(),
    )
}

// ---------------------------------------------------------------------------
// 造数
// ---------------------------------------------------------------------------

/// 造一份章节草稿（九字段闭集），正文给定。
fn draft(body: &str) -> Draft {
    Draft {
        state: State::Composed,
        title: "第七章".to_string(),
        tldr: "对账".to_string(),
        body: body.to_string(),
        asides: Vec::new(),
        whisper_options: Vec::new(),
        window_no: 7,
        cut_digest: Digest::of_text("cut"),
        dropped: 0,
    }
}

/// 造一份计划事件摘要（`Agenda` 的 `events` 是 `models::Digest` 的集合）。
fn agenda() -> Agenda {
    Agenda {
        events: vec![narrative_primitives::models::Digest {
            eid: 1,
            digest: Digest::of_text("柳娘在客栈擦刀"),
        }],
    }
}

// ---------------------------------------------------------------------------
// 用例
// ---------------------------------------------------------------------------

/// 五分类各一维：恰五变体、`match` 穷尽、报告按表序给出五个分类。
#[test]
fn categories_are_five_and_exhaustive() {
    assert_eq!(Grade::ALL.len(), 5);
    let mut seen = Vec::with_capacity(5);
    for category in Grade::ALL.iter().copied() {
        // 穷尽 match：新增变体时本处编译报错。
        seen.push(match category {
            Grade::Timeline => "时间线与情节逻辑",
            Grade::Character => "人物塑造",
            Grade::Worldview => "世界观与设定",
            Grade::Fact => "事实与细节一致性",
            Grade::Style => "叙事风格",
        });
    }
    assert_eq!(
        seen,
        vec![
            "时间线与情节逻辑",
            "人物塑造",
            "世界观与设定",
            "事实与细节一致性",
            "叙事风格"
        ]
    );
    // 落盘串与维度名逐字一致（`as_str` 由同一张表展开）。
    assert_eq!(Grade::Timeline.as_str(), "时间线与情节逻辑");

    let fake = Fake::new();
    let mut sink = Ledger::default();
    let report: Report = block(five_dims(&draft("风"), &agenda(), &fake, &mut sink));
    assert_eq!(report.categories, Grade::ALL.to_vec());
}

/// `ced == n_errors / words * 1000`（每千字；浮点按 1e-6 比）。
#[test]
fn ced_is_errors_per_thousand_chars() {
    let body = "风".repeat(500);
    let fake = Fake::new();
    let mut sink = Ledger::default();
    let report = block(five_dims(&draft(&body), &agenda(), &fake, &mut sink));

    assert_eq!(report.n_errors, 2);
    // `f32` 没有 `From<u32>`（实测 `rustc 1.99.1`：`the trait bound f32: From<u32> is not
    // satisfied`），故先按 `u16` 收窄再加宽——本用例的计数（2 / 500）在 `u16` 值域内，
    // 断言的等式口径不变（`ced == n_errors / words * 1000`，`specs/novel.md:529`）。
    let n_errors = u16::try_from(report.n_errors).expect("本用例的错误数在 u16 值域内");
    let expected = f32::from(n_errors) / f32::from(500_u16) * 1000.0;
    assert!(
        (report.ced - expected).abs() < 1e-6,
        "拿到 {}，期望 {expected}",
        report.ced
    );
    // by_category 五键恒在，时间线 2 条、其余 0 条。
    assert_eq!(report.by_category.len(), 5);
    assert_eq!(report.by_category.get(&Grade::Timeline).copied(), Some(2));
    assert_eq!(report.by_category.get(&Grade::Character).copied(), Some(0));
    for error in &report.errors {
        assert_matches!(
            error,
            Issue {
                category: Grade::Timeline,
                ..
            }
        );
    }
}

/// 单维失败走降级记账而不静默跳过：五维照样各跑一次，失败维记对应 `Kind`。
#[test]
fn single_dim_failure_is_recorded_not_skipped() {
    let fake = Fake::new();
    let mut sink = Ledger::default();
    let report = block(five_dims(
        &draft("风把纸灰卷走"),
        &agenda(),
        &fake,
        &mut sink,
    ));

    // 五个维度各调用一次：失败的那一维没有短路掉其余维。
    assert_eq!(fake.calls(), 5);
    assert_eq!(report.categories.len(), 5);
    // 硬失败那一维记 NarratorChannelAbsent。
    assert!(
        sink.degraded
            .iter()
            .any(|(kind, _)| *kind == Kind::NarratorChannelAbsent),
        "世界观维的硬失败必须记一笔 NarratorChannelAbsent：{:?}",
        sink.degraded
    );
    // 缺 errors 键 / 缺 quote 两处记 AdapterMissingKey。
    let missing = sink
        .degraded
        .iter()
        .filter(|(kind, _)| *kind == Kind::AdapterMissingKey)
        .count();
    assert_eq!(
        missing, 2,
        "缺 errors 键与缺 quote 各记一笔：{:?}",
        sink.degraded
    );
    // 失败维不产错误行，也不冒充「通过」：它只是没进 errors。
    assert_eq!(report.n_errors, 2);
}
