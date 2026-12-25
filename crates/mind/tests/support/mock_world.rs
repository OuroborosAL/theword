//! 素材包 mock 世界：三十拍世界 + 十一键事件行序列。
//!
//! 世界形状：三十拍（每拍两事件：甲的动作 + 乙的话语；第一拍的乙事件是「发现」类，用于覆盖
//! 三向分流的第三条支路），共六十行十一键事件行；两名角色、两条边（`about` 与 `causes` 各一）、
//! 一条原子；状态条目五项（`af_world` / `economy` / `relations` / `crowd_flavor` / `state_frame`）。
//!
//! 全程零网络：夹具是本地临时目录里的两份档（素材包 JSON + 事件流 JSONL）。

#![expect(clippy::expect_used, reason = "测试")]

use std::collections::BTreeMap;
use std::path::PathBuf;

use kernel::schema::consts::{Axis, SCHEMA_VERSION};
use kernel::schema::frame::{Frame, Hour};
use kernel::schema::material_pack::{
    Anxiety, Authority, Debt, Index, Needs, Pack, Persona, Row, project_log_tail,
};
use kernel::schema::model::{Atom, Edge, Entry, Event, Snapshot, When};
use serde_json::{Value, json};

/// mock 世界：素材包 + 事件序列。
#[derive(Clone, Debug)]
pub(crate) struct Mock {
    /// 素材包（十二键顶层闭集）。
    pub pack: Pack,
    /// 事件序列（六十行，十一键闭合）。
    pub events: Vec<Event>,
}

/// 落盘档路径。
#[derive(Clone, Debug)]
pub(crate) struct Paths {
    /// 素材包档路径。
    pub pack: PathBuf,
    /// 事件流档路径。
    pub events: PathBuf,
}

/// 构造 mock 世界（三十拍，每拍两事件）。
pub(crate) fn mock() -> Mock {
    let agents = vec![row("甲", "旧码头仓库"), row("乙", "码头栈桥")];
    let events = events();
    let edges = vec![
        Edge {
            src: 1,
            dst: 2,
            rel: String::from("about"),
            conf: 0.9,
        },
        Edge {
            src: 2,
            dst: 3,
            rel: String::from("causes"),
            conf: 0.8,
        },
    ];
    let atoms = vec![Atom {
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
        content: String::from("甲撬开仓库的旧锁，在货单背面抄下一串编号"),
        prev: None,
        evidence: vec![1],
        tags: vec![String::from("失火旧案")],
    }];
    let log_tail = project_log_tail(&events, None);
    let index = Index {
        n_agents: 2,
        n_events: 60,
        n_edges: 2,
        n_atoms: 1,
        n_turns: 30,
        turn_from: 1,
        turn_to: 30,
        eid_from: 1,
        eid_to: 60,
        per_turn: None,
        truncated: false,
        unmapped: Vec::new(),
        read_reports: Vec::new(),
    };
    let snapshot = Snapshot {
        version: SCHEMA_VERSION,
        turn: 30,
        hour: Some(22.75),
        tick: 1,
        entries: entries(),
    };
    let clock = When {
        turn: 30,
        hour: Some(22.75),
        tick: 1,
        day: None,
    };
    let pack = Pack::new(
        SCHEMA_VERSION,
        Authority::Simulation,
        clock,
        snapshot,
        agents,
        events.clone(),
        edges,
        atoms,
        log_tail,
        index,
    )
    .expect("素材包可装配");
    Mock { pack, events }
}

/// 素材包的 JSON 文本（十二键顶层闭集）。
pub(crate) fn pack_json(mock: &Mock) -> String {
    serde_json::to_string(&mock.pack).expect("素材包可序列化")
}

/// 事件流的 JSONL 文本（每行一个十一键事件行）。
pub(crate) fn events_jsonl(mock: &Mock) -> String {
    let mut lines: Vec<String> = Vec::new();
    for event in &mock.events {
        lines.push(serde_json::to_string(event).expect("事件行可序列化"));
    }
    lines.join("\n")
}

/// 把 mock 世界落成两份档（素材包 JSON + 事件流 JSONL），返回两条路径。
///
/// 落点：系统临时目录下的 `narrative_core_adapter_<tag>_<进程号>`（同进程内按 tag 区分）。
pub(crate) fn write_mock_world(tag: &str, mock: &Mock) -> Paths {
    let dir = std::env::temp_dir().join(format!(
        "narrative_core_adapter_{tag}_{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).expect("临时目录可建");
    let pack = dir.join("material_pack.json");
    let events = dir.join("events.jsonl");
    std::fs::write(&pack, pack_json(mock)).expect("素材包可写");
    std::fs::write(&events, events_jsonl(mock)).expect("事件流可写");
    Paths { pack, events }
}

/// 角色行（十六键闭合）。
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

/// 事件序列：三十拍，每拍两事件（甲的动作 + 乙的话语；第一拍的乙事件是「发现」类）。
fn events() -> Vec<Event> {
    let mut events: Vec<Event> = Vec::new();
    // 拍号先以 `i32` 递增再 `i64::from` 提到 `When::turn`：`f64::from` 没有 `i64` 实现
    for idx in 0..30i32 {
        let turn = i64::from(idx + 1);
        let hour = 8.0 + f64::from(idx) * 0.5;
        let eid_a = 2 * (turn - 1) + 1;
        let eid_b = eid_a + 1;
        let cause_a = if eid_a == 1 { None } else { Some(eid_a - 1) };
        events.push(Event {
            eid: eid_a,
            kind: String::from(Axis::Act.as_str()),
            who: vec![String::from("甲")],
            when: When {
                turn,
                hour: Some(hour),
                tick: 0,
                day: None,
            },
            r#where: String::from("旧码头仓库"),
            text: format!("甲在旧码头仓库清点第{turn}批货单"),
            cause_eid: cause_a,
            successors: Vec::new(),
            dependencies: Vec::new(),
            is_major: Some(turn == 30),
            death: Some(false),
        });
        let kind_b = if turn == 1 {
            Axis::Finding.as_str()
        } else {
            Axis::Speech.as_str()
        };
        let text_b = if turn == 1 {
            String::from("乙发现潮位淹不到仓库")
        } else {
            format!("乙说第{turn}笔账对不上")
        };
        events.push(Event {
            eid: eid_b,
            kind: String::from(kind_b),
            who: vec![String::from("乙")],
            when: When {
                turn,
                hour: Some(hour + 0.25),
                tick: 1,
                day: None,
            },
            r#where: String::from("码头栈桥"),
            text: text_b,
            cause_eid: Some(eid_a),
            successors: Vec::new(),
            dependencies: Vec::new(),
            is_major: Some(false),
            death: Some(false),
        });
    }
    events
}

/// 状态条目面（五项）。
fn entries() -> BTreeMap<String, Entry> {
    let mut entries = BTreeMap::new();
    entries.insert(String::from("af_world"), entry(af_world(), "map"));
    entries.insert(
        String::from("economy"),
        entry(
            json!({ "obligations": [{ "who": "甲", "amount": 100.0 }] }),
            "map",
        ),
    );
    entries.insert(
        String::from("relations"),
        entry(json!({ "甲→乙": "旧债" }), "map"),
    );
    entries.insert(
        String::from("crowd_flavor"),
        entry(Value::String(String::from("码头夜市的嘈杂")), "scalar"),
    );
    entries.insert(String::from("state_frame"), entry(frame_value(), "map"));
    entries
}

/// 状态条目（四键）。
fn entry(value: Value, etype: &str) -> Entry {
    Entry {
        value,
        etype: String::from(etype),
        rev: 1,
        last_aid: None,
    }
}

/// 世界背景面（六键骨架的读侧投影）。
fn af_world() -> Value {
    json!({
        "world_class": { "type": "现实主义", "era": "当代" },
        "world_rules": [{ "content": "潮位与仓库高度的物理事实不可违背" }],
        "world_baseline": {},
        "world_chain": [{ "node": "失火旧案" }, { "node": "假账" }]
    })
}

/// 画面层帧（帧通道：叙事侧只以只读容器持有）。
fn frame_value() -> Value {
    let frame = Frame {
        hour: 8.0,
        daylight: 0.3,
        phase: Hour::Chen,
        night: false,
        text: String::from("辰时，天光渐明"),
    };
    serde_json::to_value(frame).expect("帧可序列化")
}
