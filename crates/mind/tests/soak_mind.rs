//! 多回合心智联调压测：串联记忆检索/压实、跨回合 BDI 状态机、创伤衰减与情绪传染、
//! 以及自由 JSON `psyche_from_value` 边界。

#![expect(clippy::unwrap_used, reason = "集成测试")]

use mind::persona::psyche_conf::psyche_from_value;
use mind::sim::bdi::{BdiSnapshot, BdiTransition, IntentSnapshot};
use mind::sim::drives::{apply_trauma_decay, emotion_contagion, trauma_drive_bias};
use mind::sim::intents::Status;
use mind::sim::memory::{
    MemoryCandidate, MemoryQuery, MemorySource, compact_summary, rank_memories,
};
use serde_json::json;

#[test]
fn memory_hundred_plus_candidates_ranking_and_compaction_soak() {
    let mut items = Vec::with_capacity(120);
    for i in 0..120_i64 {
        let source = match i % 3 {
            0 => MemorySource::Seen,
            1 => MemorySource::Heard,
            _ => MemorySource::Whisper,
        };
        let is_major = i == 7 || i == 42 || i == 88;
        let text = match i {
            7 => "林在码头亲眼目睹账本失窃并立誓追查".to_owned(),
            42 => "陈在钟楼密会披露内鬼线索".to_owned(),
            88 => "港口仓库爆发火灾".to_owned(),
            _ => format!("第{i}回合的日常集市见闻"),
        };
        let location = if i == 7 || i % 10 == 0 {
            Some("码头".to_owned())
        } else {
            Some("集市".to_owned())
        };
        let actors = if i == 7 {
            vec!["林".to_owned(), "陈".to_owned()]
        } else {
            vec!["甲".to_owned()]
        };
        items.push(MemoryCandidate {
            eid: i + 1,
            text,
            turn: i,
            is_major,
            source,
            actors,
            location,
        });
    }

    let actors = vec!["林".to_owned(), "陈".to_owned()];
    let keywords = vec!["账本".to_owned(), "失窃".to_owned()];
    let query = MemoryQuery {
        current_turn: 120,
        location: Some("码头"),
        actors: &actors,
        keywords: &keywords,
        limit: 5,
    };

    let top = rank_memories(&items, &query);
    assert_eq!(top.len(), 5);
    assert_eq!(top[0].eid, 8, "重大且多维度命中的旧记忆必须排第一");

    let summary = compact_summary(&items, 12);
    assert_eq!(summary.len(), 12);
    assert!(summary[0].contains("[重大]"));
    assert!(summary[1].contains("[重大]"));
    assert!(summary[2].contains("[重大]"));
    assert!(compact_summary(&items, 0).is_empty());
}

#[test]
fn bdi_fifty_step_lifecycle_with_per_step_json_roundtrip() {
    let mut bdi = BdiSnapshot::new("护送药材");
    bdi.active_intents.push(IntentSnapshot {
        text: "护送药材".to_owned(),
        status: Status::Open,
        priority: 0.9,
        agent: "林".to_owned(),
    });

    let mut progressed_count = 0_u32;
    let mut stalled_count = 0_u32;
    let mut replan_count = 0_u32;
    let mut completed_steps = 0_u32;
    let mut abandoned_steps = 0_u32;

    for step in 0..50_u32 {
        let phase = step % 10;
        let outcome = match phase {
            0..=2 => bdi.step(&format!("目标-{}", step / 10), true, false),
            3..=6 => bdi.step(&format!("目标-{}", step / 10), false, true),
            7 => bdi.step(&format!("替代-{}", step / 10), true, false),
            8 => bdi.mark_completed(&format!("替代-{}", step / 10)),
            _ => bdi.mark_abandoned(&format!("放弃-{}", step / 10)),
        };

        match outcome {
            BdiTransition::Progressed => progressed_count += 1,
            BdiTransition::Stalled => stalled_count += 1,
            BdiTransition::ReplanRequired => replan_count += 1,
            BdiTransition::Completed => completed_steps += 1,
            BdiTransition::Abandoned => abandoned_steps += 1,
        }

        // Every single turn survives full JSON persistence roundtrip.
        let encoded = bdi.to_json();
        let decoded = BdiSnapshot::from_json(&encoded).unwrap();
        assert_eq!(decoded.schema_version, BdiSnapshot::SCHEMA_VERSION);
        assert_eq!(decoded.completed_count, bdi.completed_count);
        assert_eq!(decoded.abandoned_count, bdi.abandoned_count);
        bdi = decoded;
    }

    assert!(progressed_count > 0);
    assert!(stalled_count > 0);
    assert_eq!(completed_steps, 5);
    assert_eq!(abandoned_steps, 5);
    assert_eq!(bdi.completed_count, 5);
    assert!(bdi.abandoned_count >= u64::from(abandoned_steps) + u64::from(replan_count));
}

#[test]
fn drives_trauma_decay_and_multi_agent_contagion_converge_with_nan_guards() {
    let mut stress = 0.95_f64;
    for _ in 0..40 {
        let next = apply_trauma_decay(stress, 0.08);
        assert!(next.is_finite() && (0.0..=1.0).contains(&next));
        assert!(next <= stress);
        assert!(trauma_drive_bias(next) <= trauma_drive_bias(stress));
        stress = next;
    }
    assert!(stress < 0.05);

    // Multi-agent anxiety contagion converges monotonically in spread and stays bounded.
    let mut anxieties = [0.1_f64, 0.9, 0.5, 0.2];
    let spread_of = |xs: &[f64]| {
        let min = xs.iter().copied().fold(f64::INFINITY, f64::min);
        let max = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        max - min
    };
    let initial_spread = spread_of(&anxieties);
    for _ in 0..25 {
        let snapshot = anxieties;
        for i in 0..snapshot.len() {
            let mut peers = Vec::with_capacity(snapshot.len());
            for (j, &val) in snapshot.iter().enumerate() {
                if i != j {
                    peers.push(val);
                }
            }
            // Inject a NaN peer to confirm full non-finite isolation.
            peers.push(f64::NAN);
            let next = emotion_contagion(snapshot[i], &peers, 0.25);
            assert!(next.is_finite() && (0.0..=1.0).contains(&next));
            anxieties[i] = next;
        }
    }
    let final_spread = spread_of(&anxieties);
    assert!(final_spread < initial_spread * 0.05);
    assert_eq!(apply_trauma_decay(f64::NAN, 0.5), 0.0);
    assert_eq!(trauma_drive_bias(f64::INFINITY), 0.0);
}

#[test]
fn psyche_from_value_boundary_matrix() {
    // Full multi-format valid input.
    let rich = json!({
        "freud": {
            "id": "沈",
            "ego": "冷静",
            "superego": "誓约",
            "core_conflict": "忠义与自保",
            "defenses": [
                ["压抑", "沉默"],
                {"mechanism": "理智化", "evidence": "拆解利弊"},
                "否认"
            ]
        },
        "jung": {
            "archetype": "守护者",
            "persona": "执事",
            "shadow": "复仇欲",
            "functions": {"dominant": "Si", "auxiliary": "Te"},
            "individuation_stage": "整合"
        },
        "consistency_rules": ["绝不先毁约"],
        "ooc_risks": ["冲动背叛"],
        "evidence": [["我守门", "责任感"]],
        "state": {"mood": "沉静"},
        "ooc_canon_suspend": [["失守", "0.9"]]
    });
    let parsed = psyche_from_value(&rich).unwrap();
    assert_eq!(parsed.freud.id, "沈");
    assert_eq!(parsed.freud.defenses.len(), 3);
    assert_eq!(parsed.jung.functions.len(), 2);

    // Minimal required-only input.
    let minimal = json!({
        "freud": {"id": "甲", "core_conflict": "求生"},
        "jung": {"archetype": "孤儿", "individuation_stage": "分离"}
    });
    let min_parsed = psyche_from_value(&minimal).unwrap();
    assert!(min_parsed.freud.defenses.is_empty());
    assert!(min_parsed.consistency_rules.is_empty());

    // Malformed variants all return None cleanly without panicking.
    let bad_cases = [
        json!(null),
        json!([]),
        json!("text"),
        json!({"freud": {"id": "甲"}}),
        json!({"freud": {"id": 123, "core_conflict": "x"}, "jung": {"archetype": "a", "individuation_stage": "b"}}),
        json!({"freud": {"id": "甲", "core_conflict": "x", "defenses": [["only-one"]]}, "jung": {"archetype": "a", "individuation_stage": "b"}}),
        json!({"freud": {"id": "甲", "core_conflict": "x"}, "jung": {"archetype": "a", "individuation_stage": "b"}, "state": {"mood": 42}}),
    ];
    for case in &bad_cases {
        assert!(
            psyche_from_value(case).is_none(),
            "expected None for {case}"
        );
    }
}
