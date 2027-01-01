//! `Pack` 导出的落盘面判据测试（规格 `specs/kernel_store.md` §3 `pack_export.rs` 测试清单：
//! `cargo test -p kernel_store --test pack_export`）。
//!
//! 覆盖面：闸 5–8、11 的落盘面全过（既验「合法导出落盘后回读仍过闸」，也验「坏行导出即被
//! 拒」）；`canonical_json(&project_log_tail(&events, per_turn))` 与 `canonical_json(&pack
//! .log_tail)` 逐字节相等；截断时 `pack.index.truncated == true` 且假 Sink 收到恰一条
//! `material_pack.tail_truncated` 记账；`per_turn = None` 时 `truncated == false`。
//!
//! 全程在临时目录内做：不触网、不触真实 run 目录；降级账本用假 Sink（不落盘）。

#![expect(
    clippy::unwrap_used,
    reason = "测试允许 unwrap；生产面由 workspace lints 拒绝"
)]

use std::num::NonZeroU32;
use std::path::{Path, PathBuf};

use kernel::schema::material_pack::{
    Anxiety, Authority, Debt, Needs, Persona, Row, project_log_tail,
};
use kernel::schema::model::{Atom, Edge, Entry, Event, Snapshot, When};
use kernel::schema::port::{Ctx, Kind, Loud, Sink};
use kernel::schema::value::canonical_json;
use kernel::store::Error;
use kernel::store::pack_export::{Inputs, export_pack, export_pack_with_day};
use serde_json::{Value, json};
use support::assert_matches;

/// 假 Sink：只记降级明细（kind + note），供「恰一条记账」断言。
#[derive(Default)]
struct Dummy {
    /// 降级明细（kind / note 串）。
    degrades: Vec<(Kind, String)>,
}

impl Sink for Dummy {
    fn degrade(&mut self, kind: Kind, _ctx: Ctx<'_>, note: &str) {
        self.degrades.push((kind, note.to_string()));
    }
    fn drop_item(&mut self, kind: Kind, _ctx: Ctx<'_>, note: &str) {
        self.degrades.push((kind, note.to_string()));
    }
    fn tick(&mut self, _kind: Kind, _n: u64) {}
    fn fail(&mut self, kind: Kind, _ctx: Ctx<'_>, note: &str) -> Loud {
        Loud {
            kind,
            note: note.to_string(),
        }
    }
}

impl Dummy {
    /// 计数：note 串恰等于给定值的降级条数。
    fn count_note(&self, note: &str) -> usize {
        self.degrades
            .iter()
            .filter(|(_, seen)| seen.as_str() == note)
            .count()
    }
}

/// 唯一临时目录（每次调用一个新目录）。
fn temp_dir(tag: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "kernel-store-pack-export-{tag}-{}-{stamp}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// 钟面（`turn` / `hour` / `tick`）。
fn when(turn: i64) -> When {
    When {
        turn,
        hour: Some(8.0),
        tick: 0,
        day: None,
    }
}

/// 事件行（11 键）：`kind` 取六值闭集内的串，`successors` 落盘恒空。
fn event(eid: i64, kind: &str, turn: i64) -> Event {
    Event {
        eid,
        kind: kind.to_string(),
        who: vec![String::from("甲")],
        when: when(turn),
        r#where: String::from("厅"),
        text: format!("第{eid}句"),
        cause_eid: None,
        successors: Vec::new(),
        dependencies: Vec::new(),
        is_major: Some(false),
        death: Some(false),
    }
}

/// 边行（4 键）。
fn edge(src: i64, dst: i64) -> Edge {
    Edge {
        src,
        dst,
        rel: String::from("causes"),
        conf: 0.5,
    }
}

/// 原子行（9 键）。
fn atom(aid: i64) -> Atom {
    Atom {
        aid,
        kind: String::from("event"),
        who: String::from("甲"),
        when: when(1),
        r#where: String::from("厅"),
        content: String::from("内容"),
        prev: None,
        evidence: Vec::new(),
        tags: Vec::new(),
    }
}

/// 状态面（5 键）。
fn snapshot() -> Snapshot {
    Snapshot {
        version: kernel::schema::consts::SCHEMA_VERSION,
        turn: 2,
        hour: Some(8.0),
        tick: 0,
        entries: std::collections::BTreeMap::new(),
    }
}

/// 驱力面（4 键）。
fn needs() -> Needs {
    Needs {
        libido_supply: 0.5,
        narcissistic_supply: 0.5,
        safety: 0.5,
        superego_pressure: 0.2,
    }
}

/// 人格面（6 必填 + 2 可选）。
fn persona() -> Persona {
    Persona {
        freud_id: String::from("id-1"),
        freud_core_conflict: String::from("冲突"),
        freud_defenses: vec![String::from("否认")],
        jung_archetype: String::from("原型"),
        jung_individuation_stage: String::from("阶段"),
        consistency_rules: vec![String::from("规则")],
        freud_superego: None,
        jung_shadow: None,
    }
}

/// 角色行（16 键）。
fn row() -> Row {
    Row {
        name: String::from("甲"),
        alive: true,
        location: String::from("厅"),
        needs: Some(needs()),
        anxiety: Some(Anxiety::Calm),
        aggression: Some(0.1),
        persona: Some(persona()),
        goals: vec![String::from("目标")],
        psyche: json!({ "mood": "平静" }),
        orders: Vec::new(),
        reflections: Vec::new(),
        trajectory: Vec::new(),
        debts: vec![Debt {
            who: String::from("乙"),
            amount: 1.0,
            reason: String::from("旧账"),
        }],
        whispers: Vec::new(),
        state_authority: Authority::Simulation,
        psyche_authority: Authority::Simulation,
    }
}

/// 基线事件：两个回合（回合 1：一个动作 + 一句对话；回合 2：一个动作）。
fn base_events() -> Vec<Event> {
    vec![
        event(1, "act", 1),
        event(2, "speech", 1),
        event(3, "act", 2),
    ]
}

/// 入参组装（调用方的借用聚合）。
fn inputs<'a>(
    run_dir: &'a Path,
    events: &'a [Event],
    atoms: &'a [Atom],
    edges: &'a [Edge],
    world_state: &'a Snapshot,
    agent_rows: &'a [Row],
) -> Inputs<'a> {
    Inputs {
        run_dir,
        events,
        atoms,
        edges,
        world_state,
        agent_rows,
    }
}

/// 导出成功：落盘档回读仍过十三闸（闸 5–8、11 的落盘面全过），且落盘字节与返回的包同源。
#[test]
fn 导出成功_落盘档回读仍过十三闸() {
    let dir = temp_dir("ok");
    let events = base_events();
    let atoms = vec![atom(1)];
    let edges = vec![edge(1, 2)];
    let state = snapshot();
    let rows = vec![row()];

    let mut sink = Dummy::default();
    let pack = export_pack(
        inputs(&dir, &events, &atoms, &edges, &state, &rows),
        None,
        &mut sink,
    )
    .unwrap();

    // 落盘面：档在 `run_dir` 下，名字固定。
    let path = dir.join("material_pack.json");
    assert!(path.exists(), "素材包未落盘：{}", path.display());

    // 落盘档回读：十三闸全过（闸 5–8、11 在落盘面上成立）。
    let reread = kernel::schema::material_pack::Pack::from_file(&path).unwrap();
    assert_matches!(reread.validate(), Ok(()));

    // 返回的 pack 与写进文件的是同一份值（逐字节相等）。
    let on_disk = std::fs::read_to_string(&path).unwrap();
    let expected = canonical_json(&serde_json::to_value(&pack).unwrap()).unwrap();
    assert_eq!(on_disk.as_bytes(), expected.as_bytes());
}

/// 闸 5：事件行不合法 → 导出被拒（契约校验面），不落半份档。
#[test]
fn 闸五_事件行不合法_导出被拒() {
    let dir = temp_dir("g5");
    let events = vec![event(1, "not-a-kind", 1)];
    let atoms = vec![atom(1)];
    let edges = vec![edge(1, 2)];
    let state = snapshot();
    let rows = vec![row()];

    let mut sink = Dummy::default();
    let err = export_pack(
        inputs(&dir, &events, &atoms, &edges, &state, &rows),
        None,
        &mut sink,
    )
    .unwrap_err();
    assert_matches!(err, Error::Schema(_));
    assert!(
        !dir.join("material_pack.json").exists(),
        "被拒的导出不得落盘"
    );
}

/// 闸 6：边行不合法 → 导出被拒。
#[test]
fn 闸六_边行不合法_导出被拒() {
    let dir = temp_dir("g6");
    let events = base_events();
    let atoms = vec![atom(1)];
    let edges = vec![edge(1, 1)];
    let state = snapshot();
    let rows = vec![row()];

    let mut sink = Dummy::default();
    let err = export_pack(
        inputs(&dir, &events, &atoms, &edges, &state, &rows),
        None,
        &mut sink,
    )
    .unwrap_err();
    assert_matches!(err, Error::Schema(_));
    assert!(
        !dir.join("material_pack.json").exists(),
        "被拒的导出不得落盘"
    );
}

/// 闸 7：原子行不合法 → 导出被拒。
#[test]
fn 闸七_原子行不合法_导出被拒() {
    let dir = temp_dir("g7");
    let events = base_events();
    let mut bad = atom(1);
    bad.kind = String::from("not-a-type");
    let atoms = vec![bad];
    let edges = vec![edge(1, 2)];
    let state = snapshot();
    let rows = vec![row()];

    let mut sink = Dummy::default();
    let err = export_pack(
        inputs(&dir, &events, &atoms, &edges, &state, &rows),
        None,
        &mut sink,
    )
    .unwrap_err();
    assert_matches!(err, Error::Schema(_));
    assert!(
        !dir.join("material_pack.json").exists(),
        "被拒的导出不得落盘"
    );
}

/// 闸 8：状态面不合法 → 导出被拒。
#[test]
fn 闸八_状态面不合法_导出被拒() {
    let dir = temp_dir("g8");
    let events = base_events();
    let atoms = vec![atom(1)];
    let edges = vec![edge(1, 2)];
    let mut bad = snapshot();
    bad.version = 99;
    let rows = vec![row()];

    let mut sink = Dummy::default();
    let err = export_pack(
        inputs(&dir, &events, &atoms, &edges, &bad, &rows),
        None,
        &mut sink,
    )
    .unwrap_err();
    assert_matches!(err, Error::Schema(_));
    assert!(
        !dir.join("material_pack.json").exists(),
        "被拒的导出不得落盘"
    );
}

/// 闸 11：`log_tail` 必须是事件投影的纯函数——两侧各自 canonical 后逐字节相等。
#[test]
fn 闸十一_log_tail_是事件投影的纯函数() {
    let dir = temp_dir("g11");
    let events = base_events();
    let atoms = vec![atom(1)];
    let edges = vec![edge(1, 2)];
    let state = snapshot();
    let rows = vec![row()];

    let mut sink = Dummy::default();
    let pack = export_pack(
        inputs(&dir, &events, &atoms, &edges, &state, &rows),
        None,
        &mut sink,
    )
    .unwrap();

    let projected = project_log_tail(&events, None);
    let left = canonical_json(&serde_json::to_value(&projected).unwrap()).unwrap();
    let right = canonical_json(&serde_json::to_value(pack.log_tail()).unwrap()).unwrap();
    assert_eq!(left.as_bytes(), right.as_bytes());

    // 落盘档里的 `log_tail` 同样与投影逐字节相等（闸 11 在落盘面上成立）。
    let on_disk: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("material_pack.json")).unwrap())
            .unwrap();
    let tail = on_disk.get("log_tail").unwrap();
    assert_eq!(left.as_bytes(), canonical_json(tail).unwrap().as_bytes());
}

/// 截断：`per_turn` 截断时 `truncated == true` 且假 Sink 收到恰一条
/// `material_pack.tail_truncated` 记账。
#[test]
fn 截断时_truncated_为真且_记账恰一条() {
    let dir = temp_dir("trunc");
    let events = base_events();
    let atoms = vec![atom(1)];
    let edges = vec![edge(1, 2)];
    let state = snapshot();
    let rows = vec![row()];

    let mut sink = Dummy::default();
    let pack = export_pack(
        inputs(&dir, &events, &atoms, &edges, &state, &rows),
        NonZeroU32::new(1),
        &mut sink,
    )
    .unwrap();

    assert!(pack.index().truncated, "截断时 truncated 必须为真");
    assert_eq!(pack.log_tail().len(), 1, "截断后只留尾部一个回合");
    // 闸 11 在截断面同样成立：`log_tail` 与同 `per_turn` 的投影逐字节相等。
    let projected = project_log_tail(&events, NonZeroU32::new(1));
    let left = canonical_json(&serde_json::to_value(&projected).unwrap()).unwrap();
    let right = canonical_json(&serde_json::to_value(pack.log_tail()).unwrap()).unwrap();
    assert_eq!(left.as_bytes(), right.as_bytes());
    assert_eq!(
        sink.count_note("material_pack.tail_truncated"),
        1,
        "截断记账必须恰一条：{:?}",
        sink.degrades
    );
    assert!(
        sink.degrades
            .iter()
            .any(|(kind, note)| *kind == Kind::MaterialPackTailTruncated
                && note == "material_pack.tail_truncated"),
        "截断记账的 kind / note 不符：{:?}",
        sink.degrades
    );
}

/// 不截断：`per_turn = None` 时 `truncated == false`，且无截断记账。
#[test]
fn per_turn_为_none_时_truncated_为假() {
    let dir = temp_dir("full");
    let events = base_events();
    let atoms = vec![atom(1)];
    let edges = vec![edge(1, 2)];
    let state = snapshot();
    let rows = vec![row()];

    let mut sink = Dummy::default();
    let pack = export_pack(
        inputs(&dir, &events, &atoms, &edges, &state, &rows),
        None,
        &mut sink,
    )
    .unwrap();

    assert!(!pack.index().truncated, "不截断时 truncated 必须为假");
    assert_eq!(pack.log_tail().len(), 2, "不截断时 log_tail 为全量回合");
    assert_eq!(sink.count_note("material_pack.tail_truncated"), 0);
}

/// 内容指纹两次计算相等（同值导出 ⇒ 同指纹；指纹口径只在 L1 一份实现）。
#[test]
fn 内容指纹两次导出相等() {
    let dir_a = temp_dir("digest-a");
    let dir_b = temp_dir("digest-b");
    let events = base_events();
    let atoms = vec![atom(1)];
    let edges = vec![edge(1, 2)];
    let state = snapshot();
    let rows = vec![row()];

    let mut sink = Dummy::default();
    let first = export_pack(
        inputs(&dir_a, &events, &atoms, &edges, &state, &rows),
        None,
        &mut sink,
    )
    .unwrap();
    let second = export_pack(
        inputs(&dir_b, &events, &atoms, &edges, &state, &rows),
        None,
        &mut sink,
    )
    .unwrap();

    assert_eq!(first.material_digest(), second.material_digest());
    assert_eq!(first.contract_digest(), second.contract_digest());
}

/// 活钟条目（引擎提交后写入的 `entries["clock"]`）。
fn clock_entry(turn: i64, hour: Option<f64>, tick: i64, day: Option<u32>) -> Entry {
    Entry {
        value: json!({
            "turn": turn,
            "hour": hour,
            "tick": tick,
            "day": day,
        }),
        etype: String::from("map"),
        rev: 1,
        last_aid: None,
    }
}

/// 冻结快照 `turn = 0`、事件已走到活回合时，导出必须跟 `entries["clock"]` 的活钟，
/// 不得把 pack.clock / world_state 停在 0。
#[test]
fn 冻结快照导出跟活钟条目而不停在回合零() {
    let dir = temp_dir("live-clock");
    let events = base_events();
    let atoms = vec![atom(1)];
    let edges = vec![edge(1, 2)];
    let mut state = snapshot();
    state.turn = 0;
    state.hour = None;
    state.tick = 0;
    state
        .entries
        .insert(String::from("clock"), clock_entry(2, Some(8.0), 0, Some(1)));
    let rows = vec![row()];

    let mut sink = Dummy::default();
    let pack = export_pack(
        inputs(&dir, &events, &atoms, &edges, &state, &rows),
        None,
        &mut sink,
    )
    .unwrap();

    assert_eq!(pack.clock().turn, 2, "导出钟必须是活回合，不是冻结的 0");
    assert_eq!(pack.clock().hour, Some(8.0));
    assert_eq!(pack.world_state().turn, 2);
    assert_eq!(pack.clock().day, Some(1), "调用方未给日序时从活钟条目取");
}

/// 调用方不传 `day` 时，导出不得丢掉活钟条目里的日序。
#[test]
fn 未传日序时从活钟条目补上_clock_day() {
    let dir = temp_dir("day-from-entry");
    let events = base_events();
    let atoms = vec![atom(1)];
    let edges = vec![edge(1, 2)];
    let mut state = snapshot();
    state
        .entries
        .insert(String::from("clock"), clock_entry(2, Some(8.0), 0, Some(3)));
    let rows = vec![row()];

    let mut sink = Dummy::default();
    let pack = export_pack_with_day(
        inputs(&dir, &events, &atoms, &edges, &state, &rows),
        None,
        None,
        &mut sink,
    )
    .unwrap();

    assert_eq!(pack.clock().day, Some(3));
    let on_disk: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("material_pack.json")).unwrap())
            .unwrap();
    assert_eq!(on_disk["clock"]["day"], json!(3));
}

/// 事件回合超前于装配钟时导出 fail-closed，不落半份档。
#[test]
fn 事件回合超前于装配钟_导出被拒() {
    let dir = temp_dir("event-ahead");
    let events = base_events();
    let atoms = vec![atom(1)];
    let edges = vec![edge(1, 2)];
    let mut state = snapshot();
    state.turn = 0;
    let rows = vec![row()];

    let mut sink = Dummy::default();
    let err = export_pack(
        inputs(&dir, &events, &atoms, &edges, &state, &rows),
        None,
        &mut sink,
    )
    .unwrap_err();
    assert_matches!(err, Error::Schema(_));
    assert!(
        !dir.join("material_pack.json").exists(),
        "被拒的导出不得落盘"
    );
}
