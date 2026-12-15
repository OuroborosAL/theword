//! 章节级进度（§11.12.9）的验收用例：同章号二次 `record`、章号倒退、坏行不容错吞、
//! canonical JSONL 往返，以及「载入进度行后 `cut_digest` 相同的章节不再触发成文」。
#![expect(
    clippy::unwrap_used,
    reason = "测试允许 unwrap；生产面由 workspace lints 拒绝"
)]
#![expect(clippy::panic, reason = "断言失败即 panic（含 assert_matches 宏展开）")]

use std::future::Future;
use std::io::{Cursor, Read};
use std::pin::pin;
use std::sync::atomic::{AtomicU32, Ordering};
use std::task::{Context, Poll, Waker};

use kernel_schema::Digest;
use kernel_schema::consts::{Domain, Model};
use kernel_schema::port::{Ctx, Loud, Port, Request};
use narrative_sim::narrator::{Draft, State};
use novel::chapter_gate::{Outcome, Veto};
use novel::progress::{Error, Progress, Row, load_progress, record_progress};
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
// Fake 端口：只数调用次数（成文请求的计数器）
// ---------------------------------------------------------------------------

/// 推理替身：任一出口被调用即计数 +1，不产生任何网络动作。
#[derive(Debug, Default)]
struct Fake {
    /// 三个出口的合计调用次数。
    calls: AtomicU32,
}

impl Fake {
    /// 调用次数。
    fn calls(&self) -> u32 {
        self.calls.load(Ordering::SeqCst)
    }

    /// 记一次调用。
    fn bump(&self) {
        self.calls.fetch_add(1, Ordering::SeqCst);
    }
}

impl Port for Fake {
    async fn chat_json(
        &self,
        _req: &Request,
        _ctx: &Ctx<'_>,
    ) -> Result<kernel_schema::chat_json::Reply, Loud> {
        self.bump();
        Err(Loud {
            kind: kernel_schema::port::Kind::LlmTimeout,
            note: "fake: 计数替身不应被真正成文路径调用".to_string(),
        })
    }

    async fn chat_text(&self, _req: &Request, _ctx: &Ctx<'_>) -> Result<String, Loud> {
        self.bump();
        Ok(String::new())
    }

    async fn chat_select(&self, _req: &Request, _ctx: &Ctx<'_>) -> Result<Option<usize>, Loud> {
        self.bump();
        Ok(None)
    }
}

/// 成文位点的请求面（只为让「计数」经由端口出口发生，不发真请求）。
fn request() -> Request {
    Request {
        model: String::from("fake-model"),
        kind: Model::NarratorChapter,
        system: String::from("system"),
        user: String::from("user"),
        schema_json: None,
        temperature: 0.0,
        max_new: 16,
        timeout: None,
    }
}

/// 推理上下文（成文位点 + 故事生成域）。
fn ctx() -> Ctx<'static> {
    Ctx {
        kind: Model::NarratorChapter,
        domain: Domain::Storygen,
        run_dir: None,
    }
}

// ---------------------------------------------------------------------------
// 造数
// ---------------------------------------------------------------------------

/// 造一份章节草稿（九字段闭集）；章号、窗口摘要与正文由入参给定。
fn draft(window_no: u32, cut: &str, body: &str) -> Draft {
    Draft {
        state: State::Composed,
        title: format!("第{window_no}章"),
        tldr: "概要".to_string(),
        body: body.to_string(),
        asides: Vec::new(),
        whisper_options: Vec::new(),
        window_no,
        cut_digest: Digest::of_text(cut),
        dropped: 0,
    }
}

/// 一组全通过闸结论。
fn passed() -> Vec<Outcome> {
    vec![Outcome::Passed, Outcome::Passed]
}

// ---------------------------------------------------------------------------
// 用例：record 的两条判定
// ---------------------------------------------------------------------------

/// 同章号二次 `record` ⇒ `DuplicateChapter`（连号与跳号两种位置都查）。
#[test]
fn duplicate_chapter_is_refused() {
    let mut rows: Vec<Row> = Vec::new();
    record_progress(&mut rows, &draft(1, "c1", "正文一"), &passed()).unwrap();

    // 位置 1：与最后一行同章号。
    assert_matches!(
        record_progress(&mut rows, &draft(1, "c1", "正文一"), &passed()).unwrap_err(),
        Error::DuplicateChapter
    );
    assert_eq!(rows.len(), 1, "被拒的 record 不得追加行");

    // 位置 2：更早的章号再录一次——同章号判定先于倒退判定，报的仍是重复。
    record_progress(&mut rows, &draft(2, "c2", "正文二"), &passed()).unwrap();
    assert_matches!(
        record_progress(&mut rows, &draft(1, "c1", "正文一"), &passed()).unwrap_err(),
        Error::DuplicateChapter
    );
    assert_eq!(rows.len(), 2);
}

/// 章号相对最后一行倒退 ⇒ `ChapterBackwards`；前进则正常追加。
#[test]
fn chapter_backwards_is_refused() {
    let mut rows: Vec<Row> = Vec::new();
    record_progress(&mut rows, &draft(5, "c5", "正文五"), &passed()).unwrap();

    assert_matches!(
        record_progress(&mut rows, &draft(3, "c3", "正文三"), &passed()).unwrap_err(),
        Error::ChapterBackwards
    );
    assert_eq!(rows.len(), 1);

    record_progress(&mut rows, &draft(6, "c6", "正文六"), &passed()).unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[1].chapter_no, 6);
}

/// 阶段取定：空闸集 ⇒ `Drafted`；全通过 ⇒ `Committed`；待决 / 未执行 ⇒ `Gated`；
/// 含 `Rejected` ⇒ `Drafted`（草稿在、未入账）。
#[test]
fn state_follows_gate_outcomes() {
    let mut rows: Vec<Row> = Vec::new();
    record_progress(&mut rows, &draft(1, "c1", "一"), &[]).unwrap();
    record_progress(&mut rows, &draft(2, "c2", "二"), &passed()).unwrap();
    record_progress(
        &mut rows,
        &draft(3, "c3", "三"),
        &[Outcome::NeedsDecision(Veto::Capacity {
            detail: "紧".to_string(),
        })],
    )
    .unwrap();
    record_progress(
        &mut rows,
        &draft(4, "c4", "四"),
        &[Outcome::Rejected(Veto::Style {
            detail: "走样".to_string(),
        })],
    )
    .unwrap();

    assert_eq!(rows[0].state, Progress::Drafted);
    assert_eq!(rows[1].state, Progress::Committed);
    assert_eq!(rows[2].state, Progress::Gated);
    assert_eq!(rows[3].state, Progress::Drafted);
    assert_eq!(rows[0].chapter_id, "chapter.1", "章 id 由章号派生");
    assert_eq!(rows[1].body_fp, Digest::of_text("二"), "正文指纹按正文取");
}

// ---------------------------------------------------------------------------
// 用例：load 的三条失败面与往返
// ---------------------------------------------------------------------------

/// 空输入 ⇒ `Ok(空表)`；一行一条的 canonical JSONL 可原样往返（逐字相等）。
#[test]
fn canonical_jsonl_round_trips() {
    assert!(
        load_progress(Cursor::new(Vec::<u8>::new()))
            .unwrap()
            .is_empty(),
        "空输入是一份空进度表，不是错误"
    );

    let mut rows: Vec<Row> = Vec::new();
    record_progress(&mut rows, &draft(1, "c1", "正文一"), &passed()).unwrap();
    record_progress(
        &mut rows,
        &draft(2, "c2", "正文二"),
        &[Outcome::NeedsDecision(Veto::Capacity {
            detail: "紧".to_string(),
        })],
    )
    .unwrap();

    let mut text = String::new();
    for row in &rows {
        text.push_str(&serde_json::to_string(row).unwrap());
        text.push('\n');
    }
    let loaded = load_progress(Cursor::new(text.clone().into_bytes())).unwrap();
    assert_eq!(loaded.len(), 2);
    let mut again = String::new();
    for row in &loaded {
        again.push_str(&serde_json::to_string(row).unwrap());
        again.push('\n');
    }
    assert_eq!(again, text, "进度行是 canonical JSONL：往返逐字相等");

    // 键面闭合：多一个键即拒绝（`Row` 带 `deny_unknown_fields`）。
    let mut value: serde_json::Value = serde_json::to_value(&rows[0]).unwrap();
    let serde_json::Value::Object(object) = &mut value else {
        panic!("进度行的序列化形态是对象");
    };
    let _ = object.insert("extra".to_string(), serde_json::Value::from(1));
    let bad = serde_json::to_string(&value).unwrap();
    assert_matches!(
        load_progress(Cursor::new(bad.into_bytes())).unwrap_err(),
        Error::BadRow { line: 1 }
    );
}

/// 第 N 行解析失败 ⇒ `BadRow { line: N }`（禁容错吞行）；行号从 1 起。
#[test]
fn malformed_row_is_not_swallowed() {
    let mut rows: Vec<Row> = Vec::new();
    record_progress(&mut rows, &draft(1, "c1", "正文一"), &passed()).unwrap();
    let mut text = serde_json::to_string(&rows[0]).unwrap();
    text.push('\n');
    text.push_str("{不是 JSON}\n");

    assert_matches!(
        load_progress(Cursor::new(text.into_bytes())).unwrap_err(),
        Error::BadRow { line: 2 }
    );

    // 首行就坏 ⇒ 行号 1。
    assert_matches!(
        load_progress(Cursor::new("{坏}".as_bytes().to_vec())).unwrap_err(),
        Error::BadRow { line: 1 }
    );
}

/// 读失败（含严格 UTF-8 解码失败）⇒ `BadRow { line: 0 }`（无从定位到行）。
#[test]
fn read_failure_maps_to_line_zero() {
    /// 读面即失败的源。
    struct Broken;

    impl Read for Broken {
        fn read(&mut self, _buf: &mut [u8]) -> std::io::Result<usize> {
            Err(std::io::Error::other("fake: 读面失败"))
        }
    }

    assert_matches!(
        load_progress(Broken).unwrap_err(),
        Error::BadRow { line: 0 }
    );

    // 非法 UTF-8 同样是读面失败（严格解码，不做有损）。
    assert_matches!(
        load_progress(Cursor::new(vec![0x7b, 0xff, 0x7d])).unwrap_err(),
        Error::BadRow { line: 0 }
    );
}

// ---------------------------------------------------------------------------
// 用例：载入进度行后 `cut_digest` 相同的章节不再触发成文
// ---------------------------------------------------------------------------

/// 续跑判定：章号与 `cut_digest` 双双命中的章节跳过，其余才发成文请求。
fn needs_compose(rows: &[Row], chapter: &Draft) -> bool {
    !rows
        .iter()
        .any(|row| row.chapter_no == chapter.window_no && row.cut_digest == chapter.cut_digest)
}

/// 全部章节都已在进度行里 ⇒ 端口调用计数为 0（续跑时成文请求由 N 降为 0）。
#[test]
fn recorded_chapters_do_not_recompose() {
    let planned = vec![
        draft(1, "cut-1", "正文一"),
        draft(2, "cut-2", "正文二"),
        draft(3, "cut-3", "正文三"),
    ];
    let mut rows: Vec<Row> = Vec::new();
    for chapter in &planned {
        record_progress(&mut rows, chapter, &passed()).unwrap();
    }

    // 落盘形态走一遍 canonical JSONL，再从内存读回（零文件）。
    let mut text = String::new();
    for row in &rows {
        text.push_str(&serde_json::to_string(row).unwrap());
        text.push('\n');
    }
    let loaded = load_progress(Cursor::new(text.into_bytes())).unwrap();

    let fake = Fake::default();
    for chapter in &planned {
        if needs_compose(&loaded, chapter) {
            block(fake.chat_text(&request(), &ctx())).unwrap();
        }
    }
    assert_eq!(fake.calls(), 0, "已记录的章节不得再触发成文");
}

/// 对照：同一章号但 `cut_digest` 不同（窗口素材变了）⇒ 仍要成文，计数为 1。
///
/// 这一条保证上一条不是空断言——判定确实按两枚字段生效，而不是「只要章号在表里就跳过」。
#[test]
fn changed_cut_digest_still_composes() {
    let mut rows: Vec<Row> = Vec::new();
    record_progress(&mut rows, &draft(7, "cut-old", "旧正文"), &passed()).unwrap();

    let changed = draft(7, "cut-new", "新正文");
    let fake = Fake::default();
    if needs_compose(&rows, &changed) {
        block(fake.chat_text(&request(), &ctx())).unwrap();
    }
    assert_eq!(fake.calls(), 1);

    // 同章号同摘要的另一份草稿：不再成文。
    let same = draft(7, "cut-old", "旧正文的另一稿");
    if needs_compose(&rows, &same) {
        block(fake.chat_text(&request(), &ctx())).unwrap();
    }
    assert_eq!(fake.calls(), 1, "摘要相同的章节不得再触发成文");
}
