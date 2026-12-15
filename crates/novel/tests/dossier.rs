//! `novel::dossier` 的验收：快照确定性、关系桶只收边表成员、patch 五语义、摘要长度受限。

#![expect(clippy::unwrap_used, reason = "测试")]

use std::collections::BTreeMap;

use kernel_schema::consts::SCHEMA_VERSION;
use kernel_schema::material_pack::{Authority, Index, Pack, Row, project_log_tail};
use kernel_schema::model::{Atom, Edge, Entry as StateEntry, Event, Snapshot, When};
use narrative_core::adapter_worldsim::{View, build_story_world_view};
use serde_json::{Value, json};

use novel::dossier::{Card, Entry, Policy, card_context, merge_patch, snapshot_card};

/// 一条事件行的 11 键面（`01-契约与错误面.md:498-512-476`）。
fn event(eid: i64, kind: &str, who: &str, turn: i64, hour: f64, place: &str, text: &str) -> Event {
    serde_json::from_value(json!({
        "eid": eid,
        "kind": kind,
        "who": [who],
        "when": { "turn": turn, "hour": hour, "tick": 0 },
        "where": place,
        "text": text,
        "cause_eid": null,
        "successors": [],
        "dependencies": [],
        "is_major": false,
        "death": false
    }))
    .unwrap()
}

/// 一条角色行（16 键；`needs` 4 键、`persona` 6 必填键）。
fn row(name: &str, place: &str, psyche: Value) -> Row {
    serde_json::from_value(json!({
        "name": name,
        "alive": true,
        "location": place,
        "needs": {
            "libido_supply": 0.5,
            "narcissistic_supply": 0.5,
            "safety": 0.5,
            "superego_pressure": 0.5
        },
        "anxiety": "现实",
        "aggression": 0.2,
        "persona": {
            "freud.id": "压抑型观察者",
            "freud.core_conflict": "求真与自保",
            "freud.defenses": ["理智化"],
            "jung.archetype": "守夜人",
            "jung.individuation_stage": "整合",
            "consistency_rules": ["不违背潮位事实"]
        },
        "goals": ["查清失火旧案"],
        "psyche": psyche,
        "orders": [],
        "reflections": [],
        "trajectory": [],
        "debts": [],
        "whispers": [],
        "state_authority": "Simulation",
        "psyche_authority": "Simulation"
    }))
    .unwrap()
}

/// 夹具世界：两名角色、三事件两拍、两条边（一条 `about` 进边表、一条 `causes` 不进）、
/// 关系表里有一条**边表没有**的关系（`甲→丙`，不许进卡）。
fn view() -> View {
    let events = vec![
        event(
            1,
            "act",
            "甲",
            1,
            9.0,
            "旧码头仓库",
            "甲在旧码头仓库清点货单",
        ),
        event(2, "speech", "乙", 1, 9.5, "码头栈桥", "乙说账目对不上"),
        event(3, "act", "甲", 2, 10.0, "旧码头仓库", "甲锁上仓库"),
    ];
    let agents = vec![
        row(
            "甲",
            "旧码头仓库",
            json!({ "mood": "紧绷", "summary": "守夜人" }),
        ),
        row("乙", "码头栈桥", json!({ "mood": "警觉" })),
    ];
    let edges = vec![
        Edge {
            src: 1,
            dst: 2,
            rel: String::from("about"),
            conf: 0.9,
        },
        Edge {
            src: 1,
            dst: 3,
            rel: String::from("causes"),
            conf: 0.5,
        },
    ];
    let atoms = vec![Atom {
        aid: 1,
        kind: String::from("event"),
        who: String::from("甲"),
        when: When {
            turn: 1,
            hour: Some(9.0),
            tick: 0,
            day: None,
        },
        r#where: String::from("旧码头仓库"),
        content: String::from("清点货单"),
        prev: None,
        evidence: vec![1],
        tags: Vec::new(),
    }];
    let mut entries: BTreeMap<String, StateEntry> = BTreeMap::new();
    let _ = entries.insert(
        String::from("relations"),
        StateEntry {
            value: json!({ "甲→丙": { "pred": "rival" } }),
            etype: String::from("map"),
            rev: 1,
            last_aid: None,
        },
    );
    let index = Index {
        n_agents: 2,
        n_events: 3,
        n_edges: 2,
        n_atoms: 1,
        n_turns: 2,
        turn_from: 1,
        turn_to: 2,
        eid_from: 1,
        eid_to: 3,
        per_turn: None,
        truncated: false,
        unmapped: Vec::new(),
        read_reports: Vec::new(),
    };
    let clock = When {
        turn: 2,
        hour: Some(10.0),
        tick: 0,
        day: None,
    };
    let snapshot = Snapshot {
        version: SCHEMA_VERSION,
        turn: 2,
        hour: Some(10.0),
        tick: 0,
        entries,
    };
    let log_tail = project_log_tail(&events, None);
    let pack = Pack::new(
        SCHEMA_VERSION,
        Authority::Simulation,
        clock,
        snapshot,
        agents,
        events,
        edges,
        atoms,
        log_tail,
        index,
    )
    .unwrap();
    build_story_world_view(&pack).unwrap()
}

/// 一桶三条目：甲 / 乙 / 丙（容量与老化阈值由用例指定）。
fn card(miss_remove: u32, cap: usize) -> Card {
    let mut card = Card::with_limits(miss_remove, cap);
    for (key, value) in [
        ("甲", json!({ "loc": "旧码头仓库", "status": "守夜人" })),
        ("乙", json!({ "loc": "码头栈桥" })),
        ("丙", json!({ "loc": "账房" })),
    ] {
        let _ = card
            .entities
            .insert(String::from(key), Entry { value, misses: 0 });
    }
    card
}

#[test]
fn snapshot_card_is_deterministic() {
    let view = view();
    let first = snapshot_card(&view, 24);
    let second = snapshot_card(&view, 24);
    assert_eq!(first, second);
    assert_eq!(
        first.entities.get("甲").unwrap().value,
        json!({ "loc": "旧码头仓库", "status": "守夜人" })
    );
    assert_eq!(
        first.places.get("旧码头仓库").unwrap().value,
        json!({ "known": true })
    );
}

#[test]
fn snapshot_card_relations_only_from_edge_table() {
    let view = view();
    let card = snapshot_card(&view, 24);
    // 边表里的 `about` 边（1 → 2）进卡；`causes` 边不进。
    assert!(card.relations.contains_key("1→2"));
    assert!(!card.relations.contains_key("1→3"));
    // 关系表里有、边表里没有的关系不进卡。
    assert!(!card.relations.contains_key("甲→丙"));
}

#[test]
fn merge_patch_deletes_on_null() {
    let mut card = card(3, 24);
    let report = merge_patch(
        &mut card,
        &json!({ "entries": { "entities": { "甲": null } } }),
        &Policy::default(),
    );
    assert_eq!(report.removed, 1);
    // 缺失计数只按「patch 未提及」记：本次 patch 只点名 `甲`，同桶的 `乙` / `丙` 未被提及，
    // 故各递增一次（合计 2），且都未达阈值（`miss_remove = 3`），仍留在卡里。
    //
    // 原断言写的是 `0`（把「本桶有条目面」误读成「未提及者不计缺失」），与规格钉死的缺失
    // 语义相反：`specs/novel.md:844` 的 patch 五语义里「缺失计数递增」正指未被点名的条目；
    // 参照实现 `storygen/dossier.py:82-93` 对 `patch_bucket` 里没有的每个键 `miss += 1`。
    // 同文件的 `merge_patch_counts_misses` 已按此口径断言（`entries: {}` 时三条皆计缺失），
    // 两处必须一致，故此处按规格改为 `2`。
    assert_eq!(report.missing, 2);
    assert!(!card.entities.contains_key("甲"));
    assert!(card.entities.contains_key("乙"));
}

#[test]
fn merge_patch_shallow_merges_object() {
    let mut card = card(3, 24);
    let report = merge_patch(
        &mut card,
        &json!({ "entries": { "entities": { "甲": { "status": "换了岗位" } } } }),
        &Policy::default(),
    );
    assert_eq!(report.removed, 0);
    assert_eq!(
        card.entities.get("甲").unwrap().value,
        json!({ "loc": "旧码头仓库", "status": "换了岗位" })
    );
    assert_eq!(card.entities.get("甲").unwrap().misses, 0);
}

#[test]
fn merge_patch_counts_misses() {
    let mut card = card(5, 24);
    let report = merge_patch(&mut card, &json!({ "entries": {} }), &Policy::default());
    assert_eq!(report.missing, 3);
    assert_eq!(report.aged_out, 0);
    assert_eq!(card.entities.get("甲").unwrap().misses, 1);
}

#[test]
fn merge_patch_ages_out_at_threshold() {
    let mut card = card(2, 24);
    let _first = merge_patch(&mut card, &json!({ "entries": {} }), &Policy::default());
    assert_eq!(card.entities.get("甲").unwrap().misses, 1);
    let second = merge_patch(&mut card, &json!({ "entries": {} }), &Policy::default());
    assert_eq!(second.aged_out, 3);
    assert!(card.entities.is_empty());
}

#[test]
fn merge_patch_evicts_largest_misses() {
    let mut card = card(10, 2);
    let report = merge_patch(
        &mut card,
        &json!({ "entries": { "entities": { "甲": { "loc": "x" }, "乙": { "loc": "y" } } } }),
        &Policy::default(),
    );
    assert_eq!(report.evicted, 1);
    assert_eq!(card.entities.len(), 2);
    assert!(!card.entities.contains_key("丙"));
    assert!(card.entities.contains_key("甲"));
    assert!(card.entities.contains_key("乙"));
}

#[test]
fn card_context_is_capped() {
    let card = snapshot_card(&view(), 24);
    let text = card_context(&card, 12);
    assert!(
        text.chars().count() <= 12,
        "摘要长度 {} 超过上限 12",
        text.chars().count()
    );
    let full = card_context(&card, 4096);
    assert!(full.contains("甲"));
    assert!(full.contains("旧码头仓库"));
}
