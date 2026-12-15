//! 章节装配与成文的两条路径：窗口装配、渲染预算、机械兜底、逐角色可见性、低语送达。
//!
//! 全程零网络：LLM 面由本文件内的 [`Fake`] 承接（它只回放预置 `Reply`，不发请求）；
//! 降级记账由本地记录型 `Sink`（[`Record`]）承接，不依赖任何全局账本。

#![expect(clippy::unwrap_used, reason = "测试")]
#![expect(clippy::expect_used, reason = "测试")]
#![expect(
    clippy::panic,
    reason = "测试执行器：Fake 端口不挂起，future 未就绪即夹具错误"
)]

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use kernel_schema::chat_json::{Note, Reply, Usage};
use kernel_schema::consts::{Axis, SCHEMA_VERSION};
use kernel_schema::material_pack::{Authority, Index, Pack, Slot, Tick};
use kernel_schema::model::{Entry, Snapshot, When};
use kernel_schema::port::{Ctx, Kind, Loud, Port, Request, Sink};
use narrative_core::adapter_worldsim::{View, build_story_world_view};
use narrative_sim::chapters::{Error, Mixin, brief_from_log_tail};
use narrative_sim::director::{Beat, Config, Policy, Tag, Why, Window, direct};
use narrative_sim::knowledge::Base;
use narrative_sim::narrator::{
    Draft, Out, State as DraftState, chapter, deliver_whispers, mechanical_chapter, project_for,
    render_lines,
};
use serde_json::value::RawValue;
use support::assert_matches;

// ---------------------------------------------------------------------------
// 夹具：落盘槽（六键）/ 导演事件行 / 窗口
// ---------------------------------------------------------------------------

/// 一拍落盘槽：一条非对话事件（主体 + 事件类 + 文本 + 事件号）。
fn slot(turn: i64, eid: i64, who: &str, kind: Axis, text: &str) -> Slot {
    Slot {
        turn,
        hour: Some(8.0),
        actions: Vec::new(),
        dialogue: Vec::new(),
        non_dialogue_events: vec![Tick {
            who: String::from(who),
            kind: String::from(kind.as_str()),
            text: String::from(text),
            eid,
        }],
        applied: Vec::new(),
    }
}

/// 三十拍输入：每拍一条非对话事件（甲 → 乙 交替），回合 1..=30。
fn thirty_slots() -> Vec<Slot> {
    let mut slots: Vec<Slot> = Vec::with_capacity(30);
    for turn in 1..=30i64 {
        let who = if turn % 2 == 0 { "乙" } else { "甲" };
        let kind = if turn == 30 { Axis::Death } else { Axis::Act };
        let text = format!("第{turn}拍的记录");
        slots.push(slot(turn, turn, who, kind, text.as_str()));
    }
    slots
}

/// 导演事件行：与 [`slot`] 同形（`direct` 的入参）。
fn beat(eid: i64, turn: u32, who: &str, text: &str) -> Beat {
    Beat {
        eid,
        kind: Axis::Act,
        salience: 0.0,
        rank: 0,
        who: String::from(who),
        r#where: String::new(),
        turn,
        hour: Some(8.0),
        text: String::from(text),
        cause_eid: None,
        is_major: false,
        death: false,
        tag: Tag::Narration,
    }
}

/// 由一批导演事件行物化一个窗口（`brief` 路径的入参）。
fn window(no: u32, events: Vec<Beat>) -> Window {
    let start_turn = events.first().map_or(0, |beat| beat.turn);
    let end_turn = events.last().map_or(start_turn, |beat| beat.turn);
    let salience_max = events.iter().fold(0.0_f32, |acc, b| acc.max(b.salience));
    Window {
        no,
        start_turn,
        end_turn,
        end_reason: Why::Tail,
        events,
        cast: Vec::new(),
        cast_emphasis: Vec::new(),
        salience_max,
        tension: 0.0,
    }
}

/// 一条事件的窗口（机械兜底 / 可见性用例的最小输入）。
fn one_window(eid: i64, who: &str, text: &str) -> Window {
    window(1, vec![beat(eid, 1, who, text)])
}

/// 四十一拍的窗口（行预算 17 ⇒ 丢弃 24）。
fn wide_window() -> Window {
    let events = (1..=41i64)
        .map(|eid| beat(eid, u32::try_from(eid).unwrap(), "甲", "一条记录"))
        .collect();
    window(2, events)
}

// ---------------------------------------------------------------------------
// Fake 端口：只回放预置 `Reply`，不发任何请求
// ---------------------------------------------------------------------------

/// 预置回复的形态。
#[derive(Clone, Copy, Debug)]
enum Mode {
    /// 成功态：载荷是给定的 JSON 文本。
    Payload(&'static str),
    /// 空态。
    Empty,
    /// 失败态。
    Failed,
}

/// 本地 Fake 端口：数调用次数、留住最后一次请求的 user 段。
#[derive(Debug)]
struct Fake {
    mode: Mode,
    calls: AtomicU32,
    last_user: Mutex<Option<String>>,
}

impl Fake {
    /// 构造一具 Fake。
    fn new(mode: Mode) -> Self {
        Self {
            mode,
            calls: AtomicU32::new(0),
            last_user: Mutex::new(None),
        }
    }

    /// 调用次数。
    fn calls(&self) -> u32 {
        self.calls.load(Ordering::SeqCst)
    }

    /// 最后一次请求的 user 段。
    fn last_user(&self) -> String {
        self.last_user
            .lock()
            .expect("测试内锁可用")
            .clone()
            .unwrap_or_default()
    }

    /// 预置回复。
    fn reply(&self) -> Reply {
        match self.mode {
            Mode::Payload(text) => Reply::ok(
                RawValue::from_string(String::from(text)).expect("载荷是合法 JSON"),
                String::from(text),
                Usage::default(),
                1,
                64,
                Vec::new(),
            ),
            Mode::Empty => Reply::empty("{}", Usage::default(), 1),
            Mode::Failed => Reply::failed(vec![Note::Parse { at: 0 }], "", Usage::default(), 1, 0)
                .expect("失败态需要说明"),
        }
    }
}

impl Port for Fake {
    async fn chat_json(&self, req: &Request, _ctx: &Ctx<'_>) -> Result<Reply, Loud> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        *self.last_user.lock().expect("测试内锁可用") = Some(req.user.clone());
        Ok(self.reply())
    }

    async fn chat_text(&self, _req: &Request, _ctx: &Ctx<'_>) -> Result<String, Loud> {
        Ok(String::from("未使用"))
    }

    async fn chat_select(&self, _req: &Request, _ctx: &Ctx<'_>) -> Result<Option<usize>, Loud> {
        Ok(None)
    }
}

// ---------------------------------------------------------------------------
// 本地记录型 Sink：按落盘串计数（不碰全局账本）
// ---------------------------------------------------------------------------

/// 本地记录型降级出口：`kind` → 落账次数。
#[derive(Debug, Default)]
struct Record {
    counts: BTreeMap<&'static str, u64>,
}

impl Record {
    /// 计数视图：键是 `Kind` 的落盘串。
    fn counts(&self) -> &BTreeMap<&'static str, u64> {
        &self.counts
    }

    /// 记一笔（只有降级面在本片被断言）。
    fn bump(&mut self, kind: Kind) {
        let counter = self.counts.entry(kind.as_str()).or_insert(0);
        *counter = counter.saturating_add(1);
    }
}

impl Sink for Record {
    fn degrade(&mut self, kind: Kind, _ctx: Ctx<'_>, _note: &str) {
        self.bump(kind);
    }

    fn drop_item(&mut self, kind: Kind, _ctx: Ctx<'_>, _note: &str) {
        self.bump(kind);
    }

    fn tick(&mut self, kind: Kind, n: u64) {
        let counter = self.counts.entry(kind.as_str()).or_insert(0);
        *counter = counter.saturating_add(n);
    }

    fn fail(&mut self, kind: Kind, _ctx: Ctx<'_>, note: &str) -> Loud {
        self.bump(kind);
        Loud {
            kind,
            note: String::from(note),
        }
    }
}

// ---------------------------------------------------------------------------
// 世界视图（`chapter` 的 `world` 形参）：空事件面 + 一条含 debtor/creditor 的债务
// ---------------------------------------------------------------------------

/// 只读世界视图：事件面为空，状态条目面给一条完整键面的债务（`甲欠乙(credit)`）。
fn view() -> View {
    let mut entries = std::collections::BTreeMap::new();
    entries.insert(
        String::from("economy"),
        Entry {
            value: serde_json::json!({
                "obligations": [{ "who": "甲", "creditor": "乙", "kind": "credit" }]
            }),
            etype: String::from("map"),
            rev: 1,
            last_aid: None,
        },
    );
    let clock = When {
        turn: 0,
        hour: Some(8.0),
        tick: 0,
        day: None,
    };
    let snapshot = Snapshot {
        version: SCHEMA_VERSION,
        turn: 0,
        hour: Some(8.0),
        tick: 0,
        entries,
    };
    let index = Index {
        n_agents: 0,
        n_events: 0,
        n_edges: 0,
        n_atoms: 0,
        n_turns: 0,
        turn_from: 0,
        turn_to: 0,
        eid_from: 0,
        eid_to: 0,
        per_turn: None,
        truncated: false,
        unmapped: Vec::new(),
        read_reports: Vec::new(),
    };
    let pack = Pack::new(
        SCHEMA_VERSION,
        Authority::Simulation,
        clock,
        snapshot,
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        index,
    )
    .expect("空素材包可装配");
    build_story_world_view(&pack).expect("空素材包可投影成只读视图")
}

// ---------------------------------------------------------------------------
// ① 机械兜底章：行数一致、无提示词残留、空窗口占位
// ---------------------------------------------------------------------------

#[test]
fn mechanical_body_lines_match_event_count_without_prompt_residue() {
    let brief = wide_window();
    let draft = mechanical_chapter(&brief);
    assert_eq!(draft.state, DraftState::Mechanical);
    let lines: Vec<&str> = draft.body.lines().collect();
    assert_eq!(lines.len(), brief.events.len());
    for residue in ["输出 JSON", "世界设定", "当前张力", "whisper_options"] {
        assert!(!draft.body.contains(residue), "正文含提示词残留: {residue}");
    }
    assert_eq!(draft.dropped, 0, "兜底章不丢行");
    assert_eq!(draft.window_no, brief.no);
    // 同输入两次的指纹逐字相等。
    assert_eq!(draft.cut_digest, mechanical_chapter(&brief).cut_digest);
}

#[test]
fn mechanical_empty_window_uses_placeholder() {
    let draft = mechanical_chapter(&window(3, Vec::new()));
    assert_eq!(draft.body, "(本窗口无事件)");
    assert_eq!(draft.state, DraftState::Mechanical);
}

#[test]
fn mechanical_chapter_has_no_llm_exit_at_type_level() {
    // 编译期核对（§11.11.4 验收）：函数指针类型里没有 `async`、没有 `P: Port` 泛型参，
    // 返回类型链上也没有 `Port`。类型对不上时本文件编译不过。
    let plain: fn(&Window) -> Draft = mechanical_chapter;
    let draft = plain(&one_window(1, "甲", "一条记录"));
    assert_eq!(draft.state, DraftState::Mechanical);
}

// ---------------------------------------------------------------------------
// ② 渲染单点：预算丢弃计数（dropped == 24）+ 同输入两次逐条相等
// ---------------------------------------------------------------------------

#[test]
fn render_lines_counts_drops_and_is_deterministic() {
    let brief = wide_window();
    let mut quiet = Record::default();
    let first: Out = render_lines(&brief, 2000, 120, &mut quiet);
    let mut quiet = Record::default();
    let second = render_lines(&brief, 2000, 120, &mut quiet);

    // 行预算 17（= 2000 字符 / 120 字上取整），41 条事件 ⇒ 丢弃 24。
    assert_eq!(first.lines.len(), 17);
    assert_eq!(first.dropped, 24);
    assert_eq!(first.lines, second.lines);
    assert_eq!(first.dropped, second.dropped);

    // 降级记账由生产路径自己落：把同一个 `Record` 注入 `render_lines`，只做断言，
    // 不在测试里手造账（手造账绕开写侧，绿的是测试自造的账本——`_plan/error-types.md`
    // E34 第 1 条）。
    let mut sink = Record::default();
    let counted = render_lines(&brief, 2000, 120, &mut sink);
    assert_eq!(counted, first, "注入账本不改变渲染结果");
    let key = Kind::NarratorBudgetDropped.as_str();
    assert_eq!(sink.counts().get(key), Some(&24), "账数等于丢弃数");
    assert_eq!(key, "narrator_budget_dropped");
}

// ---------------------------------------------------------------------------
// ③ 窗口装配：与 director::direct 同源、空输入 Ok(vec![])、逐条相等
// ---------------------------------------------------------------------------

#[test]
fn brief_windows_match_director_and_are_non_overlapping() {
    let slots = thirty_slots();
    let mut sink = Record::default();
    let windows = brief_from_log_tail(&slots, &mut sink).expect("三十拍可切窗");
    assert!(!windows.is_empty());

    // 区间严格不重叠、按回合升序、`end_reason` 合法（闭集内即合法）。
    let mut previous_end: Option<u32> = None;
    for win in &windows {
        assert!(win.start_turn <= win.end_turn);
        if let Some(end) = previous_end {
            assert!(win.start_turn > end, "窗口区间重叠");
        }
        previous_end = Some(win.end_turn);
        assert!(Why::ALL.contains(&win.end_reason));
    }

    // 同源：同一批事件行交给 `direct`，窗口数与区间端点逐项相等。
    let beats: Vec<Beat> = slots
        .iter()
        .flat_map(|slot| {
            slot.non_dialogue_events.iter().map(|tick| {
                // 与 `chapters::beats_from` 逐项同形（rank 取槽内序号、death 由 kind 派生），
                // 这样「同源」断言比的是切分结果而不是夹具差异。
                let kind = Axis::try_from(tick.kind.as_str()).unwrap_or(Axis::Act);
                let position = slot
                    .non_dialogue_events
                    .iter()
                    .position(|candidate| candidate.eid == tick.eid)
                    .unwrap_or(0);
                Beat {
                    eid: tick.eid,
                    kind,
                    salience: 0.0,
                    rank: u32::try_from(position).unwrap_or(u32::MAX),
                    who: tick.who.clone(),
                    r#where: String::new(),
                    turn: u32::try_from(slot.turn).unwrap_or(u32::MAX),
                    hour: slot.hour,
                    text: tick.text.clone(),
                    cause_eid: None,
                    is_major: false,
                    death: kind == Axis::Death,
                    tag: Tag::Narration,
                }
            })
        })
        .collect();
    let cfg = Config::with_defaults(Policy::Best, narrative_sim::director::Cast::Best);
    let mut sink = Record::default();
    let cut = direct(&beats, &cfg, &mut sink).expect("默认配置合法");
    assert_eq!(windows.len(), cut.windows.len());
    for (mine, theirs) in windows.iter().zip(cut.windows.iter()) {
        assert_eq!(mine.start_turn, theirs.start_turn);
        assert_eq!(mine.end_turn, theirs.end_turn);
        assert_eq!(mine.end_reason, theirs.end_reason);
    }
}

#[test]
fn empty_log_tail_yields_empty_windows() {
    let mut sink = Record::default();
    let windows = brief_from_log_tail(&[], &mut sink).expect("空输入不是失败面");
    assert!(windows.is_empty());
    // 零事件经生产路径落 `director_no_events` 降级账（规格 §8.3「空事件」）。
    assert_eq!(
        sink.counts().get(Kind::DirectorNoEvents.as_str()),
        Some(&1),
        "零事件由 director 记一笔降级"
    );
    // `EmptyLogTail` 仍可在类型层被指名（保留给要求非空窗口的调用方）。
    assert_matches!(Error::EmptyLogTail, Error::EmptyLogTail);
}

#[test]
fn brief_events_equal_non_dialogue_events_and_brief_path() {
    let slots = thirty_slots();
    let mut sink = Record::default();
    let windows = brief_from_log_tail(&slots, &mut sink).expect("三十拍可切窗");

    // 由 log_tail 路径得到的 events 清单。
    let from_tail: Vec<(i64, String)> = windows
        .iter()
        .flat_map(|win| win.events.iter())
        .map(|beat| (beat.eid, beat.text.clone()))
        .collect();

    // 投影出的 events 与 `non_dialogue_events` 逐条相等（事件号 + 文本）。
    let expected: Vec<(i64, String)> = slots
        .iter()
        .flat_map(|slot| slot.non_dialogue_events.iter())
        .map(|tick| (tick.eid, tick.text.clone()))
        .collect();
    assert_eq!(from_tail, expected);

    // 由 brief 路径（直接物化的窗口）得到的 events 清单逐元素相等。
    let briefs: Vec<Window> = windows
        .iter()
        .map(|win| window(win.no, win.events.clone()))
        .collect();
    let from_brief: Vec<(i64, String)> = briefs
        .iter()
        .flat_map(|win| win.events.iter())
        .map(|beat| (beat.eid, beat.text.clone()))
        .collect();
    assert_eq!(from_brief, from_tail);
}

// ---------------------------------------------------------------------------
// ④ 成文：恰一次 chat_json、提示词债务键面、降级落机械兜底
// ---------------------------------------------------------------------------

#[test]
fn chapter_calls_chat_json_exactly_once_and_fills_draft() {
    let fake = Fake::new(Mode::Payload(
        r#"{"title":"潮位之下","tldr":"一笔旧债浮出水面","body":"甲把货单折好。",
            "asides":["乙没说出口的那半句"],"whisper_options":["乙: 别信甲"]}"#,
    ));
    let world = view();
    let brief = one_window(1, "甲", "甲在旧码头仓库清点货单");
    let mut sink = Record::default();
    let draft = block_on(chapter(&fake, &world, &brief, &mut sink)).expect("Fake 端口不失败");

    assert_eq!(fake.calls(), 1, "成文恰一次 chat_json");
    assert_eq!(draft.state, DraftState::Composed);
    assert_eq!(draft.title, "潮位之下");
    assert_eq!(draft.asides.len(), 1);
    assert_eq!(draft.whisper_options, vec![String::from("乙: 别信甲")]);
    assert_eq!(draft.window_no, brief.no);

    // 提示词里的债务键面：含 `甲欠乙(credit)`，不出现空占位 `None欠`。
    let prompt = fake.last_user();
    assert!(
        prompt.contains("甲欠乙(credit)"),
        "提示词缺债务键面: {prompt}"
    );
    assert!(!prompt.contains("None欠"), "提示词出现空占位: {prompt}");
}

#[test]
fn chapter_falls_back_to_mechanical_on_empty_and_failed() {
    let world = view();
    let brief = one_window(1, "甲", "甲在旧码头仓库清点货单");

    for mode in [Mode::Empty, Mode::Failed] {
        let fake = Fake::new(mode);
        let mut sink = Record::default();
        let draft: Draft =
            block_on(chapter(&fake, &world, &brief, &mut sink)).expect("Fake 端口不失败");
        assert_eq!(fake.calls(), 1, "空结果与失败都只发一次");
        assert_eq!(draft.state, DraftState::Mechanical);
        assert_eq!(draft.body, "[旁白] 甲: 甲在旧码头仓库清点货单");
        assert_eq!(draft.dropped, 0);
        // 兜底不是无声的：空回包 / 失败落一笔 `narrator_channel_absent` 降级账。
        assert_eq!(
            sink.counts().get(Kind::NarratorChannelAbsent.as_str()),
            Some(&1),
            "空回包与失败经 sink 记账"
        );
    }
}

#[test]
fn chapter_missing_required_key_falls_back_and_records_missing_key() {
    // 回包缺 `body`（其余四键齐备）⇒ 整份回包不合契约 ⇒ 落机械兜底章并记一笔
    // `adapter_missing_key`；**不产出正文为空的 `Composed` 章节**（正文为空不是可接受的降级）。
    let fake = Fake::new(Mode::Payload(
        r#"{"title":"潮位之下","tldr":"一笔旧债浮出水面",
            "asides":["乙没说出口的那半句"],"whisper_options":["乙: 别信甲"]}"#,
    ));
    let world = view();
    let brief = one_window(1, "甲", "甲在旧码头仓库清点货单");
    let mut sink = Record::default();
    let draft = block_on(chapter(&fake, &world, &brief, &mut sink)).expect("Fake 端口不失败");

    assert_eq!(draft.state, DraftState::Mechanical, "缺键回包不得成文");
    assert_eq!(
        draft.body, "[旁白] 甲: 甲在旧码头仓库清点货单",
        "机械兜底章的正文是窗口事件的渲染行，不空"
    );
    assert_eq!(
        sink.counts().get(Kind::AdapterMissingKey.as_str()),
        Some(&1),
        "缺必填键记 `adapter_missing_key`"
    );
    assert_eq!(
        sink.counts().get(Kind::NarratorChannelAbsent.as_str()),
        None,
        "缺键与通道缺席不得互串"
    );
}

#[test]
fn chapter_asides_over_cap_falls_back_without_truncating() {
    // 旁注条数超出 schema 给定的上限 ⇒ 不合契约 ⇒ 落机械兜底章并记一笔
    // `adapter_bad_json`，**不静默丢弃**（落码后 `composed()` 里不再有截断）。
    let fake = Fake::new(Mode::Payload(
        r#"{"title":"潮位之下","tldr":"一笔旧债浮出水面","body":"甲把货单折好。",
            "asides":["一","二","三","四"],"whisper_options":["乙: 别信甲"]}"#,
    ));
    let world = view();
    let brief = one_window(1, "甲", "甲在旧码头仓库清点货单");
    let mut sink = Record::default();
    let draft = block_on(chapter(&fake, &world, &brief, &mut sink)).expect("Fake 端口不失败");

    assert_eq!(draft.state, DraftState::Mechanical, "超上限回包不得成文");
    assert!(draft.asides.is_empty(), "超上限的旁注不落进草稿");
    assert_eq!(
        sink.counts().get(Kind::AdapterBadJson.as_str()),
        Some(&1),
        "旁注超上限记 `adapter_bad_json`"
    );
}

// ---------------------------------------------------------------------------
// ⑤ 逐角色可见性：两个视角不同、并集等于原 log_tail
// ---------------------------------------------------------------------------

#[test]
fn visibility_views_differ_and_union_covers_tail() {
    let slots = thirty_slots();
    let mut sink = Record::default();
    let windows = brief_from_log_tail(&slots, &mut sink).expect("三十拍可切窗");
    let brief = &windows[0];

    let left: Vec<&Beat> = project_for(brief, "甲");
    let right: Vec<&Beat> = project_for(brief, "乙");
    let left_ids: Vec<i64> = left.iter().map(|beat| beat.eid).collect();
    let right_ids: Vec<i64> = right.iter().map(|beat| beat.eid).collect();
    assert!(!left_ids.is_empty());
    assert!(!right_ids.is_empty());
    assert_ne!(left_ids, right_ids);

    // 并集等于本窗口的原事件集。
    let mut union: BTreeSet<i64> = left_ids.iter().copied().collect();
    union.extend(right_ids.iter().copied());
    let all: BTreeSet<i64> = brief.events.iter().map(|beat| beat.eid).collect();
    assert_eq!(union, all);

    // 两个视角互不相交（每条事件只落进一个视角）。
    let overlap: Vec<&i64> = left_ids
        .iter()
        .filter(|eid| right_ids.contains(*eid))
        .collect();
    assert!(overlap.is_empty());
}

// ---------------------------------------------------------------------------
// ⑥ 低语送达：全角冒号归一、空侧丢弃、条目落进知识包
// ---------------------------------------------------------------------------

#[test]
fn whispers_are_normalized_and_appended() {
    let mut kb = Base::default();
    let draft = Draft {
        state: DraftState::Composed,
        title: String::from("潮位之下"),
        tldr: String::new(),
        body: String::new(),
        asides: Vec::new(),
        whisper_options: vec![
            String::from("乙：别信甲"),
            String::from(": 无目标"),
            String::from("甲: "),
        ],
        window_no: 1,
        cut_digest: mechanical_chapter(&window(1, Vec::new())).cut_digest,
        dropped: 0,
    };
    let delivered = deliver_whispers(&mut kb, &draft, "旧码头仓库", 7);
    assert_eq!(delivered.len(), 1);
    assert_eq!(delivered[0].text, "别信甲");
    assert_eq!(kb.items().len(), 1);
    let item = &kb.items()[0];
    assert_eq!(item.text, "别信甲");
    assert!(item.keys.iter().any(|key| key.as_str() == "乙"));
    assert!(item.keys.iter().any(|key| key.as_str() == "round:7"));
}

// ---------------------------------------------------------------------------
// 里程碑 / 反思节点：记录单点与只读清单
// ---------------------------------------------------------------------------

#[test]
fn mixin_records_milestones_and_reflections() {
    let mut mixin = Mixin::default();
    mixin.record_milestone(1, "旧码头仓库失火", 3);
    mixin.record_reflection(1, "账本为什么对不上", 5);
    assert_eq!(mixin.milestones().len(), 1);
    assert_eq!(mixin.milestones()[0].text, "旧码头仓库失火");
    assert_eq!(mixin.milestones()[0].chapter_no, 1);
    assert_eq!(mixin.reflections().len(), 1);
    assert_eq!(mixin.reflections()[0].question, "账本为什么对不上");
    assert_eq!(mixin.reflections()[0].round, 5);
}

// ---------------------------------------------------------------------------
// 最小执行器：Fake 端口的 future 恒就绪，故用空 `Waker` 直接轮询
// （本 crate 的生产依赖表与测试依赖表都不含 tokio / futures —— 与
// `narrative_agent::construction` 的测试执行器同形）
// ---------------------------------------------------------------------------

/// 把 `chapter(..)` 的 future 跑到完成；Fake 端口不挂起，故轮询次数有上界。
fn block_on<F: core::future::Future>(future: F) -> F::Output {
    use core::task::{Context as TaskContext, Poll, Waker};
    let waker = Waker::noop();
    let mut cx = TaskContext::from_waker(waker);
    let mut future = core::pin::pin!(future);
    for _ in 0..64 {
        if let Poll::Ready(output) = future.as_mut().poll(&mut cx) {
            return output;
        }
    }
    panic!("测试用 future 未就绪：Fake 端口必须立即返回");
}

// ---------------------------------------------------------------------------
// ⑤ 原著未收伏笔注入（2026-12-15 消费接线）：活线程进提示词，空表不写空段
// ---------------------------------------------------------------------------

/// 带伏笔条目的视图：在 `view()` 的条目面加 `world_state.entries.foreshadows`。
fn view_with_foreshadows() -> View {
    let mut entries = std::collections::BTreeMap::new();
    entries.insert(
        String::from("foreshadows"),
        Entry {
            value: serde_json::json!([
                { "predicate": "about", "content": "旧锁之谜", "plant_ev": 3 },
                { "predicate": "about", "content": "已兑现的旧案", "plant_ev": 1, "payoff_ev": 2 }
            ]),
            etype: String::from("list"),
            rev: 1,
            last_aid: None,
        },
    );
    let clock = When {
        turn: 0,
        hour: Some(8.0),
        tick: 0,
        day: None,
    };
    let snapshot = Snapshot {
        version: SCHEMA_VERSION,
        turn: 0,
        hour: Some(8.0),
        tick: 0,
        entries,
    };
    let index = Index {
        n_agents: 0,
        n_events: 0,
        n_edges: 0,
        n_atoms: 0,
        n_turns: 0,
        turn_from: 0,
        turn_to: 0,
        eid_from: 0,
        eid_to: 0,
        per_turn: None,
        truncated: false,
        unmapped: Vec::new(),
        read_reports: Vec::new(),
    };
    let pack = Pack::new(
        SCHEMA_VERSION,
        Authority::Simulation,
        clock,
        snapshot,
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        index,
    )
    .expect("带伏笔素材包可装配");
    build_story_world_view(&pack).expect("带伏笔素材包可投影")
}

#[test]
fn chapter_prompt_carries_unresolved_foreshadows() {
    let fake = Fake::new(Mode::Payload(
        r#"{"title":"t","tldr":"s","body":"正文。","asides":[],"whisper_options":[]}"#,
    ));
    let world = view_with_foreshadows();
    let brief = one_window(1, "甲", "甲清点货单");
    let mut sink = Record::default();
    block_on(chapter(&fake, &world, &brief, &mut sink)).expect("Fake 端口不失败");

    let prompt = fake.last_user();
    assert!(
        prompt.contains("原著未收伏笔"),
        "提示词缺伏笔段标题: {prompt}"
    );
    assert!(prompt.contains("旧锁之谜"), "活线程进提示词: {prompt}");
    assert!(
        !prompt.contains("已兑现的旧案"),
        "已兑现的是历史事实不是活线程，不进提示词: {prompt}"
    );
}

#[test]
fn chapter_prompt_omits_foreshadow_section_when_no_threads() {
    let fake = Fake::new(Mode::Payload(
        r#"{"title":"t","tldr":"s","body":"正文。","asides":[],"whisper_options":[]}"#,
    ));
    let world = view();
    let brief = one_window(1, "甲", "甲清点货单");
    let mut sink = Record::default();
    block_on(chapter(&fake, &world, &brief, &mut sink)).expect("Fake 端口不失败");

    assert!(
        !fake.last_user().contains("原著未收伏笔"),
        "无活线程不写空段（诚实缺席）"
    );
}
