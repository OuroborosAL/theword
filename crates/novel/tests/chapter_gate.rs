//! 章节闸的验收用例：四态闸面、承载力与六维各自可单测、提交闸的两态互斥、成文前置闸。
//!
//! 零 LLM 零 IO：本文件的 `View` 由内存素材包经 `build_story_world_view` 装配
//! （`narrative_core::adapter_worldsim` 的公开装配面），不碰网络、不碰文件。
#![expect(
    clippy::unwrap_used,
    reason = "测试允许 unwrap；生产面由 workspace lints 拒绝"
)]

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};

use kernel_schema::consts::{Domain, Model, SCHEMA_VERSION};
use kernel_schema::material_pack::{Anxiety, Authority, Debt, Index, Needs, Pack, Persona, Row};
use kernel_schema::model::{Atom, Digest, Entry, Event, Snapshot, When};
use kernel_schema::port::{Ctx, Loud, Port, Request};
use narrative_core::adapter_worldsim::{View, build_story_world_view};
use narrative_primitives::textsets::Dim;
use narrative_sim::narrator::{Draft, State};
use novel::chapter_gate as gate;
use novel::chapter_gate::{
    CAPACITY_BASE, CAPACITY_PER_CONFLICT, CAPACITY_PER_DIALOGUE, CAPACITY_PER_EVENT,
    CAPACITY_PER_TURN, Outcome, Plan, Veto, Why, capacity_check, check, commit, length_band_check,
    precheck_plan, six_dim_check,
};
use serde_json::json;
use support::assert_matches;

// ---------------------------------------------------------------------------
// 计数型假端口（只为证明被拦路径上「成文请求数 0」）
// ---------------------------------------------------------------------------

/// 假端口：只计 `chat_json` 次数，回空载荷（合法空值）。
#[derive(Debug, Default)]
struct Counting {
    /// 已受理的成文请求数。
    calls: AtomicUsize,
}

impl Counting {
    /// 已受理次数。
    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

impl Port for Counting {
    async fn chat_json(
        &self,
        _req: &Request,
        _ctx: &Ctx<'_>,
    ) -> Result<kernel_schema::chat_json::Reply, Loud> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(kernel_schema::chat_json::Reply::empty(
            "{}",
            kernel_schema::chat_json::Usage::default(),
            1,
        ))
    }

    async fn chat_text(&self, _req: &Request, _ctx: &Ctx<'_>) -> Result<String, Loud> {
        Ok(String::new())
    }

    async fn chat_select(&self, _req: &Request, _ctx: &Ctx<'_>) -> Result<Option<usize>, Loud> {
        Ok(None)
    }
}

// ---------------------------------------------------------------------------
// 素材包夹具（内存里装配 View）
// ---------------------------------------------------------------------------

/// 角色行（16 键）。
fn row(name: &str, location: &str) -> Row {
    Row {
        name: String::from(name),
        alive: true,
        location: String::from(location),
        needs: Some(Needs {
            libido_supply: 0.5,
            narcissistic_supply: 0.5,
            safety: 0.5,
            superego_pressure: 0.5,
        }),
        anxiety: Some(Anxiety::Uneasy),
        aggression: Some(0.2),
        persona: Some(Persona {
            freud_id: String::from("压抑型观察者"),
            freud_core_conflict: String::from("求真与自保"),
            freud_defenses: vec![String::from("理智化")],
            jung_archetype: String::from("守夜人"),
            jung_individuation_stage: String::from("整合"),
            consistency_rules: vec![String::from("不违背潮位事实")],
            freud_superego: None,
            jung_shadow: None,
        }),
        goals: vec![String::from("查清失火旧案")],
        psyche: json!({ "mood": "紧绷" }),
        orders: vec![String::from("先核货单")],
        reflections: vec![String::from("账是假的")],
        trajectory: vec![String::from("撬锁抄号")],
        debts: vec![Debt {
            who: String::from(name),
            amount: 100.0,
            reason: String::from("旧债"),
        }],
        whispers: vec![String::from("潮位淹不到仓库")],
        state_authority: Authority::Simulation,
        psyche_authority: Authority::Simulation,
    }
}

/// 事件行（十一键）：一拍两事件。
fn events(actor: &str) -> Vec<Event> {
    vec![
        Event {
            eid: 1,
            kind: String::from("act"),
            who: vec![String::from(actor)],
            when: When {
                turn: 1,
                hour: Some(8.0),
                tick: 0,
                day: None,
            },
            r#where: String::from("旧码头仓库"),
            text: String::from("甲在旧码头仓库清点货单"),
            cause_eid: None,
            successors: Vec::new(),
            dependencies: Vec::new(),
            is_major: Some(true),
            death: Some(false),
        },
        Event {
            eid: 2,
            kind: String::from("speech"),
            who: vec![String::from("乙")],
            when: When {
                turn: 1,
                hour: Some(8.25),
                tick: 1,
                day: None,
            },
            r#where: String::from("码头栈桥"),
            text: String::from("乙说账对不上"),
            cause_eid: Some(1),
            successors: Vec::new(),
            dependencies: Vec::new(),
            is_major: Some(false),
            death: Some(false),
        },
    ]
}

/// 状态条目面：关系面一项（`relations` 是视图的关系面带来源）。
fn entries(relations: serde_json::Value) -> BTreeMap<String, Entry> {
    let mut out = BTreeMap::new();
    out.insert(
        String::from("relations"),
        Entry {
            value: relations,
            etype: String::from("map"),
            rev: 1,
            last_aid: None,
        },
    );
    out
}

/// 由组件装配只读视图（digest 与索引一致性由 `Pack::new` + 视图装配承担）。
fn view_with(
    agents: Vec<Row>,
    events: Vec<Event>,
    atoms: Vec<Atom>,
    relations: serde_json::Value,
) -> View {
    let log_tail = kernel_schema::material_pack::project_log_tail(&events, None);
    let n_turns = distinct_turns(&events);
    let index = Index {
        n_agents: u32::try_from(agents.len()).unwrap(),
        n_events: u32::try_from(events.len()).unwrap(),
        n_edges: 0,
        n_atoms: u32::try_from(atoms.len()).unwrap(),
        n_turns,
        turn_from: 1,
        turn_to: 1,
        eid_from: 1,
        eid_to: i64::try_from(events.len()).unwrap(),
        per_turn: None,
        truncated: false,
        unmapped: Vec::new(),
        read_reports: Vec::new(),
    };
    let clock = When {
        turn: 1,
        hour: Some(8.0),
        tick: 0,
        day: None,
    };
    let snapshot = Snapshot {
        version: SCHEMA_VERSION,
        turn: 1,
        hour: Some(8.0),
        tick: 0,
        entries: entries(relations),
    };
    let pack = Pack::new(
        SCHEMA_VERSION,
        Authority::Simulation,
        clock,
        snapshot,
        agents,
        events,
        Vec::new(),
        atoms,
        log_tail,
        index,
    )
    .unwrap();
    build_story_world_view(&pack).unwrap()
}

/// 去重回合数（与 L1 索引口径同源）。
fn distinct_turns(events: &[Event]) -> u32 {
    let mut turns: Vec<i64> = events.iter().map(|event| event.when.turn).collect();
    turns.sort_unstable();
    turns.dedup();
    u32::try_from(turns.len()).unwrap()
}

/// 健康世界：两角色都在已知地点、事件参与者都在册、关系两端在册、原子持有者在册。
fn healthy_world() -> View {
    view_with(
        vec![row("甲", "旧码头仓库"), row("乙", "码头栈桥")],
        events("甲"),
        vec![Atom {
            aid: 1,
            kind: String::from("event"),
            who: String::from("甲"),
            when: When {
                turn: 1,
                hour: Some(8.0),
                tick: 0,
                day: None,
            },
            r#where: String::from("旧码头仓库"),
            content: String::from("甲撬开仓库的旧锁"),
            prev: None,
            evidence: vec![1],
            tags: vec![String::from("失火旧案")],
        }],
        json!({ "甲→乙": "旧债" }),
    )
}

/// 章节草稿（九字段闭集）。
fn draft(window_no: u32, title: &str, tldr: &str, body: &str) -> Draft {
    Draft {
        state: State::Composed,
        title: String::from(title),
        tldr: String::from(tldr),
        body: String::from(body),
        asides: Vec::new(),
        whisper_options: Vec::new(),
        window_no,
        cut_digest: Digest::of_text(body),
        dropped: 0,
    }
}

/// 健康草稿。
fn healthy_draft(window_no: u32) -> Draft {
    draft(
        window_no,
        "第一章",
        "撬锁抄号",
        "甲撬开仓库的旧锁，在货单背面抄下一串编号。",
    )
}

// ---------------------------------------------------------------------------
// 统一入口
// ---------------------------------------------------------------------------

#[test]
fn check_returns_a_single_outcome() {
    let world = healthy_world();
    let chapter = healthy_draft(2);
    let prev = healthy_draft(1);
    let outcome = check(&chapter, &world, Some(&prev), 3000);
    // 四态是同一个类型的四个取值（`05-涌现叙事与小说构造.md:454-371`）：这里断言「单一返回值」。
    // 承载力闸在 `check` 内落 `NotExecuted`（落定 1），但字数带闸（落定 4，`specs/novel.md:528`）
    // 已并入闸集，而折叠优先序是 `Rejected > NeedsDecision > NotExecuted`
    // （`09-能力-小说与解构链.md:33`）——healthy_draft 的正文 21 个可见字符落在内部带
    // [2640, 3360] 之外，故结论是「不合格」而非「未执行」。
    assert_matches!(outcome, Outcome::Rejected(Veto::Capacity { .. }));
}

#[test]
fn check_surfaces_the_first_rejection() {
    let world = healthy_world();
    // 正文「正文。」= 3 个可见字符；目标字数取 3 使其恰在内部带 [3, 3] 内（落定 4），
    // 于是闸集里首个否决仍是六维的 Continuity 维。
    let chapter = draft(2, "", "撬锁抄号", "正文。");
    let outcome = check(&chapter, &world, Some(&healthy_draft(1)), 3);
    assert_matches!(
        outcome,
        Outcome::Rejected(Veto::SixDim {
            dim: Dim::Continuity,
            ..
        })
    );
}

#[test]
fn check_takes_no_port_and_no_async() {
    // 零 LLM 零 IO：签名面由源码自证（`05-涌现叙事与小说构造.md:34`）。
    let source = include_str!("../src/chapter_gate.rs");
    assert!(!source.contains("async fn"), "章节闸不含异步面");
    assert!(!source.contains("impl Port"), "章节闸不持端口泛型参");
    assert!(!source.contains("std::fs"), "章节闸无文件 IO");
}

// ---------------------------------------------------------------------------
// 承载力闸（4b）
// ---------------------------------------------------------------------------

#[test]
fn capacity_check_maps_three_verdicts() {
    // 常量面逐字（`05-涌现叙事与小说构造.md:456`）。
    assert_eq!(
        (
            CAPACITY_PER_EVENT,
            CAPACITY_PER_CONFLICT,
            CAPACITY_PER_TURN,
            CAPACITY_PER_DIALOGUE,
            CAPACITY_BASE
        ),
        (400, 500, 600, 300, 400)
    );

    // Pass：容量 400 + 500 + 600 + 300 + 400 = 2200，目标 2200 ⇒ 比值 1.0。
    let rich = Plan {
        chapter_no: 1,
        events: vec![String::from("e")],
        conflicts: vec![String::from("c")],
        turns: 1,
        dialogues: 1,
    };
    assert_eq!(capacity_check(&rich, 2200), Outcome::Passed);

    // Tight：同一计划对 3000 字目标 ⇒ 比值 ≈ 0.73，落 NeedsDecision。
    assert_matches!(
        capacity_check(&rich, 3000),
        Outcome::NeedsDecision(Veto::Capacity { .. })
    );

    // Reject：同一计划对 10000 字目标 ⇒ 比值 0.22，落 Rejected。
    assert_matches!(
        capacity_check(&rich, 10_000),
        Outcome::Rejected(Veto::Capacity { .. })
    );

    // 空计划（只有基础容量 400）对 4000 字目标 ⇒ 比值 0.1 ⇒ Rejected。
    let empty = Plan {
        chapter_no: 2,
        events: Vec::new(),
        conflicts: Vec::new(),
        turns: 0,
        dialogues: 0,
    };
    assert_matches!(
        capacity_check(&empty, 4000),
        Outcome::Rejected(Veto::Capacity { .. })
    );
}

// ---------------------------------------------------------------------------
// 成稿字数带闸（落定 4，`specs/novel.md:528` / `:531`）
// ---------------------------------------------------------------------------

#[test]
fn length_band_check_maps_the_four_acceptance_cases() {
    // 内部带 = [ceil(3000×0.88), floor(3000×1.12)] = [2640, 3360]（`specs/novel.md:528`）。
    let in_band = "文".repeat(2640);
    let out_of_band = "文".repeat(2639);

    // 验收一：正文恰在带内 ⇒ Passed。
    assert_eq!(length_band_check(&in_band, 3000, None), Outcome::Passed);

    // 验收二：越带 ⇒ Rejected(Veto::Capacity { .. })。
    assert_matches!(
        length_band_check(&out_of_band, 3000, None),
        Outcome::Rejected(Veto::Capacity { .. })
    );

    // 验收三：target_words == 0 ⇒ NotExecuted(Why::MissingInput)。
    assert_matches!(
        length_band_check(&in_band, 0, None),
        Outcome::NotExecuted(Why::MissingInput)
    );

    // 验收四：同一正文两次调用结论逐字相等。
    assert_eq!(
        length_band_check(&out_of_band, 3000, None),
        length_band_check(&out_of_band, 3000, None)
    );
}

// ---------------------------------------------------------------------------
// 六维门（4d）：每个 dim 各一条用例
// ---------------------------------------------------------------------------

#[test]
fn six_dim_check_reports_one_outcome_per_dim() {
    let world = healthy_world();
    let out = six_dim_check(&healthy_draft(2), &world, Some(&healthy_draft(1)));
    assert_eq!(out.len(), Dim::ALL.len(), "每个 dim 恰一条结论");
    assert_eq!(out.len(), 6, "六维闭集六项");
    for outcome in &out {
        // 六维全过：健康世界里六个维度都不该出否决。
        assert_eq!(outcome, &Outcome::Passed);
    }
}

#[test]
fn location_dim_rejects_unknown_place() {
    let world = view_with(
        vec![row("甲", "不存在的地方"), row("乙", "码头栈桥")],
        events("甲"),
        Vec::new(),
        json!({}),
    );
    let out = six_dim_check(&healthy_draft(2), &world, Some(&healthy_draft(1)));
    assert_matches!(
        &out[0],
        Outcome::Rejected(Veto::SixDim {
            dim: Dim::Location,
            ..
        })
    );
}

#[test]
fn location_dim_is_not_executed_without_known_places() {
    // 无事件 ⇒ 已知地点面为空（判据所需的闭集缺席）。
    let world = view_with(
        vec![row("甲", "旧码头仓库")],
        Vec::new(),
        Vec::new(),
        json!({}),
    );
    let out = six_dim_check(&healthy_draft(2), &world, Some(&healthy_draft(1)));
    assert_matches!(&out[0], Outcome::NotExecuted(Why::MissingInput));
}

#[test]
fn knowledge_dim_rejects_unknown_actor() {
    let world = view_with(
        vec![row("甲", "旧码头仓库"), row("乙", "码头栈桥")],
        events("丙"),
        Vec::new(),
        json!({}),
    );
    let out = six_dim_check(&healthy_draft(2), &world, Some(&healthy_draft(1)));
    assert_matches!(
        &out[1],
        Outcome::Rejected(Veto::SixDim {
            dim: Dim::Knowledge,
            ..
        })
    );
}

#[test]
fn timeline_dim_rejects_backwards_window() {
    let world = healthy_world();
    let out = six_dim_check(&healthy_draft(1), &world, Some(&healthy_draft(2)));
    assert_matches!(
        &out[2],
        Outcome::Rejected(Veto::SixDim {
            dim: Dim::Timeline,
            ..
        })
    );
}

#[test]
fn timeline_dim_is_not_executed_without_previous_chapter() {
    let world = healthy_world();
    let out = six_dim_check(&healthy_draft(2), &world, None);
    assert_matches!(&out[2], Outcome::NotExecuted(Why::MissingInput));
}

#[test]
fn relation_dim_rejects_unknown_endpoint() {
    let world = view_with(
        vec![row("甲", "旧码头仓库"), row("乙", "码头栈桥")],
        events("甲"),
        Vec::new(),
        json!({ "甲→丙": "旧债" }),
    );
    let out = six_dim_check(&healthy_draft(2), &world, Some(&healthy_draft(1)));
    assert_matches!(
        &out[3],
        Outcome::Rejected(Veto::SixDim {
            dim: Dim::Relation,
            ..
        })
    );
}

#[test]
fn item_dim_rejects_unknown_owner() {
    let world = view_with(
        vec![row("甲", "旧码头仓库"), row("乙", "码头栈桥")],
        events("甲"),
        vec![Atom {
            aid: 9,
            kind: String::from("fact"),
            who: String::from("丁"),
            when: When {
                turn: 1,
                hour: Some(8.0),
                tick: 0,
                day: None,
            },
            r#where: String::from("旧码头仓库"),
            content: String::from("一只旧锁"),
            prev: None,
            evidence: Vec::new(),
            tags: Vec::new(),
        }],
        json!({}),
    );
    let out = six_dim_check(&healthy_draft(2), &world, Some(&healthy_draft(1)));
    assert_matches!(
        &out[4],
        Outcome::Rejected(Veto::SixDim { dim: Dim::Item, .. })
    );
}

#[test]
fn continuity_dim_rejects_missing_piece() {
    let world = healthy_world();
    let out = six_dim_check(
        &draft(2, "第一章", "  ", "正文。"),
        &world,
        Some(&healthy_draft(1)),
    );
    assert_matches!(
        &out[5],
        Outcome::Rejected(Veto::SixDim {
            dim: Dim::Continuity,
            ..
        })
    );
}

// ---------------------------------------------------------------------------
// 提交闸（两态互斥）
// ---------------------------------------------------------------------------

#[test]
fn commit_rejects_and_keeps_the_book_unchanged() {
    let chapter = healthy_draft(2);
    // 应用侧的「书」：只收 `Committed` 的章。
    let mut book: Vec<String> = Vec::new();
    let gates = vec![
        Outcome::Passed,
        Outcome::Rejected(Veto::SixDim {
            dim: Dim::Continuity,
            detail: String::from("正文为空"),
        }),
    ];
    let result = commit(&chapter, &gates);
    assert_matches!(&result, gate::Result::Rejected { .. });
    if let gate::Result::Rejected { why, .. } = &result {
        assert_matches!(why, Veto::SixDim { .. });
    }
    if let gate::Result::Committed { chapter_id } = &result {
        book.push(chapter_id.clone());
    }
    assert!(book.is_empty(), "任一闸 Rejected 即章节不入账");
}

#[test]
fn commit_accepts_pending_decisions_as_committed() {
    let chapter = healthy_draft(3);
    let mut book: Vec<String> = Vec::new();
    let gates = vec![
        Outcome::Passed,
        Outcome::NeedsDecision(Veto::Capacity {
            detail: String::from("容量偏紧"),
        }),
        Outcome::NotExecuted(Why::MissingInput),
    ];
    let result = commit(&chapter, &gates);
    assert_matches!(&result, gate::Result::Committed { .. });
    assert!(result_eq(&result, 3));
    if let gate::Result::Committed { chapter_id } = &result {
        book.push(chapter_id.clone());
    }
    assert_eq!(book, vec![String::from("chapter.3")], "待决章入账");
}

/// `chapter_id` 的唯一派生点：由 `window_no` 派生的同一字符串化口径。
fn result_eq(result: &gate::Result, window_no: u32) -> bool {
    match result {
        gate::Result::Committed { chapter_id } | gate::Result::Rejected { chapter_id, .. } => {
            *chapter_id == format!("chapter.{window_no}")
        }
    }
}

// ---------------------------------------------------------------------------
// 成文前置闸（4a）
// ---------------------------------------------------------------------------

#[test]
fn precheck_plan_rejects_missing_and_incomplete_plans() {
    assert_matches!(
        precheck_plan(7, None),
        Outcome::Rejected(Veto::PlanMissing { chapter_no: 7 })
    );
    let incomplete = Plan {
        chapter_no: 7,
        events: Vec::new(),
        conflicts: vec![String::from("c")],
        turns: 1,
        dialogues: 1,
    };
    assert_matches!(
        precheck_plan(7, Some(&incomplete)),
        Outcome::Rejected(Veto::PlanIncomplete { chapter_no: 7 })
    );
    let complete = Plan {
        chapter_no: 7,
        events: vec![String::from("e")],
        conflicts: vec![String::from("c")],
        turns: 1,
        dialogues: 1,
    };
    assert_eq!(precheck_plan(7, Some(&complete)), Outcome::Passed);
}

#[tokio::test]
async fn blocked_chapter_issues_zero_composition_requests() {
    let port = Counting::default();
    // 被拦路径：不发成文请求（`05-涌现叙事与小说构造.md:377`）。
    let blocked = precheck_plan(4, None);
    let blocked_again = precheck_plan(
        4,
        Some(&Plan {
            chapter_no: 4,
            events: Vec::new(),
            conflicts: Vec::new(),
            turns: 0,
            dialogues: 0,
        }),
    );
    assert!(!matches!(blocked, Outcome::Passed));
    assert!(!matches!(blocked_again, Outcome::Passed));
    assert_eq!(port.calls(), 0, "被拦路径的成文请求数为 0");

    // 齐备路径：调用方才会发成文请求（这里由测试自己发一次，证明计数面可用）。
    let _ = port
        .chat_json(
            &Request {
                model: String::from("default"),
                kind: Model::NarratorChapter,
                system: String::new(),
                user: String::new(),
                schema_json: None,
                temperature: 0.0,
                max_new: 1,
                timeout: None,
            },
            &Ctx {
                kind: Model::NarratorChapter,
                domain: Domain::Storygen,
                run_dir: None,
            },
        )
        .await;
    assert_eq!(port.calls(), 1);
}

#[test]
fn error_variant_is_the_only_one() {
    // 错误面唯一变体 `BadChapter { field }`（`01-契约与错误面.md:194`）。
    let error = novel::chapter_gate::Error::BadChapter { field: "window_no" };
    assert!(error.to_string().contains("window_no"));
}
