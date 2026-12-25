#![expect(clippy::unwrap_used, reason = "测试")]

//! 素材包契约面的闸与形状用例（规格 §3 `material_pack.rs` 的测试清单：
//! `cargo test -p kernel_schema --test material_pack`）。
//!
//! 断言宏用工作区唯一实现 `support::assert_matches`（标准库 `std::assert_matches` 在 1.99 仍未稳定；
//! 见 `rewrite/crates/support/src/lib.rs`）。
//!
//! 全程内存构造：不读盘内容、不触网——唯一的落盘接触是「缺档」用例里一个确定不存在的路径。

use std::collections::BTreeMap;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};

use kernel::schema::material_pack::{
    Anxiety, Authority, Debt, Error, Index, Kind, Needs, Outcome, Pack, Persona, Report, Row, Slot,
    project_log_tail,
};
use kernel::schema::model::{Atom, Digest, Edge, Event, Snapshot, When};
use kernel::schema::value::canonical_json;
use serde_json::{Value, json};
use support::assert_matches;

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
        version: 1,
        turn: 1,
        hour: Some(8.0),
        tick: 0,
        entries: BTreeMap::new(),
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

/// 索引面（13 键）：计数与基线包的内容对齐。
fn index() -> Index {
    Index {
        n_agents: 1,
        n_events: 2,
        n_edges: 1,
        n_atoms: 1,
        n_turns: 1,
        turn_from: 1,
        turn_to: 1,
        eid_from: 1,
        eid_to: 2,
        per_turn: None,
        truncated: false,
        unmapped: Vec::new(),
        read_reports: Vec::new(),
    }
}

/// 基线事件：一个动作 + 一句对话，同一回合。
fn base_events() -> Vec<Event> {
    vec![event(1, "act", 1), event(2, "speech", 1)]
}

/// 基线包：十三闸全过。
fn base_pack() -> Pack {
    let events = base_events();
    let log_tail = project_log_tail(&events, None);
    Pack::new(
        1,
        Authority::Simulation,
        when(1),
        snapshot(),
        vec![row()],
        events,
        vec![edge(1, 2)],
        vec![atom(1)],
        log_tail,
        index(),
    )
    .unwrap()
}

/// 包 → JSON 值 → 改一处 → 读回（读回只过反序列化期，不过闸）。
fn reread(pack: &Pack, patch: impl FnOnce(&mut Value)) -> Result<Pack, Error> {
    let mut value = serde_json::to_value(pack).unwrap();
    patch(&mut value);
    let text = serde_json::to_string(&value).unwrap();
    Pack::from_json(Path::new("material_pack.json"), &text)
}

/// 合法包过十三闸。
#[test]
fn 合法包过十三闸() {
    assert_matches!(base_pack().validate(), Ok(()));
}

/// 闸 1：顶层多余键在反序列化期即拒。
#[test]
fn 闸一_顶层多余键在反序列化期被拒() {
    let pack = base_pack();
    let err = reread(&pack, |value| {
        value
            .as_object_mut()
            .unwrap()
            .insert(String::from("extra"), json!(1));
    })
    .unwrap_err();
    assert_matches!(err, Error::Shape { .. });
}

/// 闸 2：契约版本漂移被拒。
#[test]
fn 闸二_版本漂移被拒() {
    let events = base_events();
    let pack = Pack::new(
        99,
        Authority::Simulation,
        when(1),
        snapshot(),
        vec![row()],
        events.clone(),
        vec![edge(1, 2)],
        vec![atom(1)],
        project_log_tail(&events, None),
        index(),
    )
    .unwrap();
    let err = pack.validate().unwrap_err();
    assert_matches!(err, Error::VersionMismatch { got: 99, want: 1 });
}

/// 闸 3：形状指纹不符被拒。
#[test]
fn 闸三_形状指纹不符被拒() {
    let pack = base_pack();
    let other = Digest::of_text("别的形状").to_string();
    let err = reread(&pack, |value| {
        value
            .as_object_mut()
            .unwrap()
            .insert(String::from("contract_digest"), Value::String(other));
    })
    .unwrap()
    .validate()
    .unwrap_err();
    assert_matches!(err, Error::ContractDigestMismatch { .. });
}

/// 闸 4：内容指纹不符被拒。
#[test]
fn 闸四_内容指纹不符被拒() {
    let pack = base_pack();
    let other = Digest::of_text("别的内容").to_string();
    let err = reread(&pack, |value| {
        value
            .as_object_mut()
            .unwrap()
            .insert(String::from("material_digest"), Value::String(other));
    })
    .unwrap()
    .validate()
    .unwrap_err();
    assert_matches!(err, Error::MaterialDigestMismatch { .. });
}

/// 闸 5：事件行不合法被拒。
#[test]
fn 闸五_事件行不合法被拒() {
    let events = vec![event(1, "not-a-kind", 1), event(2, "speech", 1)];
    let pack = Pack::new(
        1,
        Authority::Simulation,
        when(1),
        snapshot(),
        vec![row()],
        events.clone(),
        vec![edge(1, 2)],
        vec![atom(1)],
        project_log_tail(&events, None),
        index(),
    )
    .unwrap();
    let err = pack.validate().unwrap_err();
    assert_matches!(err, Error::BadEventRow { eid: 1 });
}

/// 闸 6：边行不合法被拒。
#[test]
fn 闸六_边行不合法被拒() {
    let events = base_events();
    let pack = Pack::new(
        1,
        Authority::Simulation,
        when(1),
        snapshot(),
        vec![row()],
        events.clone(),
        vec![edge(1, 1)],
        vec![atom(1)],
        project_log_tail(&events, None),
        index(),
    )
    .unwrap();
    let err = pack.validate().unwrap_err();
    assert_matches!(err, Error::BadEdgeRow { src: 1, dst: 1 });
}

/// 闸 7：原子行不合法被拒。
#[test]
fn 闸七_原子行不合法被拒() {
    let events = base_events();
    let mut bad = atom(1);
    bad.kind = String::from("not-a-type");
    let pack = Pack::new(
        1,
        Authority::Simulation,
        when(1),
        snapshot(),
        vec![row()],
        events.clone(),
        vec![edge(1, 2)],
        vec![bad],
        project_log_tail(&events, None),
        index(),
    )
    .unwrap();
    let err = pack.validate().unwrap_err();
    assert_matches!(err, Error::BadAtomRow { aid: 1 });
}

/// 闸 8：状态面不合法被拒。
#[test]
fn 闸八_状态面不合法被拒() {
    let events = base_events();
    let mut bad = snapshot();
    bad.version = 99;
    let pack = Pack::new(
        1,
        Authority::Simulation,
        when(1),
        bad,
        vec![row()],
        events.clone(),
        vec![edge(1, 2)],
        vec![atom(1)],
        project_log_tail(&events, None),
        index(),
    )
    .unwrap();
    let err = pack.validate().unwrap_err();
    assert_matches!(err, Error::BadWorldState { .. });
}

/// 闸 9：钟与状态不同步被拒。
#[test]
fn 闸九_钟与状态不同步被拒() {
    let events = base_events();
    let pack = Pack::new(
        1,
        Authority::Simulation,
        when(2),
        snapshot(),
        vec![row()],
        events.clone(),
        vec![edge(1, 2)],
        vec![atom(1)],
        project_log_tail(&events, None),
        index(),
    )
    .unwrap();
    let err = pack.validate().unwrap_err();
    assert_matches!(err, Error::ClockStateMismatch { field: "turn" });
}

/// 闸 10：角色行形状漂移被拒。
#[test]
fn 闸十_角色行形状漂移被拒() {
    let pack = base_pack();
    let err = reread(&pack, |value| {
        value["agents"][0]
            .as_object_mut()
            .unwrap()
            .insert(String::from("extra"), json!(1));
    })
    .unwrap_err();
    assert_matches!(err, Error::AgentRowShape { .. });
}

/// 闸 11：`log_tail` 不得成为第二真源；合法包两侧各过一次 canonical JSON 后字节相等。
#[test]
fn 闸十一_log_tail_不得成为第二真源() {
    let events = base_events();
    let mut log_tail = project_log_tail(&events, None);
    log_tail[0].actions[0].text = String::from("被篡改的句子");
    let pack = Pack::new(
        1,
        Authority::Simulation,
        when(1),
        snapshot(),
        vec![row()],
        events,
        vec![edge(1, 2)],
        vec![atom(1)],
        log_tail,
        index(),
    )
    .unwrap();
    let err = pack.validate().unwrap_err();
    assert_matches!(err, Error::GateMismatch { .. });

    let pack = base_pack();
    let projected = project_log_tail(pack.events(), pack.index().per_turn);
    let left = canonical_json(&serde_json::to_value(pack.log_tail()).unwrap()).unwrap();
    let right = canonical_json(&serde_json::to_value(projected).unwrap()).unwrap();
    assert_eq!(left.as_bytes(), right.as_bytes());
}

/// 闸 12：索引与内容不自洽被拒。
#[test]
fn 闸十二_索引与内容不自洽被拒() {
    let events = base_events();
    let mut bad_index = index();
    bad_index.n_agents = 2;
    let pack = Pack::new(
        1,
        Authority::Simulation,
        when(1),
        snapshot(),
        vec![row()],
        events.clone(),
        vec![edge(1, 2)],
        vec![atom(1)],
        project_log_tail(&events, None),
        bad_index,
    )
    .unwrap();
    let err = pack.validate().unwrap_err();
    assert_matches!(err, Error::IndexInconsistent { field: "n_agents" });
}

/// 闸 13：读面报告不自洽被拒。
#[test]
fn 闸十三_读面报告不自洽被拒() {
    let events = base_events();
    let mut bad_index = index();
    bad_index.read_reports = vec![Report {
        stream: Kind::Atoms,
        path: String::from("atoms.json"),
        ok: 1,
        degraded: 1,
        rejected: 0,
        outcome: Outcome::Ok,
    }];
    let pack = Pack::new(
        1,
        Authority::Simulation,
        when(1),
        snapshot(),
        vec![row()],
        events.clone(),
        vec![edge(1, 2)],
        vec![atom(1)],
        project_log_tail(&events, None),
        bad_index,
    )
    .unwrap();
    let err = pack.validate().unwrap_err();
    assert_matches!(
        err,
        Error::ReadReportMismatch {
            stream: Kind::Atoms
        }
    );
}

/// 多余键：事件行 / 边行 / 原子行 / 回合槽各喂一次，反序列化均失败且错误是 `Error::Shape`。
#[test]
fn 行内多余键被拒() {
    let pack = base_pack();

    let err = reread(&pack, |value| {
        value["events"][0]
            .as_object_mut()
            .unwrap()
            .insert(String::from("extra"), json!(1));
    })
    .unwrap_err();
    assert_matches!(err, Error::Shape { .. });

    let err = reread(&pack, |value| {
        value["edges"][0]
            .as_object_mut()
            .unwrap()
            .insert(String::from("extra"), json!(1));
    })
    .unwrap_err();
    assert_matches!(err, Error::Shape { .. });

    let err = reread(&pack, |value| {
        value["atoms"][0]
            .as_object_mut()
            .unwrap()
            .insert(String::from("extra"), json!(1));
    })
    .unwrap_err();
    assert_matches!(err, Error::Shape { .. });

    let err = reread(&pack, |value| {
        value["log_tail"][0]
            .as_object_mut()
            .unwrap()
            .insert(String::from("extra"), json!(1));
    })
    .unwrap_err();
    assert_matches!(err, Error::Shape { .. });
}

/// 缺键（非闸变体 `Missing`）。
#[test]
fn 缺键被拒() {
    let pack = base_pack();
    let err = reread(&pack, |value| {
        value.as_object_mut().unwrap().remove("version");
    })
    .unwrap_err();
    assert_matches!(err, Error::Missing { field: "version" });
}

/// 缺档（非闸变体 `MissingFile`）：路径确定不存在。
#[test]
fn 缺档被拒() {
    let err = Pack::from_file(Path::new("__不存在的目录__/material_pack.json")).unwrap_err();
    assert_matches!(err, Error::MissingFile { .. });
}

/// 坏档（非闸变体 `BadFile`）：文本不是 JSON。
#[test]
fn 坏档被拒() {
    let err = Pack::from_json(Path::new("material_pack.json"), "{ 这不是 JSON").unwrap_err();
    assert_matches!(err, Error::BadFile { .. });
}

/// 坏行（非闸变体 `KindOutOfSet`）：行值越出闭集。
#[test]
fn 坏行被拒() {
    let pack = base_pack();
    let err = reread(&pack, |value| {
        value["agents"][0]
            .as_object_mut()
            .unwrap()
            .insert(String::from("anxiety"), Value::String(String::from("焦虑")));
    })
    .unwrap_err();
    assert_matches!(err, Error::KindOutOfSet { .. });
}

/// `Error` 的 17 个变体（13 个闸变体 + 4 个非闸变体）各一个用例。
#[test]
fn 十七个变体各可构造且可判别() {
    let digest = Digest::of_text("样例");
    let errors = vec![
        Error::Shape {
            extra: vec![String::from("extra")],
        },
        Error::VersionMismatch { got: 2, want: 1 },
        Error::ContractDigestMismatch {
            got: digest,
            want: digest,
        },
        Error::MaterialDigestMismatch {
            got: digest,
            want: digest,
        },
        Error::BadEventRow { eid: 1 },
        Error::BadEdgeRow { src: 1, dst: 2 },
        Error::BadAtomRow { aid: 1 },
        Error::BadWorldState {
            field: "world_state",
        },
        Error::ClockStateMismatch { field: "turn" },
        Error::AgentRowShape {
            name: String::from("甲"),
        },
        Error::GateMismatch {
            why: String::from("why"),
        },
        Error::IndexInconsistent { field: "n_agents" },
        Error::ReadReportMismatch {
            stream: Kind::Atoms,
        },
        Error::Missing { field: "version" },
        Error::MissingFile {
            path: PathBuf::from("a.json"),
        },
        Error::BadFile {
            path: PathBuf::from("a.json"),
        },
        Error::KindOutOfSet {
            kind: String::from("越集"),
        },
    ];
    assert_eq!(errors.len(), 17);
    for error in &errors {
        assert!(!error.to_string().is_empty());
    }
}

/// `Slot` 的序列化键集恰为六项。
#[test]
fn 槽的序列化键集恰为六项() {
    let slot = Slot {
        turn: 1,
        hour: Some(8.0),
        actions: Vec::new(),
        dialogue: Vec::new(),
        non_dialogue_events: Vec::new(),
        applied: Vec::new(),
    };
    let value = serde_json::to_value(&slot).unwrap();
    let object = value.as_object().unwrap();
    let mut keys: Vec<&str> = object.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        vec![
            "actions",
            "applied",
            "dialogue",
            "hour",
            "non_dialogue_events",
            "turn",
        ]
    );
}

/// 投影按事件类三向分流，并按 `per_turn` 保留尾部回合。
#[test]
fn 投影按事件类三向分流并按上限截断() {
    let events = vec![
        event(1, "act", 1),
        event(2, "speech", 1),
        event(3, "ledger", 1),
        event(4, "act", 2),
    ];
    let slots = project_log_tail(&events, None);
    assert_eq!(slots.len(), 2);
    assert_eq!(slots[0].actions.len(), 1);
    assert_eq!(slots[0].dialogue.len(), 1);
    assert_eq!(slots[0].non_dialogue_events.len(), 1);
    assert_eq!(slots[1].actions.len(), 1);
    assert_eq!(slots[1].dialogue.len(), 0);

    let capped = project_log_tail(&events, NonZeroU32::new(1));
    assert_eq!(capped.len(), 1);
    assert_eq!(capped[0].turn, 2);
}

/// 导演视图按「动作 → 对话 → 非对话事件」给出各行文本。
#[test]
fn 导演视图按三面给出文本() {
    let events = vec![
        event(1, "act", 1),
        event(2, "speech", 1),
        event(3, "ledger", 1),
    ];
    let slots = project_log_tail(&events, None);
    let texts: Vec<&str> = slots[0].director_view().collect();
    assert_eq!(texts, vec!["第1句", "第2句", "第3句"]);
}

/// 重放世界状态：合法包回吐状态面，钟与状态不同步的包被拒。
#[test]
fn 重放世界状态回吐状态面() {
    let pack = base_pack();
    let replayed = pack.replay_world_state().unwrap();
    assert_eq!(replayed.turn, pack.world_state().turn);
    assert_eq!(replayed.hour, pack.world_state().hour);

    let events = base_events();
    let mismatched = Pack::new(
        1,
        Authority::Simulation,
        when(2),
        snapshot(),
        vec![row()],
        events.clone(),
        vec![edge(1, 2)],
        vec![atom(1)],
        project_log_tail(&events, None),
        index(),
    )
    .unwrap();
    let err = mismatched.replay_world_state().unwrap_err();
    assert_matches!(err, Error::ClockStateMismatch { field: "turn" });
}

/// 读面报告自洽时通过。
#[test]
fn 读面报告自洽时通过() {
    let events = base_events();
    let mut good_index = index();
    good_index.read_reports = vec![Report {
        stream: Kind::Events,
        path: String::from("events.json"),
        ok: 2,
        degraded: 0,
        rejected: 0,
        outcome: Outcome::Ok,
    }];
    let pack = Pack::new(
        1,
        Authority::Simulation,
        when(1),
        snapshot(),
        vec![row()],
        events.clone(),
        vec![edge(1, 2)],
        vec![atom(1)],
        project_log_tail(&events, None),
        good_index,
    )
    .unwrap();
    assert_matches!(pack.validate(), Ok(()));
}
