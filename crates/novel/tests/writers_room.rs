//! `novel::writers_room` 的验收：意见 id 由角色与问题内容派生（同输入两次调用逐字相等）、
//! `must_respond` 只留 critical / error、`revision_instruction` 逐条不合并、`summarize` 把未决单列。

#![expect(clippy::unwrap_used, reason = "测试")]
#![expect(clippy::expect_used, reason = "测试")]
#![expect(clippy::panic, reason = "断言失败即 panic（含 assert_matches 宏展开）")]

use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use kernel_schema::chat_json::{Reply, Usage};
use kernel_schema::consts::Model;
use kernel_schema::port::{Ctx, Kind, Loud, Port, Request};
use kernel_schema::{Digest, chat_json};
use narrative_sim::narrator::{Draft, State};
use serde_json::{Value, json};
use support::assert_matches;

use novel::writers_room::{
    Opinion, Role, Severity, Summary, must_respond, review, revision_instruction, summarize,
};

/// 假端口：结构化出口恒回固定载荷（或恒硬失败），并计数调用次数、记录被问到的位点。
struct Fake {
    /// 结构化出口的应答。
    reply: Box<dyn Fn() -> Result<Reply, Loud> + Send + Sync>,
    /// 结构化出口的调用次数。
    calls: AtomicU32,
    /// 被问到的位点序列。
    sites: Mutex<Vec<Model>>,
}

impl std::fmt::Debug for Fake {
    /// 手写实现：应答闭包不带 `Debug`。
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Fake")
            .field("calls", &self.calls)
            .finish_non_exhaustive()
    }
}

impl Fake {
    /// 新夹具：应答恒为给定的结构化载荷。
    fn ok(payload: Value) -> Self {
        Self {
            reply: Box::new(move || {
                Ok(Reply::ok(
                    serde_json::value::to_raw_value(&payload).unwrap(),
                    String::new(),
                    Usage::default(),
                    1,
                    1,
                    Vec::new(),
                ))
            }),
            calls: AtomicU32::new(0),
            sites: Mutex::new(Vec::new()),
        }
    }

    /// 新夹具：结构化出口恒硬失败。
    fn loud() -> Self {
        Self {
            reply: Box::new(|| {
                Err(Loud {
                    kind: Kind::LlmUnauthorized,
                    note: String::from("文风官位点不可用"),
                })
            }),
            calls: AtomicU32::new(0),
            sites: Mutex::new(Vec::new()),
        }
    }

    /// 已发生的调用次数。
    fn calls(&self) -> u32 {
        self.calls.load(Ordering::SeqCst)
    }

    /// 被问到的位点序列。
    fn sites(&self) -> Vec<Model> {
        match self.sites.lock() {
            Ok(row) => row.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        }
    }
}

impl Port for Fake {
    /// 结构化出口：计数 + 记录位点 + 回固定应答。
    async fn chat_json(&self, req: &Request, _ctx: &Ctx<'_>) -> Result<Reply, Loud> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        match self.sites.lock() {
            Ok(mut row) => row.push(req.kind),
            Err(poisoned) => poisoned.into_inner().push(req.kind),
        }
        (self.reply)()
    }

    /// 文本出口：本模块不调用（裁决只走结构化出口）。
    async fn chat_text(&self, _req: &Request, _ctx: &Ctx<'_>) -> Result<String, Loud> {
        panic!("writers_room 不得走 chat_text");
    }

    /// 选择出口：本模块不调用。
    async fn chat_select(&self, _req: &Request, _ctx: &Ctx<'_>) -> Result<Option<usize>, Loud> {
        panic!("writers_room 不得走 chat_select");
    }
}

/// 一章草稿：九字段闭集，正文非空、章名齐备、无丢弃行。
fn chapter() -> Draft {
    Draft {
        state: State::Composed,
        title: String::from("第三回"),
        tldr: String::from("甲在庭中陈述。"),
        body: String::from("甲推门而入，乙抬头。"),
        asides: Vec::new(),
        whisper_options: Vec::new(),
        window_no: 3,
        cut_digest: Digest::of_text("窗口内容"),
        dropped: 0,
    }
}

/// 文风官的两条 critical 应答：用于「两条批评意见各出一条回应」的用例。
fn two_critical() -> Value {
    json!({
        "opinions": [
            { "severity": "critical", "issue": "整段句式模板化，句长几乎一致" },
            { "severity": "critical", "issue": "结尾反复使用同一种收束腔调" }
        ]
    })
}

/// 文风官的一条 warn + 一条 info：用于「只留 critical / error」的筛除面。
fn warn_and_info() -> Value {
    json!({
        "opinions": [
            { "severity": "warn", "issue": "两处比喻密度偏高" },
            { "severity": "info", "issue": "标点以顿号为主，可留意" }
        ]
    })
}

#[tokio::test]
async fn review_ids_are_derived_from_role_and_issue() {
    let fake = Fake::ok(two_critical());
    let chapter = chapter();
    let persona = vec![String::from("人格官：甲的沉默与其设定不符")];
    let style = vec![String::from("文风官：转场句过于整齐")];

    let first = review(&chapter, &chapter.body, &persona, &style, &fake).await;
    let second = review(&chapter, &chapter.body, &persona, &style, &fake).await;

    assert_eq!(
        first, second,
        "同一 (chapter, prose, persona, style) 两次调用逐字相等"
    );
    let first_ids: Vec<&String> = first.iter().map(|row| &row.id).collect();
    let second_ids: Vec<&String> = second.iter().map(|row| &row.id).collect();
    assert_eq!(first_ids, second_ids, "意见 id 逐字相等");
    assert_eq!(fake.calls(), 2, "每次都恰一次结构化调用");
    assert_eq!(fake.sites(), vec![Model::ChaptersReflection; 2]);
}

#[tokio::test]
async fn review_order_is_facts_then_persona_then_style() {
    let fake = Fake::ok(json!({ "opinions": [] }));
    let persona = vec![String::from("人格官：甲的沉默与其设定不符")];
    let style = vec![String::from("文风官：转场句过于整齐")];
    let chapter = chapter();
    let opinions = review(&chapter, &chapter.body, &persona, &style, &fake).await;
    let roles: Vec<Role> = opinions.iter().map(|row| row.role).collect();
    assert_eq!(
        roles,
        vec![Role::Persona, Role::Style],
        "事实官本章无意见，意见序为 人格官 → 文风官"
    );
}

#[tokio::test]
async fn review_empty_body_is_critical_from_facts() {
    let fake = Fake::ok(json!({ "opinions": [] }));
    let mut chapter = chapter();
    chapter.body = String::from("   ");
    let opinions = review(&chapter, &chapter.body, &[], &[], &fake).await;
    assert_matches!(
        opinions.first(),
        Some(Opinion {
            role: Role::Facts,
            severity: Severity::Critical,
            ..
        })
    );
    assert_eq!(fake.calls(), 0, "空正文不发请求");
}

#[tokio::test]
async fn must_respond_keeps_only_critical_and_error() {
    let fake = Fake::ok(warn_and_info());
    let persona = vec![String::from("人格官：甲的沉默与其设定不符")];
    let chapter = chapter();
    let opinions = review(&chapter, &chapter.body, &persona, &[], &fake).await;
    // 人格官项是 Error，文风官两项是 warn / info。
    assert_eq!(opinions.len(), 3);
    let required = must_respond(&opinions);
    assert_eq!(required.len(), 1, "warn / info 被筛掉");
    assert_matches!(required.first(), Some(row) if row.severity == Severity::Error);
    assert!(required.iter().all(|row| row.severity.needs_response()));
}

#[tokio::test]
async fn revision_instruction_lists_each_critical_separately() {
    let fake = Fake::ok(two_critical());
    let chapter = chapter();
    let opinions = review(&chapter, &chapter.body, &[], &[], &fake).await;
    let required = must_respond(&opinions);
    assert_eq!(required.len(), 2, "两条 critical 都进必答清单");

    let text = revision_instruction(&opinions).expect("有必答项即有指令");
    assert!(text.contains("(1)"), "第一条独立编号：{text}");
    assert!(text.contains("(2)"), "第二条独立编号：{text}");
    let first_issue = &required.first().expect("有第一条").issue;
    let second_issue = &required.get(1).expect("有第二条").issue;
    assert!(text.contains(first_issue.as_str()));
    assert!(text.contains(second_issue.as_str()));
    assert!(text.contains("不得遗漏或合并"));
}

#[test]
fn revision_instruction_is_none_without_required_items() {
    let opinions = vec![
        opinion(Role::Style, Severity::Warn, "两处比喻密度偏高"),
        opinion(Role::Persona, Severity::Info, "标点以顿号为主"),
    ];
    assert!(
        revision_instruction(&opinions).is_none(),
        "无可回应项即放行"
    );
}

#[test]
fn summarize_lists_pending_separately() {
    let critical = opinion(Role::Facts, Severity::Critical, "正文为空");
    let mild = opinion(Role::Style, Severity::Warn, "两处比喻密度偏高");
    let first_round = vec![critical.clone(), mild];
    let pending = vec![critical.clone()];

    let Summary {
        resolved,
        unresolved,
    } = summarize(&[first_round], &pending);
    assert!(resolved.is_empty(), "唯一必答项仍待回应，故无已决项");
    assert_eq!(unresolved, pending, "未决项原样单列");

    let settled = summarize(&[vec![critical]], &[]);
    assert_eq!(settled.resolved.len(), 1, "未决清单为空即已决");
    assert!(settled.unresolved.is_empty());
}

#[tokio::test]
async fn review_hard_failure_becomes_an_error_opinion() {
    let fake = Fake::loud();
    let chapter = chapter();
    let opinions = review(&chapter, &chapter.body, &[], &[], &fake).await;
    assert_eq!(fake.calls(), 1);
    assert_matches!(
        opinions.first(),
        Some(Opinion {
            role: Role::Style,
            severity: Severity::Error,
            ..
        })
    );
    assert_eq!(
        must_respond(&opinions).len(),
        1,
        "裁决没跑成必须进必答清单，不得当成通过"
    );
}

/// 由公开面造一条意见（仅供本文件的筛除面用例）。
fn opinion(role: Role, severity: Severity, issue: &str) -> Opinion {
    Opinion {
        id: format!("{}:{}", role.as_str(), issue.len()),
        role,
        severity,
        issue: issue.to_string(),
    }
}

/// 假端口的固定应答走 [`Reply::ok`]（成功态），不落失败面。
#[test]
fn fake_reply_is_ok_state() {
    let fake = Fake::ok(two_critical());
    let reply = (fake.reply)().unwrap();
    assert_eq!(reply.state(), chat_json::State::Ok);
}
