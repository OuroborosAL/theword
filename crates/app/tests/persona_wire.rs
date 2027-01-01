//! 人格模板进入规划提示词、心理增信合成与死者跳过的接线回归。
//!
//! 全程离线：不触网、不跑完整 chain。

#![expect(clippy::expect_used, reason = "测试：夹具装配失败即测试失败")]
#![expect(clippy::unwrap_used, reason = "测试")]

use std::sync::atomic::{AtomicU64, Ordering};

use kernel::schema::material_pack::Persona;
use kernel::schema::port::{Ask, Cancel, Pending, Reply, Request};
use serde_json::json;
use world::asm::world::{ActorBrief, Perception};

fn sample_persona() -> Persona {
    Persona {
        freud_id: "保守".to_string(),
        freud_core_conflict: "索取与自守".to_string(),
        freud_defenses: vec!["理智化".to_string()],
        jung_archetype: "孤儿".to_string(),
        jung_individuation_stage: "分离".to_string(),
        consistency_rules: vec!["不轻信承诺".to_string()],
        freud_superego: None,
        jung_shadow: None,
    }
}

fn sample_perception() -> Perception {
    Perception {
        actor: "甲".to_string(),
        location: Some("茶馆".to_string()),
        places: vec!["茶馆".to_string(), "码头".to_string()],
        other_agents: vec!["乙".to_string()],
        co_located_agents: vec!["乙".to_string()],
        ambient_light: Some(0.8),
        reputation: 0.2,
        memories: vec!["旧记忆".to_string()],
        world_rules: vec!["夜间禁斗".to_string()],
        weather_level: 0.5,
        weather_text: "晴".to_string(),
        turn: 3,
        hour: Some(10.0),
        items: Vec::new(),
        beliefs: Vec::new(),
    }
}

fn sample_brief() -> ActorBrief {
    ActorBrief {
        actor: "甲".to_string(),
        location: Some("茶馆".to_string()),
        faction: Some("青帮".to_string()),
        co_located_agents: vec!["乙".to_string()],
        other_agents: vec!["乙".to_string()],
        needs: std::collections::BTreeMap::new(),
        balances: std::collections::BTreeMap::new(),
        debts: Vec::new(),
        whispers: Vec::new(),
        trust_map: std::collections::BTreeMap::new(),
        items: Vec::new(),
        beliefs: Vec::new(),
        faction_stances: std::collections::BTreeMap::new(),
        exposure_dose: 0.0,
        reputation: 0.2,
        day: 1,
        hour: Some(10.0),
        turn: 3,
        weather_level: 0.5,
        weather_text: "晴".to_string(),
        ambient_light: Some(0.8),
    }
}

struct CountingAsk {
    asked: AtomicU64,
    reply: &'static str,
}

impl Ask for CountingAsk {
    fn ask<'a>(&'a self, _req: &'a Request) -> Pending<'a> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        let text = self.reply.to_string();
        Box::pin(async move { Ok(Reply { text }) })
    }
}

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|span| span.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!(
        "app-persona-wire-{tag}-{}-{nanos}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn planner_prompt_contains_persona_templates_when_persona_present() {
    let persona = sample_persona();
    let templates = app::pipeline::persona_template_lines(&persona);
    assert!(
        !templates.is_empty(),
        "有取值的人格轴应产出模板短句：{templates:?}"
    );
    assert!(
        templates
            .iter()
            .any(|line| line.starts_with("jung.archetype:")),
        "模板短句应带轴名：{templates:?}"
    );

    let from_json = app::pipeline::planner_persona_templates_from_json(Some(
        serde_json::to_value(&persona).expect("persona json"),
    ));
    assert_eq!(from_json, templates);
    assert!(
        app::pipeline::planner_persona_templates_from_json(None).is_empty(),
        "画像缺席时应为空数组"
    );

    let user = app::planner::build_brief_prompt_json_with_templates(
        &sample_perception(),
        &sample_brief(),
        &["查明真相".to_string()],
        &from_json,
        app::planner::PLANNER_PROMPT_CHAR_BUDGET,
    );
    let parsed: serde_json::Value = serde_json::from_str(&user).unwrap();
    let rows = parsed["persona_templates"].as_array().unwrap();
    assert_eq!(rows.len(), templates.len());
    assert!(
        rows.iter().any(|row| row
            .as_str()
            .is_some_and(|text| text.contains("jung.archetype"))),
        "规划提示词应含人格模板：{rows:?}"
    );
}

#[test]
fn persona_axis_templates_are_invoked_by_planner_helper() {
    let persona = sample_persona();
    let axis = app::pipeline::persona_axis_templates(&persona);
    let lines = app::pipeline::persona_template_lines(&persona);
    assert_eq!(axis.len(), lines.len());
    assert!(!axis.is_empty());
    for (template, line) in axis.iter().zip(lines.iter()) {
        assert_eq!(
            line,
            &format!("{}: {}", template.axis.key(), template.guidance)
        );
    }
}

#[test]
fn psyche_synthesis_falls_back_when_stored_json_is_empty() {
    let persona = sample_persona();
    let synthesized = app::pipeline::psyche_from_persona(&persona);
    assert_eq!(synthesized.freud.id, "保守");
    assert_eq!(synthesized.freud.core_conflict, "索取与自守");
    assert_eq!(synthesized.jung.archetype, "孤儿");
    assert_eq!(synthesized.jung.individuation_stage, "分离");
    assert_eq!(
        synthesized.consistency_rules,
        vec!["不轻信承诺".to_string()]
    );
    assert!(synthesized.freud.ego.is_empty());
    assert!(synthesized.jung.functions.is_empty());

    let empty = json!({});
    let from_empty = app::pipeline::psyche_for_persona_augment(Some(&empty), &persona);
    assert_eq!(from_empty.freud.id, synthesized.freud.id);
    assert_eq!(from_empty.jung.archetype, synthesized.jung.archetype);

    let stored = json!({
        "freud": {
            "id": "林",
            "core_conflict": "信任与防御"
        },
        "jung": {
            "archetype": "守望者",
            "individuation_stage": "初期"
        }
    });
    let parsed = app::pipeline::psyche_for_persona_augment(Some(&stored), &persona);
    assert_eq!(parsed.freud.id, "林");
    assert_eq!(parsed.jung.archetype, "守望者");
}

#[tokio::test]
async fn augment_skips_dead_actor_and_keeps_persona_on_empty_reply() {
    let dir = temp_dir("augment-gate");
    std::fs::write(
        dir.join("state.json"),
        r#"{"entries":{"agent/甲/alive":{"value":true}}}"#,
    )
    .unwrap();
    assert!(app::pipeline::agent_alive(&dir, "甲"));

    let persona = sample_persona();
    let psyche = app::pipeline::psyche_from_persona(&persona);
    let live = CountingAsk {
        asked: AtomicU64::new(0),
        reply: "{}",
    };
    let mut ledger = app::wiring::decon_ledger();
    let kept = app::pipeline::augment_persona_from_psyche_if_alive_until(
        &dir,
        "甲",
        &live,
        &mut ledger,
        &persona,
        &psyche,
        &Cancel::new(),
    )
    .await
    .expect("living actor may augment");
    assert!(live.asked.load(Ordering::SeqCst) >= 1);
    assert_eq!(
        serde_json::to_value(&kept).expect("kept json"),
        serde_json::to_value(&persona).expect("persona json"),
        "空回包应降级并保持原画像"
    );

    std::fs::write(
        dir.join("state.json"),
        r#"{"entries":{"agent/甲/alive":{"value":false}}}"#,
    )
    .unwrap();
    assert!(!app::pipeline::agent_alive(&dir, "甲"));
    let dead = CountingAsk {
        asked: AtomicU64::new(0),
        reply: r#"{"freud.id":"外放"}"#,
    };
    let mut dead_ledger = app::wiring::decon_ledger();
    let skipped = app::pipeline::augment_persona_from_psyche_if_alive_until(
        &dir,
        "甲",
        &dead,
        &mut dead_ledger,
        &persona,
        &psyche,
        &Cancel::new(),
    )
    .await;
    assert!(skipped.is_none(), "死者必须跳过心理增信");
    assert_eq!(dead.asked.load(Ordering::SeqCst), 0);

    let cancel = Cancel::new();
    cancel.cancel();
    std::fs::write(
        dir.join("state.json"),
        r#"{"entries":{"agent/甲/alive":{"value":true}}}"#,
    )
    .unwrap();
    let cancelled = CountingAsk {
        asked: AtomicU64::new(0),
        reply: r#"{"freud.id":"外放"}"#,
    };
    let mut cancel_ledger = app::wiring::decon_ledger();
    let skipped_cancel = app::pipeline::augment_persona_from_psyche_if_alive_until(
        &dir,
        "甲",
        &cancelled,
        &mut cancel_ledger,
        &persona,
        &psyche,
        &cancel,
    )
    .await;
    assert!(skipped_cancel.is_none(), "取消后不得派发心理增信");
    assert_eq!(cancelled.asked.load(Ordering::SeqCst), 0);

    let _ = std::fs::remove_dir_all(&dir);
}
