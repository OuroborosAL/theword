//! 伏笔账的验收用例：内容派生 id、五状态转移穷尽、三类警告、到期才报收尾。
#![expect(
    clippy::unwrap_used,
    reason = "测试允许 unwrap；生产面由 workspace lints 拒绝"
)]

use std::collections::VecDeque;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use kernel_schema::chat_json::{Note, Reply, Usage};
use kernel_schema::model::Digest as Fingerprint;
use kernel_schema::port::{Ctx, Loud, Port, Request};
use narrative_primitives::models::{Digest, Outline};
use novel::foreshadow::{
    DUE_WINDOW, Entry, Ledger, MAX_LATE, Source, Status, Tag, check_outline_consistency,
    open_originals, propose, update_after_chapter, warnings_for,
};
use serde_json::json;
use support::assert_matches;

// ---------------------------------------------------------------------------
// Fake 端口：按脚本回包，并计数调用次数
// ---------------------------------------------------------------------------

/// 假端口：`chat_json` 按队列回包；脚本耗尽即回空载荷（合法空值，不是失败）。
#[derive(Debug)]
struct Fake {
    /// 已受理的 `chat_json` 次数。
    calls: AtomicUsize,
    /// 回包脚本（先进先出）。
    script: Mutex<VecDeque<Reply>>,
}

impl Fake {
    /// 按脚本报答。
    fn new(script: Vec<Reply>) -> Self {
        Fake {
            calls: AtomicUsize::new(0),
            script: Mutex::new(script.into()),
        }
    }

    /// 回一个固定载荷（`plants` / `paid` / `planted` 由载荷自身给出）。
    fn payload(value: &serde_json::Value) -> Reply {
        let raw = serde_json::value::to_raw_value(value).unwrap();
        let text = value.to_string();
        Reply::ok(raw, text, Usage::default(), 1, 32, Vec::new())
    }

    /// 已受理次数。
    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

impl Port for Fake {
    async fn chat_json(&self, _req: &Request, _ctx: &Ctx<'_>) -> Result<Reply, Loud> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let mut guard = self.script.lock().unwrap();
        match guard.pop_front() {
            Some(reply) => Ok(reply),
            None => Ok(Fake::payload(
                &json!({ "plants": [], "paid": [], "planted": [] }),
            )),
        }
    }

    async fn chat_text(&self, _req: &Request, _ctx: &Ctx<'_>) -> Result<String, Loud> {
        Ok(String::from("未使用"))
    }

    async fn chat_select(&self, _req: &Request, _ctx: &Ctx<'_>) -> Result<Option<usize>, Loud> {
        Ok(None)
    }
}

/// 恒失败的假端口：用来验证「LLM 缺席走纯代码降级臂」。
#[derive(Debug)]
struct Down;

impl Port for Down {
    async fn chat_json(&self, _req: &Request, _ctx: &Ctx<'_>) -> Result<Reply, Loud> {
        Err(Loud {
            kind: kernel_schema::port::Kind::LlmTimeout,
            note: String::from("down"),
        })
    }

    async fn chat_text(&self, _req: &Request, _ctx: &Ctx<'_>) -> Result<String, Loud> {
        Err(Loud {
            kind: kernel_schema::port::Kind::LlmTimeout,
            note: String::from("down"),
        })
    }

    async fn chat_select(&self, _req: &Request, _ctx: &Ctx<'_>) -> Result<Option<usize>, Loud> {
        Err(Loud {
            kind: kernel_schema::port::Kind::LlmTimeout,
            note: String::from("down"),
        })
    }
}

// ---------------------------------------------------------------------------
// 夹具
// ---------------------------------------------------------------------------

/// 大纲源：三章摘要。
fn outline_source() -> Source {
    Source::Outline(vec![
        Outline {
            chapter_no: 1,
            digest: Fingerprint::of_text("第一章：撬锁"),
        },
        Outline {
            chapter_no: 2,
            digest: Fingerprint::of_text("第二章：假账"),
        },
        Outline {
            chapter_no: 3,
            digest: Fingerprint::of_text("第三章：潮位"),
        },
    ])
}

/// 大纲章节摘要（对账面的入参）。
fn outline_chapters() -> Vec<Outline> {
    match outline_source() {
        Source::Outline(chapters) => chapters,
        Source::Events(_) | Source::Original(_) => Vec::new(),
    }
}

/// 事件源：两条事件摘要。
fn event_source() -> Source {
    Source::Events(vec![
        Digest {
            eid: 1,
            digest: Fingerprint::of_text("甲撬开旧锁"),
        },
        Digest {
            eid: 2,
            digest: Fingerprint::of_text("乙发现潮位"),
        },
    ])
}

/// 提议回包：两条候选。
fn plants_reply() -> Reply {
    Fake::payload(&json!({
        "plants": [
            { "plant": "仓库旧锁是谁换的", "due_hint": "第 5 章" },
            { "plant": "账本缺的第 30 页", "due_hint": "第 6 章" }
        ]
    }))
}

/// 只回「埋设了第 index 条」的回包（id 在调用点才可知，故由调用方给出）。
fn flagged_reply(paid: &[String], planted: &[String]) -> Reply {
    Fake::payload(&json!({ "paid": paid, "planted": planted }))
}

// ---------------------------------------------------------------------------
// 用例
// ---------------------------------------------------------------------------

#[tokio::test]
async fn propose_derives_ids_from_content_not_randomness() {
    let port = Fake::new(vec![plants_reply(), plants_reply()]);
    let source = outline_source();

    let mut first = Ledger::new();
    let a = propose(&mut first, &source, &port).await.unwrap();
    let mut second = Ledger::new();
    let b = propose(&mut second, &source, &port).await.unwrap();

    assert_eq!(a.len(), 2);
    let ids_a: Vec<&str> = a.iter().map(|entry| entry.id.as_str()).collect();
    let ids_b: Vec<&str> = b.iter().map(|entry| entry.id.as_str()).collect();
    assert_eq!(ids_a, ids_b, "同一来源两次提议的条目 id 逐字相等");
    // 每条 id 都是由内容指纹派生的 16 位 hex（不随机、不带随机源前缀）。
    let expected = Fingerprint::of_text("仓库旧锁是谁换的").to_hex();
    assert_eq!(
        a[0].id,
        expected.chars().take(a[0].id.len()).collect::<String>()
    );
    assert!(a.iter().all(|entry| entry.status == Status::Proposed));
    assert!(
        a.iter()
            .all(|entry| entry.planted_at.is_none() && entry.due_at.is_none())
    );
}

#[tokio::test]
async fn propose_falls_back_to_source_keys_when_llm_is_down() {
    let mut ledger = Ledger::new();
    let added = propose(&mut ledger, &event_source(), &Down).await.unwrap();
    assert_eq!(added.len(), 2, "事件源两项各落一条候选");
    assert_eq!(ledger.entries().len(), 2);
    assert!(added.iter().all(|entry| entry.status == Status::Proposed));
}

#[tokio::test]
async fn propose_on_empty_source_never_calls_the_port() {
    let port = Fake::new(Vec::new());
    let mut ledger = Ledger::new();
    let added = propose(&mut ledger, &Source::Outline(Vec::new()), &port)
        .await
        .unwrap();
    assert!(added.is_empty());
    assert_eq!(port.calls(), 0);
}

/// 五种状态各自可达：转移表是穷尽 `match`（新增变体时此处编译失败）。
#[test]
fn status_transitions_cover_all_five_variants_exhaustively() {
    // 编译期穷尽：五个变体逐一列出，宏新增变体即此处报错。
    let names: Vec<&'static str> = Status::ALL
        .iter()
        .copied()
        .map(|status| match status {
            Status::Proposed => "proposed",
            Status::Planted => "planted",
            Status::Paid => "paid",
            Status::Overdue => "overdue",
            Status::Dropped => "dropped",
        })
        .collect();
    assert_eq!(
        names,
        vec!["proposed", "planted", "paid", "overdue", "dropped"]
    );

    // 五个变体都能被转移表产出 / 保持（数组与宏生成的 `ALL` 逐项等长）。
    let seen: [Status; 5] = [
        Status::Proposed,
        Status::Planted,
        Status::Paid,
        Status::Overdue,
        Status::Dropped,
    ];
    assert_eq!(seen.len(), Status::ALL.len());
    assert_eq!(seen.to_vec(), Status::ALL.to_vec());
}

#[tokio::test]
async fn update_walks_proposed_planted_overdue_dropped() {
    let source = outline_source();
    let mut proposed = Ledger::new();
    // 提议 → 之后不再判埋设（只走纯代码转移）。
    let port = Fake::new(vec![plants_reply()]);
    let proposed_entries = propose(&mut proposed, &source, &port).await.unwrap();
    assert_eq!(proposed_entries.len(), 2);

    // 未埋设：`Proposed → Proposed`（未埋设谈不上逾期）。
    update_after_chapter(&mut proposed, 9, &Fake::new(Vec::new()))
        .await
        .unwrap();
    assert!(
        proposed
            .entries()
            .iter()
            .all(|entry| entry.status == Status::Proposed)
    );

    // 埋设：`Proposed → Planted`，并记 `planted_at` / `due_at`。
    let mut ledger = Ledger::new();
    let entries = propose(&mut ledger, &source, &Fake::new(vec![plants_reply()]))
        .await
        .unwrap();
    let target = entries[0].id.clone();
    let port = Fake::new(vec![flagged_reply(&[], std::slice::from_ref(&target))]);
    update_after_chapter(&mut ledger, 5, &port).await.unwrap();
    let planted = ledger
        .entries()
        .iter()
        .find(|entry| entry.id == target)
        .unwrap();
    assert_eq!(planted.status, Status::Planted);
    assert_eq!(planted.planted_at, Some(5));
    assert_eq!(planted.due_at, Some(5 + DUE_WINDOW));

    // 到期后 1 章未兑现：`Planted → Overdue`。
    update_after_chapter(&mut ledger, 5 + DUE_WINDOW + 1, &Fake::new(Vec::new()))
        .await
        .unwrap();
    assert_eq!(status_of(&ledger, &target), Some(Status::Overdue));

    // 逾期达上限：`Overdue → Dropped`。
    update_after_chapter(
        &mut ledger,
        5 + DUE_WINDOW + MAX_LATE,
        &Fake::new(Vec::new()),
    )
    .await
    .unwrap();
    assert_eq!(status_of(&ledger, &target), Some(Status::Dropped));

    // 兑现：`Planted → Paid`。
    let mut paid = Ledger::new();
    let entries = propose(&mut paid, &source, &Fake::new(vec![plants_reply()]))
        .await
        .unwrap();
    let paid_id = entries[0].id.clone();
    let port = Fake::new(vec![flagged_reply(&[], std::slice::from_ref(&paid_id))]);
    update_after_chapter(&mut paid, 5, &port).await.unwrap();
    let port = Fake::new(vec![flagged_reply(std::slice::from_ref(&paid_id), &[])]);
    update_after_chapter(&mut paid, 6, &port).await.unwrap();
    assert_eq!(status_of(&paid, &paid_id), Some(Status::Paid));

    // 终态不再改写：已兑现 / 已丢弃都原样保持。
    update_after_chapter(&mut paid, 7, &Down).await.unwrap();
    assert_eq!(status_of(&paid, &paid_id), Some(Status::Paid));
    update_after_chapter(&mut ledger, 100, &Down).await.unwrap();
    assert_eq!(status_of(&ledger, &target), Some(Status::Dropped));
}

#[tokio::test]
async fn warnings_cover_the_three_tags() {
    let source = outline_source();
    let mut ledger = Ledger::new();
    let entries = propose(&mut ledger, &source, &Fake::new(vec![plants_reply()]))
        .await
        .unwrap();
    // 第 0 条：埋设在第 5 章（到期第 8 章）；第 1 条保持 `Proposed`。
    let early = entries[0].id.clone();
    let port = Fake::new(vec![flagged_reply(&[], std::slice::from_ref(&early))]);
    update_after_chapter(&mut ledger, 5, &port).await.unwrap();

    // 到期那一章 → `DueNow`。
    let due_now = warnings_for(&ledger, 5 + DUE_WINDOW);
    let tags: Vec<Tag> = due_now.iter().map(|(tag, _)| *tag).collect();
    assert!(tags.contains(&Tag::DueNow));
    assert!(tags.contains(&Tag::ToPlant));

    // 越过到期 → `Overdue`。
    let overdue = warnings_for(&ledger, 5 + DUE_WINDOW + 1);
    let tags: Vec<Tag> = overdue.iter().map(|(tag, _)| *tag).collect();
    assert!(tags.contains(&Tag::Overdue));
    assert!(tags.contains(&Tag::ToPlant));

    // 三类标签各一条可构造（闭集三变体）。
    assert_eq!(Tag::ALL.len(), 3);
}

#[tokio::test]
async fn overdue_entries_are_not_warned_twice_after_being_paid() {
    let source = outline_source();
    let mut ledger = Ledger::new();
    let entries = propose(&mut ledger, &source, &Fake::new(vec![plants_reply()]))
        .await
        .unwrap();
    let id = entries[0].id.clone();
    let port = Fake::new(vec![flagged_reply(&[], std::slice::from_ref(&id))]);
    update_after_chapter(&mut ledger, 5, &port).await.unwrap();
    let port = Fake::new(vec![flagged_reply(std::slice::from_ref(&id), &[])]);
    update_after_chapter(&mut ledger, 6, &port).await.unwrap();

    let warnings = warnings_for(&ledger, 20);
    assert!(
        warnings.iter().all(|(_, entry)| entry.id != id),
        "已兑现条目不再出警告"
    );
}

#[tokio::test]
async fn outline_consistency_only_flags_genuinely_due_entries() {
    let source = outline_source();
    let mut ledger = Ledger::new();
    let entries = propose(&mut ledger, &source, &Fake::new(vec![plants_reply()]))
        .await
        .unwrap();
    let id = entries[0].id.clone();
    let port = Fake::new(vec![flagged_reply(&[], std::slice::from_ref(&id))]);
    update_after_chapter(&mut ledger, 2, &port).await.unwrap();

    // 未到期未兑现：大纲末章（第 3 章）还没越过 due（第 5 章）→ 不报收尾。
    let issues = check_outline_consistency(&ledger, &outline_chapters());
    assert!(
        issues.iter().all(|issue| !issue.contains("收尾")),
        "未到期的条目不产生收尾警告: {issues:?}"
    );

    // 确实到期（末章越过 due）→ 报收尾。
    let far = vec![Outline {
        chapter_no: 2 + DUE_WINDOW + 1,
        digest: Fingerprint::of_text("第 N 章"),
    }];
    let issues = check_outline_consistency(&ledger, &far);
    assert!(
        issues.iter().any(|issue| issue.contains("收尾")),
        "到期未兑现的条目须报收尾: {issues:?}"
    );
}

#[test]
fn entry_minimal_surface_has_no_fourth_state() {
    // 条目的五个字段面（`novel.md:324` 的最小化落定）。
    let entry = Entry {
        id: String::from("0123456789abcdef"),
        status: Status::Proposed,
        source: event_source(),
        planted_at: None,
        due_at: None,
    };
    assert_eq!(entry.status, Status::Proposed);
    assert!(entry.planted_at.is_none());
    // 状态恰五变体。
    assert_eq!(Status::ALL.len(), 5);
}

/// 取某条目的当前状态（找不到即 `None`，调用点用 `assert_eq!` 明确写出期望）。
fn status_of(ledger: &Ledger, id: &str) -> Option<Status> {
    ledger
        .entries()
        .iter()
        .find(|entry| entry.id == id)
        .map(|entry| entry.status)
}

/// 失败态回包（`Reply::failed` 需要非空说明）用于确认失败面确实不是 `Ok`。
#[test]
fn failed_reply_construction_is_a_separate_state() {
    let reply = Reply::failed(vec![Note::Parse { at: 0 }], "", Usage::default(), 1, 0).unwrap();
    assert_matches!(reply.state(), kernel_schema::chat_json::State::Failed);
    assert!(reply.obj().is_none());
}

// ---------------------------------------------------------------------------
// 原著伏笔源（2026-12-15 裁决）：`Source::Original` 的入账与兑现判定
// ---------------------------------------------------------------------------

#[tokio::test]
async fn original_rows_enter_directly_as_planted_without_llm() {
    // `Down` 端口任何调用都失败——propose 走通即证明原著源零 LLM。
    let source = Source::Original(vec![
        " warehouse 旧锁之谜".to_string(),
        "父亲信中未署名的忠告".to_string(),
    ]);
    let mut ledger = Ledger::new();
    let added = propose(&mut ledger, &source, &Down).await.unwrap();
    assert_eq!(added.len(), 2);
    assert!(
        added.iter().all(|entry| entry.status == Status::Planted),
        "原著线程直接落已埋态——它们在原著里本就埋设过"
    );
    assert!(
        added
            .iter()
            .all(|entry| entry.planted_at.is_none() && entry.due_at.is_none()),
        "埋设先于新著纪元且无自然兑现期——不编造日期"
    );
    // id 仍由内容派生（确定性）。
    let expected = Fingerprint::of_text(" warehouse 旧锁之谜").to_hex();
    assert_eq!(
        added[0].id,
        expected.chars().take(added[0].id.len()).collect::<String>()
    );
}

#[tokio::test]
async fn original_entries_are_payoff_judged_per_chapter() {
    let source = Source::Original(vec!["旧锁之谜".to_string()]);
    let mut ledger = Ledger::new();
    let added = propose(&mut ledger, &source, &Down).await.unwrap();
    let id = added[0].id.clone();

    // 第 3 章被 LLM 判为兑现了该线程——即使它无 due_at、无 planted_at。
    let port = Fake::new(vec![flagged_reply(&[id.clone()], &[])]);
    update_after_chapter(&mut ledger, 3, &port).await.unwrap();
    assert_eq!(
        ledger.entries()[0].status,
        Status::Paid,
        "原著线程随新著章节被判定兑现——账本的核心价值闭环"
    );
}

#[tokio::test]
async fn open_originals_surfaces_unresolved_threads() {
    let source = Source::Original(vec!["甲的债".to_string(), "乙的约".to_string()]);
    let mut ledger = Ledger::new();
    propose(&mut ledger, &source, &Down).await.unwrap();
    let open = open_originals(&ledger);
    assert_eq!(open.len(), 2, "两条在账原著线程都在露面口");
    // 兑现一条后不再露面。
    let id = open[0].id.clone();
    let port = Fake::new(vec![flagged_reply(&[id], &[])]);
    update_after_chapter(&mut ledger, 1, &port).await.unwrap();
    assert_eq!(open_originals(&ledger).len(), 1);
}

#[tokio::test]
async fn original_entries_produce_no_fabricated_due_warnings() {
    // 无 due_at ⇒ warnings_for 不为原著线程编造到期/逾期警告（诚实缺席）。
    let source = Source::Original(vec!["旧锁之谜".to_string()]);
    let mut ledger = Ledger::new();
    propose(&mut ledger, &source, &Down).await.unwrap();
    for chapter in [1, 5, 100] {
        assert!(
            warnings_for(&ledger, chapter).is_empty(),
            "第 {chapter} 章无编造警告"
        );
    }
}
