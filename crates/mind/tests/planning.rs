//! 计划层测试：选项派生 / 排序键单源 / CEM 展开失败不入选 / 双条件重规划 /
//! 世界模型常态基线（含降级路径）。
//!
//! 全程零网络、零 LLM 调用：世界模型的推理端口在本文件内由 `Fake` 实现
//! （返回预置 `Reply` 或返回 `Err`，覆盖降级路径），不引 `reqwest`。

#![expect(clippy::expect_used, reason = "测试")]
#![expect(
    clippy::panic,
    reason = "断言失败即 panic（assert_matches 宏展开含 core::panic!）"
)]

use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

/// 最小同步执行器：测试里的 `Fake` future 恒立即就绪。
fn block_on<F: Future>(future: F) -> F::Output {
    let waker = Waker::noop();
    let mut cx = Context::from_waker(waker);
    let mut future = pin!(future);
    for _ in 0..64 {
        if let Poll::Ready(output) = future.as_mut().poll(&mut cx) {
            return output;
        }
    }
    panic!("测试用 future 未就绪：Fake 端口必须立即返回");
}

use kernel::schema::consts::{Domain, Model};
use kernel::schema::port::{Ask, Ctx, Kind, Ledger, Loud, Pending, Reply, Request, Sink};
use kernel::schema::tuning::STALL_LIMIT;
use mind::sim::agent_state::{Key, States};
use mind::sim::drives::Plan;
use mind::sim::planning::{
    Action, Candidate, action_options, cem_plan, pick_goal, preview_candidates, rank_goals,
    should_replan, stall_update,
};
use mind::sim::worldmodel::derive_normal_baseline;
use support::assert_matches;

/// 推理端口夹具：三种预设结局（正常回包 / 不可解析回包 / 硬失败）。
enum Mood {
    /// 回这段文本。
    Text(String),
    /// 端口本身失败。
    Broken,
}

/// 本地假端口（唯一实现面在 `app::wiring`，测试面用本夹具替代，不走网络）。
struct Fake {
    mood: Mood,
}

impl Fake {
    /// 回一段给定文本。
    fn replying(text: &str) -> Self {
        Self {
            mood: Mood::Text(text.to_string()),
        }
    }

    /// 端口硬失败。
    fn broken() -> Self {
        Self { mood: Mood::Broken }
    }
}

impl Ask for Fake {
    fn ask<'a>(&'a self, req: &'a Request) -> Pending<'a> {
        let text = match &self.mood {
            Mood::Text(text) => Ok(Reply { text: text.clone() }),
            Mood::Broken => Err(Loud {
                kind: Kind::LlmTimeout,
                note: format!("fake 端口失败：位点 {}", req.kind.as_str()),
            }),
        };
        Box::pin(async move { text })
    }
}

/// 夹具上下文（仅用于直接建账本时的签名完备性）。
fn ctx() -> Ctx<'static> {
    Ctx {
        kind: Model::WorldlayersPatch,
        domain: Domain::Storygen,
        run_dir: None,
    }
}

/// 记录型账本：用 L1 的真账本，只读它的 `counts()`。
fn ledger() -> Ledger {
    Ledger::new()
}

/// 一个已立计划（`text` 非空 ⇒ 不是「无计划」态）。
fn plan() -> Plan {
    Plan {
        text: String::from("去集市换盐"),
        prog: 0.0,
        stall: false,
        steps: vec![String::from("找商队")],
        since_replan: 10,
        tried: Vec::new(),
    }
}

/// 一个尚未立计划的状态（`text` 与 `steps` 皆空）。
fn unplanned() -> Plan {
    Plan {
        text: String::new(),
        prog: 0.0,
        stall: false,
        steps: Vec::new(),
        since_replan: 0,
        tried: Vec::new(),
    }
}

#[test]
fn action_options_only_cover_what_the_agent_can_do_now() {
    let mut states = States::default();
    states.write("甲", Key::Drive, 0.9);
    states.write("甲", Key::Anxiety, 0.2);
    // `Emotion` / `Attitude` / `Need` 未写 ⇒ 那三类选项不出现（缺失即不造选项）。
    let options = action_options(&states, "甲");
    assert_eq!(options.len(), 2);
    for candidate in &options {
        let key = match candidate.kind {
            Action::Attack => Key::Drive,
            Action::Defend => Key::Anxiety,
            other => panic!("未写状态键却产出了选项：{other:?}"),
        };
        assert_eq!(states.read("甲", key), Some(candidate.score));
    }
    // 另一个 agent 没有状态 ⇒ 空表（不返回默认选项）。
    assert!(action_options(&states, "乙").is_empty());
}

#[test]
fn rank_goals_sorts_by_the_single_key_and_keeps_ties_stable() {
    let goals = vec![
        (String::from("弱"), 0.2_f32),
        (String::from("强甲"), 0.9_f32),
        (String::from("强乙"), 0.9_f32),
        (String::from("中"), 0.5_f32),
    ];
    let ranked = rank_goals(&goals);
    let order: Vec<&str> = ranked.iter().map(|(name, _)| name.as_str()).collect();
    // 并列（0.9 / 0.9）保持输入序 ⇒ 并列打散与排序键同式（同键者不跨组）。
    assert_eq!(order, vec!["强甲", "强乙", "中", "弱"]);
    // 排序键单源：同一张表排序两次结果逐条相等。
    assert_eq!(rank_goals(&goals), ranked);
    // 取第一名与排序第一名一致。
    let picked = pick_goal(&goals).expect("非空表必有第一名");
    assert_eq!(picked.0, "强甲");
    // 空表 ⇒ None（不返回默认目标）。
    assert!(pick_goal(&[]).is_none());
}

#[test]
fn preview_candidates_dedupes_adjacent_kinds_and_respects_k() {
    let candidates = vec![
        Candidate {
            kind: Action::Talk,
            score: 0.4,
        },
        Candidate {
            kind: Action::Attack,
            score: 0.9,
        },
        Candidate {
            kind: Action::Attack,
            score: 0.8,
        },
        Candidate {
            kind: Action::Move,
            score: 0.7,
        },
    ];
    let preview = preview_candidates(&candidates, 2);
    let kinds: Vec<Action> = preview.iter().map(|candidate| candidate.kind).collect();
    // 分数降序后相邻同类只留第一条：Attack(0.9) → Move(0.7)。
    assert_eq!(kinds, vec![Action::Attack, Action::Move]);
    assert!(preview_candidates(&candidates, 0).is_empty());
    assert!(preview_candidates(&[], 3).is_empty());
}

/// 展开面：`Attack` 恒不可行，其余可展开。
fn rollout_of(candidate: &Candidate) -> f64 {
    match candidate.kind {
        Action::Attack => f64::NEG_INFINITY,
        Action::Defend => 2.0,
        _ => 1.0,
    }
}

/// 打面：`Attack` 看起来最好（100 分），但展开失败不该让它入选。
fn score_of(candidate: &Candidate) -> f64 {
    match candidate.kind {
        Action::Attack => 100.0,
        Action::Defend => 3.0,
        _ => 1.5,
    }
}

/// 全部不可行。
fn fail_all(_: &Candidate) -> f64 {
    f64::NEG_INFINITY
}

/// 一律同分。
fn flat_score(_: &Candidate) -> f64 {
    1.0
}

#[test]
fn cem_never_elites_a_failed_rollout() {
    let candidates = vec![
        Candidate {
            kind: Action::Attack,
            score: 1.0,
        },
        Candidate {
            kind: Action::Defend,
            score: 0.5,
        },
        Candidate {
            kind: Action::Rest,
            score: 0.1,
        },
    ];
    let mut rollout: fn(&Candidate) -> f64 = rollout_of;
    let mut score: fn(&Candidate) -> f64 = score_of;
    let (best, best_score, info) = cem_plan(&candidates, &mut rollout, &mut score, 3, 0.3, 40, 7);
    let best = best.expect("存在可展开候选");
    assert_ne!(best.kind, Action::Attack, "展开失败项被选成了最优");
    assert!(best_score.is_finite() && best_score > 0.0);
    assert_eq!(info.rounds, 3);
    // 同一 seed 两次调用结果一致（确定性）。
    let (again, again_score, _) = cem_plan(&candidates, &mut rollout, &mut score, 3, 0.3, 40, 7);
    assert_eq!(again.map(|candidate| candidate.kind), Some(best.kind));
    assert_eq!(again_score, best_score);
    // 全部不可行 ⇒ (None, -inf)。
    let mut all_fail: fn(&Candidate) -> f64 = fail_all;
    let mut flat: fn(&Candidate) -> f64 = flat_score;
    let (none, value, _) = cem_plan(&candidates, &mut all_fail, &mut flat, 2, 0.3, 8, 1);
    assert!(none.is_none());
    assert_eq!(value, f64::NEG_INFINITY);
    // 空候选 ⇒ (None, -inf)。
    let (empty, empty_value, _) = cem_plan(&[], &mut all_fail, &mut flat, 1, 0.3, 4, 0);
    assert!(empty.is_none());
    assert_eq!(empty_value, f64::NEG_INFINITY);
}

#[test]
fn should_replan_needs_both_hysteresis_and_debounce() {
    // 无计划 ⇒ 立刻重规划（不依赖停滞）。
    let fresh = unplanned();
    assert!(should_replan(&fresh, false));
    // 单次停滞不够（滞后）：跳过一次后 stall 不成立。
    let mut walking = plan();
    stall_update(&mut walking, true);
    assert!(!walking.stall);
    assert!(!should_replan(&walking, true));
    // 一次进展把净进展拉回 0 ⇒ 仍不算停滞（防单次误判）。
    let mut recovering = walking.clone();
    stall_update(&mut recovering, false);
    assert!(!recovering.stall);
    // 连续停滞达阈值 ⇒ stall 成立；但防抖未过（since_replan < DEBOUNCE）也不换。
    let mut lagged = plan();
    for _ in 0..3 {
        stall_update(&mut lagged, true);
    }
    assert!(lagged.stall);
    lagged.since_replan = 1;
    assert!(!should_replan(&lagged, true), "防抖未过却换了计划");
    // 两道都过 ⇒ 换。
    lagged.since_replan = 2;
    assert!(should_replan(&lagged, true));
    // 本轮报有进展 ⇒ 不换（即便 stall 还是上一拍的投影）。
    assert!(!should_replan(&lagged, false));
}

#[test]
fn stall_update_caps_prog_at_stall_limit() {
    let mut plan = plan();
    let ceiling = f32::from(STALL_LIMIT);
    for _ in 0..8 {
        stall_update(&mut plan, false);
    }
    assert!(
        (plan.prog - ceiling).abs() < f32::EPSILON,
        "连续进展不得把 prog 抬过 STALL_LIMIT，实际 {}",
        plan.prog
    );
    assert!(!plan.stall);

    // 落盘若带着超上限净值，下一拍先钳回合同再推进，避免要用上百次停滞才能触底。
    plan.prog = 100.0;
    stall_update(&mut plan, true);
    assert!(
        (plan.prog - (ceiling - 1.0)).abs() < f32::EPSILON,
        "超上限 prog 应先钳到 STALL_LIMIT 再减步长，实际 {}",
        plan.prog
    );
}

#[test]
fn normal_baseline_is_derived_and_reproducible() {
    // 两档数值由回包给出（`temperature` / `crowd`，取值域 0..1 由 schema 承载），
    // 代码只知端点、零词典：不再从域事实串折算。
    let text =
        r#"{"domains":{"气候":["多雨"],"社会":["城中有集市"]},"temperature":0.2,"crowd":0.8}"#;
    let fake = Fake::replying(text);
    let mut book = ledger();
    let first = block_on(derive_normal_baseline(&fake, "临海的城", &mut book));
    let second = block_on(derive_normal_baseline(&fake, "临海的城", &mut book));
    // 同参两次同结果（零随机、库件不持全局缓存）。
    assert_eq!(first, second);
    // 两档取自回包。
    assert!((first.temperature - 0.2).abs() < f32::EPSILON);
    assert!((first.crowd - 0.8).abs() < f32::EPSILON);
    // 时钟取常态正午（时代描述里没有日内时辰）。
    assert!((first.hour - 12.0).abs() < f64::EPSILON);
    assert!(first.daylight > 0.0);

    // 相对式与时辰同时出现时，时辰必须写入 clock，不能被相对式短路成正午。
    let mixed = block_on(derive_normal_baseline(&fake, "子时三日后的港口", &mut book));
    assert!((mixed.hour - 0.0).abs() < f64::EPSILON);
    assert_eq!(mixed.daylight, 0.0);
    // 未走降级 ⇒ 账本空。
    assert!(book.counts().is_empty());
}

#[test]
fn baseline_falls_back_and_degrades_when_inference_is_unavailable() {
    let mut broken_book = ledger();
    let broken = Fake::broken();
    let fallback = block_on(derive_normal_baseline(
        &broken,
        "临海的城",
        &mut broken_book,
    ));
    // 走降级记账，不返回 Err（§3 worldmodel 错误面）。
    let count = broken_book
        .counts()
        .get(&("degrade", Kind::NarratorChannelAbsent))
        .copied();
    assert_eq!(count, Some(1));
    // 回落常态基线：地理事实取自 temporal::geo_facts（「临海的城」命中「海」）。
    assert!(fallback.hour > 0.0);
    assert_eq!(fallback.temperature, 0.5);
    assert_eq!(fallback.crowd, 0.5);

    let mut bad_book = ledger();
    let bad = Fake::replying("不是 JSON");
    let _ = block_on(derive_normal_baseline(&bad, "临海的城", &mut bad_book));
    let bad_count = bad_book
        .counts()
        .get(&("degrade", Kind::AdapterBadJson))
        .copied();
    assert_eq!(bad_count, Some(1));

    // 空域表是契约内的合法答案：不记账、不用地理事实顶替（§1.2 口径 3）。
    let mut empty_book = ledger();
    let empty = Fake::replying(r#"{"domains":{},"temperature":0.5,"crowd":0.5}"#);
    let empty_baseline = block_on(derive_normal_baseline(&empty, "临海的城", &mut empty_book));
    assert!(
        empty_book.counts().is_empty(),
        "空域表是合法答案，不记降级账：{:?}",
        empty_book.counts()
    );
    assert!((empty_baseline.temperature - 0.5).abs() < f32::EPSILON);
    assert!((empty_baseline.crowd - 0.5).abs() < f32::EPSILON);
}

#[test]
fn baseline_faults_map_to_five_distinct_kinds() {
    // ② 契约外键（六域之外的域名键）⇒ adapter_unknown_key（不是 adapter_bad_json）。
    let mut unknown_book = ledger();
    let unknown = Fake::replying(r#"{"domains":{"星象":["不该出现的域"]}}"#);
    let _ = block_on(derive_normal_baseline(
        &unknown,
        "临海的城",
        &mut unknown_book,
    ));
    assert_eq!(
        unknown_book
            .counts()
            .get(&("degrade", Kind::AdapterUnknownKey))
            .copied(),
        Some(1)
    );
    assert_eq!(
        unknown_book
            .counts()
            .get(&("degrade", Kind::AdapterBadJson))
            .copied(),
        None,
        "表外域名键不得并进「回包不可解析」"
    );

    // ③ 必填键（`domains`）缺失 ⇒ adapter_missing_key。
    let mut missing_book = ledger();
    let missing = Fake::replying(r#"{"temperature":0.5,"crowd":0.5}"#);
    let _ = block_on(derive_normal_baseline(
        &missing,
        "临海的城",
        &mut missing_book,
    ));
    assert_eq!(
        missing_book
            .counts()
            .get(&("degrade", Kind::AdapterMissingKey))
            .copied(),
        Some(1)
    );

    // ④ 取值越集（两档数值越出 schema 给定的取值域）⇒ adapter_kind_out_of_set。
    let mut out_set_book = ledger();
    let out_set = Fake::replying(r#"{"domains":{"气候":["多雨"]},"temperature":1.5,"crowd":0.5}"#);
    let _ = block_on(derive_normal_baseline(
        &out_set,
        "临海的城",
        &mut out_set_book,
    ));
    assert_eq!(
        out_set_book
            .counts()
            .get(&("degrade", Kind::AdapterKindOutOfSet))
            .copied(),
        Some(1)
    );

    // ⑤ 每域行数超出 schema 给定的上限（嵌套上限客户端不查，由解析面自己判）⇒
    //    adapter_bad_json，且不截断、不丢行（整份回包不合契约 ⇒ 回落常态基线）。
    let mut over_cap_book = ledger();
    let over_cap = Fake::replying(
        r#"{"domains":{"气候":["一","二","三","四","五"]},"temperature":0.5,"crowd":0.5}"#,
    );
    let over_cap_baseline = block_on(derive_normal_baseline(
        &over_cap,
        "临海的城",
        &mut over_cap_book,
    ));
    assert_eq!(
        over_cap_book
            .counts()
            .get(&("degrade", Kind::AdapterBadJson))
            .copied(),
        Some(1)
    );
    // 回落路径两档取中性值。
    assert!((over_cap_baseline.temperature - 0.5).abs() < f32::EPSILON);

    // 某行超过 schema maxLength ⇒ 同样按不可解析回落，不截断。
    let too_long = "字".repeat(121);
    let over_len_text =
        format!(r#"{{"domains":{{"气候":["{too_long}"]}},"temperature":0.2,"crowd":0.8}}"#);
    let mut over_len_book = ledger();
    let over_len = Fake::replying(&over_len_text);
    let over_len_baseline = block_on(derive_normal_baseline(
        &over_len,
        "临海的城",
        &mut over_len_book,
    ));
    assert_eq!(
        over_len_book
            .counts()
            .get(&("degrade", Kind::AdapterBadJson))
            .copied(),
        Some(1)
    );
    assert!((over_len_baseline.temperature - 0.5).abs() < f32::EPSILON);
    assert!((over_len_baseline.crowd - 0.5).abs() < f32::EPSILON);
}

#[test]
fn baseline_tiers_come_from_the_reply_and_default_to_neutral_when_missing() {
    // 两档取自回包。
    let mut book = ledger();
    let fake = Fake::replying(r#"{"domains":{"气候":["多雨"]},"temperature":0.15,"crowd":0.65}"#);
    let baseline = block_on(derive_normal_baseline(&fake, "临海的城", &mut book));
    assert!((baseline.temperature - 0.15).abs() < f32::EPSILON);
    assert!((baseline.crowd - 0.65).abs() < f32::EPSILON);
    assert!(book.counts().is_empty(), "两档齐备时不记账");

    // 两档缺失 ⇒ 取中性值并逐次记一笔 adapter_missing_key（不静默取默认）。
    let mut missing_book = ledger();
    let missing = Fake::replying(r#"{"domains":{"气候":["多雨"]}}"#);
    let missing_baseline = block_on(derive_normal_baseline(
        &missing,
        "临海的城",
        &mut missing_book,
    ));
    assert_eq!(missing_baseline.temperature, 0.5);
    assert_eq!(missing_baseline.crowd, 0.5);
    assert_eq!(
        missing_book
            .counts()
            .get(&("degrade", Kind::AdapterMissingKey))
            .copied(),
        Some(1)
    );
    let fenced = Fake::replying(
        "```json\n{\"domains\":{\"气候\":[\"多雨\"]},\"temperature\":0.3,\"crowd\":0.7}\n```",
    );
    let mut fenced_book = ledger();
    let fenced_baseline = block_on(derive_normal_baseline(
        &fenced,
        "临海的城",
        &mut fenced_book,
    ));
    assert!(
        fenced_book.counts().is_empty(),
        "围栏 JSON 应剥除后正常解析"
    );
    assert!((fenced_baseline.temperature - 0.3).abs() < f32::EPSILON);
    assert!((fenced_baseline.crowd - 0.7).abs() < f32::EPSILON);
}

#[test]
fn baseline_sink_contract_holds_for_the_local_ledger() {
    // `Ledger` 是 L1 的真账本（`impl Sink`），本断言把「降级只写一本账」钉在类型上：
    // 直接把账本当 `&mut dyn Sink` 用，不需要第二份记录型 Sink。
    let mut book = ledger();
    let sink: &mut dyn Sink = &mut book;
    sink.degrade(Kind::NarratorChannelAbsent, ctx(), "夹具直写");
    assert_matches!(
        book.counts().get(&("degrade", Kind::NarratorChannelAbsent)),
        Some(&1_u64)
    );
}
