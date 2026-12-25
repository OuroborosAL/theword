//! `tasks` 四个调用点的测试入口：人格核验 / 分块修订 / 意象任务注册 / 说话人批判。
//!
//! 全程零 HTTP：结构化出口由测试内的脚本化假端口（`kernel_schema::port::Port` 的自建实现）
//! 与工作区夹具 `narrative_core::minigen_example::Fake` 驱动。
#![expect(clippy::unwrap_used, reason = "测试")]

use std::collections::VecDeque;
use std::sync::Mutex;

use kernel_schema::Model;
use kernel_schema::chat_json::{Note, Reply, State, Usage};
use kernel_schema::consts::OWNED_BY_CORE;
use kernel_schema::material_pack::Persona;
use kernel_schema::port::{Ctx, Kind, Loud, Port, Request as PortRequest};
use narrative_core::tasks::batched::Fail;
use narrative_core::tasks::overrides::{self, Args, ENTRIES, Utterance};
use narrative_core::tasks::psyche::{self, Category, Request as PsycheRequest};
use narrative_core::tasks::{
    TASK_TABLE, attribute_speakers_batch, revise_chunked, run_task, sys_prompt,
};
use serde_json::json;
use support::assert_matches;

/// 脚本化假端口：按脚本逐次返回结果体，并记录收到的请求。
#[derive(Debug)]
struct Scripted {
    /// 收到的请求（逐次记录）。
    requests: Mutex<Vec<PortRequest>>,
    /// 脚本（逐次弹出）。
    replies: Mutex<VecDeque<Result<Reply, Loud>>>,
}

impl Scripted {
    /// 新假端口：脚本按调用顺序弹出。
    fn new(replies: Vec<Result<Reply, Loud>>) -> Self {
        Self {
            requests: Mutex::new(Vec::new()),
            replies: Mutex::new(replies.into()),
        }
    }

    /// 已收到的请求。
    fn requests(&self) -> Vec<PortRequest> {
        self.requests.lock().unwrap().clone()
    }
}

impl Port for Scripted {
    /// 结构化出口：记录请求后按脚本返回；脚本用尽 ⇒ 返回空正文的 `Ok` 态。
    async fn chat_json(&self, req: &PortRequest, _ctx: &Ctx<'_>) -> Result<Reply, Loud> {
        self.requests.lock().unwrap().push(req.clone());
        let next = {
            let mut replies = self.replies.lock().unwrap();
            replies.pop_front()
        };
        match next {
            Some(reply) => reply,
            None => Ok(ok_reply(json!({ "text": "" }))),
        }
    }

    /// 文本出口：本件不使用。
    async fn chat_text(&self, _req: &PortRequest, _ctx: &Ctx<'_>) -> Result<String, Loud> {
        Ok(String::new())
    }

    /// 选择出口：无命中。
    async fn chat_select(&self, _req: &PortRequest, _ctx: &Ctx<'_>) -> Result<Option<usize>, Loud> {
        Ok(None)
    }
}

/// `Ok` 态结果体。
fn ok_reply(value: serde_json::Value) -> Reply {
    let obj = serde_json::value::to_raw_value(&value).unwrap();
    Reply::ok(obj, String::new(), Usage::default(), 1, 1, Vec::new())
}

/// `Failed` 态结果体（解析失败）。
fn failed_reply() -> Reply {
    Reply::failed(
        vec![Note::Parse { at: 0 }],
        String::new(),
        Usage::default(),
        1,
        0,
    )
    .unwrap()
}

/// 一份最小画像。
fn sample_persona() -> Persona {
    Persona {
        freud_id: String::from("柳娘"),
        freud_core_conflict: String::from("守密与复仇"),
        freud_defenses: vec![String::from("合理化")],
        jung_archetype: String::from("女武士"),
        jung_individuation_stage: String::from("第三阶段"),
        consistency_rules: vec![String::from("不说自己没做过的事")],
        freud_superego: None,
        jung_shadow: None,
    }
}

/// 人格核验：位点走 `Port::chat_json`、恰一次调用、返回体是九字段闭集、结论按三分类解析。
#[tokio::test]
async fn psyche_run_calls_chat_json_once_and_parses_categories() {
    let persona = sample_persona();
    let reply = ok_reply(json!({
        "consistent": false,
        "violations": [
            { "category": "fact", "rule": "不说自己没做过的事", "evidence": "她说自己没来过。" }
        ]
    }));
    let port = Scripted::new(vec![Ok(reply)]);

    let req = PsycheRequest {
        name: "柳娘",
        psyche: &persona,
        text: "柳娘说她没来过。",
    };
    let outcome = psyche::run(&port, &req).await.unwrap();

    // 恰一次结构化调用。
    let requests = port.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].kind, Model::ConstructionPsychoanalyticScreen);
    assert!(requests[0].user.contains("柳娘"));
    assert!(requests[0].user.contains("不说自己没做过的事"));

    // 结论与三分类。
    assert!(!outcome.consistent);
    assert_eq!(outcome.violations.len(), 1);
    assert_eq!(outcome.violations[0].category, Category::Fact);
    assert_eq!(outcome.violations[0].evidence, "她说自己没来过。");

    // `Category` 只有三变体且 `match` 穷尽。
    match outcome.violations[0].category {
        Category::Fact => {}
        Category::Trait => {}
        Category::WorldRule => {}
    }
}

/// 人格核验：解析失败落 `State::Failed`，不落「字典或空值」的兜底结论。
#[tokio::test]
async fn psyche_run_reports_parse_failure_instead_of_empty_outcome() {
    let persona = sample_persona();
    let reply = failed_reply();
    assert_eq!(reply.state(), State::Failed);
    let port = Scripted::new(vec![Ok(reply)]);

    let req = PsycheRequest {
        name: "柳娘",
        psyche: &persona,
        text: "柳娘说她没来过。",
    };
    let result = psyche::run(&port, &req).await;
    assert_matches!(result, Err(psyche::Error::Loud(_)));
}

/// 人格核验：走本地 `Scripted` 假端口（零 HTTP；`minigen_example` 已归档）。
#[tokio::test]
async fn psyche_run_with_minigen_fake() {
    let persona = sample_persona();
    let fake = Scripted::new(vec![Ok(ok_reply(
        json!({ "consistent": true, "violations": [] }),
    ))]);
    let req = PsycheRequest {
        name: "赵生",
        psyche: &persona,
        text: "天要塌了。",
    };
    let outcome = psyche::run(&fake, &req).await.unwrap();
    assert!(outcome.consistent);
    assert!(outcome.violations.is_empty());
}

/// 结果体是 `Reply` 九字段闭集。
#[test]
fn reply_is_nine_field_closed_set() {
    let reply = ok_reply(json!({ "text": "一轮红月。" }));
    let value = serde_json::to_value(&reply).unwrap();
    let fields = value.as_object().unwrap();
    assert_eq!(fields.len(), 9);
}

/// 分块修订：输入永不截断（每块送进模型的文本与该块原文逐字节相等）。
#[tokio::test]
async fn revise_chunked_sends_each_chunk_verbatim() {
    let prose = "第一段。第二段。第三段。";
    let port = Scripted::new(vec![
        Ok(ok_reply(json!({ "text": "改写后的第一段。" }))),
        Ok(ok_reply(json!({ "text": "改写后的第二段。" }))),
        Ok(ok_reply(json!({ "text": "改写后的第三段。" }))),
    ]);

    let result = revise_chunked(&port, prose, "润色", 4).await.unwrap();

    let requests = port.requests();
    assert_eq!(requests.len(), 3);
    for (req, chunk) in requests.iter().zip(["第一段。", "第二段。", "第三段。"]) {
        assert_eq!(req.user, chunk);
        assert_eq!(req.user.chars().count(), chunk.chars().count());
        assert!(req.system.contains("润色"));
    }
    assert!(result.failed_chunks.is_empty());
    assert_eq!(result.kept_chunks, vec![0, 1, 2]);
    assert_eq!(
        result.text,
        "改写后的第一段。改写后的第二段。改写后的第三段。"
    );
}

/// 分块修订：某块被截断时该块保留原文（与输入逐字节相等），且失败不 `Err`。
#[tokio::test]
async fn revise_chunked_keeps_original_text_of_truncated_chunk() {
    let prose = "第一段。第二段。第三段。";
    let port = Scripted::new(vec![
        Ok(ok_reply(json!({ "text": "改写后的第一段。" }))),
        Ok(ok_reply(json!({ "text": "" }))),
        Ok(ok_reply(json!({ "text": "改写后的第三段。" }))),
    ]);

    let result = revise_chunked(&port, prose, "润色", 4).await.unwrap();

    assert_eq!(result.failed_chunks.len(), 1);
    assert_eq!(result.failed_chunks[0].0, 1);
    assert_eq!(result.failed_chunks[0].1, Fail::Truncated);
    assert_eq!(result.kept_chunks, vec![0, 2]);
    // 失败块保留原文：与输入逐字节相等。
    assert_eq!(result.text, "改写后的第一段。第二段。改写后的第三段。");
    assert!(result.text.contains("第二段。"));
}

/// 分块修订：某块调用失败时该块保留原文，失败不 `Err`。
#[tokio::test]
async fn revise_chunked_records_llm_failure_without_err() {
    let port = Scripted::new(vec![Err(Loud {
        kind: Kind::JsonCallError,
        note: String::from("boom"),
    })]);

    let result = revise_chunked(&port, "短短。", "润色", 3).await.unwrap();

    assert_eq!(result.failed_chunks.len(), 1);
    assert_eq!(result.failed_chunks[0].0, 0);
    assert_eq!(result.failed_chunks[0].1, Fail::LlmFailed);
    assert_eq!(result.text, "短短。");
}

/// 意象任务注册：注册表只承载**核心侧自持位点**，每个位点都有非空提示词。
#[test]
fn task_table_covers_the_core_owned_kinds_with_non_empty_prompts() {
    // 注册表位点集 == 核心侧自持位点集（§1.6 D10）。
    assert_eq!(ENTRIES.len(), OWNED_BY_CORE.len());
    for kind in OWNED_BY_CORE {
        assert!(
            ENTRIES.iter().any(|(entry, _)| entry == kind),
            "核心侧位点 {kind:?} 未登记"
        );
        let prompt = sys_prompt(*kind).unwrap_or_default();
        assert!(!prompt.is_empty(), "位点 {kind:?} 的提示词为空");
    }
    for (kind, _) in ENTRIES {
        assert!(
            OWNED_BY_CORE.contains(kind),
            "位点 {kind:?} 不由本注册表承载"
        );
    }
    // 签名断言：形参集恰为 `(kind: Model)`，没有 fallback 形参。
    let dispatch: fn(Model) -> Option<String> = sys_prompt;
    assert!(dispatch(Model::QuoteSpeaker).is_some());
    // 结构化契约的位点走各自专属派发口，不进 `run_task` 的派发表。
    assert!(!TASK_TABLE.contains_key(&Model::QuoteSpeaker));
    assert!(!TASK_TABLE.contains_key(&Model::TriggerShape));
    assert_eq!(
        TASK_TABLE.len(),
        OWNED_BY_CORE.len() - 2,
        "派发表只收自由文本契约的位点"
    );
}

/// 非核心侧位点：注册表不承载，取不到提示词，也**没有兜底文案**。
#[test]
fn non_core_kinds_are_not_carried_by_this_registry() {
    for kind in [
        Model::JudgeClassify,
        Model::JudgeCause,
        Model::JudgeConsequences,
        Model::JudgeAgency,
        Model::ConstructionProfileConsistency,
        Model::ConstructionRelationDynamics,
        Model::ConstructionIdentityBatch,
        Model::ConstructionIdentitySingle,
        Model::PolishRewrite,
        Model::NarratorChapter,
        Model::LacanPrimaryImage,
        // 第三轮拆位点的产物：这些任务各有自己的位点，不再借核心侧注册表的位点。
        Model::PersonaPatch,
        Model::BaselineDerive,
        Model::ReviewLink,
        Model::ReviewRelation,
        Model::ReviewDefense,
    ] {
        assert!(
            sys_prompt(kind).is_none(),
            "位点 {kind:?} 不由本注册表承载，却取到了提示词"
        );
    }
}

/// 意象任务派发：`run_task` 是唯一进注册表的派发口，提示词取自注册表。
#[tokio::test]
async fn run_task_dispatches_through_the_registry() {
    let port = Scripted::new(vec![Ok(ok_reply(json!({ "text": "一轮红月。" })))]);
    let args = Args {
        kind: Model::ConstructionInsight,
        text: String::from("守夜人手上的旧灯"),
    };

    let outcome = run_task(&port, Model::ConstructionInsight, &args)
        .await
        .unwrap();
    assert_eq!(outcome.text, "一轮红月。");

    let requests = port.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].kind, Model::ConstructionInsight);
    assert_eq!(requests[0].user, args.text);
    let prompt = sys_prompt(Model::ConstructionInsight).unwrap_or_default();
    assert!(requests[0].system.contains(&prompt));
    // 自由文本契约的位点发该契约自带的 schema 字面（回包面是正文串）。
    let schema = requests[0].schema_json.clone().unwrap_or_default();
    assert!(schema.contains("\"text\""));
}

/// 结构化契约的位点不进 `run_task` 的派发表（各自走专属派发口）。
#[tokio::test]
async fn run_task_refuses_structured_kinds() {
    let port = Scripted::new(vec![]);
    let args = Args {
        kind: Model::QuoteSpeaker,
        text: String::from("「我不曾到过这里。」"),
    };
    let result = run_task(&port, Model::QuoteSpeaker, &args).await;
    assert_matches!(result, Err(overrides::Error::UnknownKind { .. }));
    assert!(port.requests().is_empty());
}

/// 说话人批判：返回的判定条数等于入参条数。
#[tokio::test]
async fn attribute_speakers_batch_returns_one_verdict_per_item() {
    let group = vec![
        Utterance {
            text: String::from("「我不曾到过这里。」"),
            candidates: vec![String::from("柳娘"), String::from("赵生")],
        },
        Utterance {
            text: String::from("「天要塌了。」"),
            candidates: vec![String::from("赵生")],
        },
    ];
    let persons = vec![String::from("柳娘"), String::from("赵生")];
    let rel_ctx = vec![String::from("同门")];
    let port = Scripted::new(vec![
        Ok(ok_reply(json!({ "speaker": "柳娘", "confidence": 0.9 }))),
        Ok(ok_reply(json!({ "speaker": "赵生", "confidence": 0.4 }))),
    ]);

    let verdicts = attribute_speakers_batch(&port, &group, &persons, &rel_ctx)
        .await
        .unwrap();

    assert_eq!(verdicts.len(), group.len());
    assert_eq!(verdicts[0].item, 0);
    assert_eq!(verdicts[0].speaker, "柳娘");
    assert_eq!(verdicts[1].item, 1);
    assert_eq!(verdicts[1].speaker, "赵生");
    assert_eq!(verdicts[1].confidence, 0.4);

    // 位点是引语说话人归属的专属位点（`quote.speaker`），回包面是说话人与置信度。
    let requests = port.requests();
    assert_eq!(requests.len(), 2);
    for request in &requests {
        assert_eq!(request.kind, Model::QuoteSpeaker);
        let schema = request.schema_json.clone().unwrap_or_default();
        assert!(schema.contains("\"speaker\""));
        assert!(schema.contains("\"confidence\""));
    }
}
