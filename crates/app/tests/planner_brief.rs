//! 规划器 brief 提示词接线回归：`items` / `beliefs` / `faction_stances` 进入 JSON，
//! 且超预算时先裁 memories/whispers/world_rules，再裁 beliefs、再裁 items。

#![expect(clippy::unwrap_used, reason = "测试")]

use world::asm::world::{ActorBrief, Perception};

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
    let mut needs = std::collections::BTreeMap::new();
    needs.insert("safety".to_string(), 0.75);
    let mut balances = std::collections::BTreeMap::new();
    balances.insert("钱".to_string(), 100);
    let mut trust_map = std::collections::BTreeMap::new();
    trust_map.insert("乙".to_string(), 0.6);
    let mut faction_stances = std::collections::BTreeMap::new();
    faction_stances.insert("暗盟".to_string(), -0.5);
    ActorBrief {
        actor: "甲".to_string(),
        location: Some("茶馆".to_string()),
        faction: Some("青帮".to_string()),
        co_located_agents: vec!["乙".to_string()],
        other_agents: vec!["乙".to_string()],
        needs,
        balances,
        debts: Vec::new(),
        whispers: vec!["耳闻A".to_string()],
        trust_map,
        items: vec![serde_json::json!({"id":"seal_01","name":"青铜印章","owner":"甲"})],
        beliefs: vec![serde_json::json!({
            "subject":"茶馆",
            "claim":"井水可饮",
            "confidence":0.8,
            "source":"自知",
            "secret":false
        })],
        faction_stances,
        exposure_dose: 0.15,
        reputation: 0.2,
        day: 1,
        hour: Some(10.0),
        turn: 3,
        weather_level: 0.5,
        weather_text: "晴".to_string(),
        ambient_light: Some(0.8),
    }
}

#[test]
fn planner_prompt_json_contains_items_beliefs_faction_stances() {
    let perception = sample_perception();
    let brief = sample_brief();
    let user = app::planner::build_brief_prompt_json(
        &perception,
        &brief,
        &["查明真相".to_string()],
        app::planner::PLANNER_PROMPT_CHAR_BUDGET,
    );
    let parsed: serde_json::Value = serde_json::from_str(&user).unwrap();
    assert!(parsed.get("items").and_then(|v| v.as_array()).is_some());
    assert!(parsed.get("beliefs").and_then(|v| v.as_array()).is_some());
    assert!(
        parsed
            .get("faction_stances")
            .and_then(|v| v.as_object())
            .is_some()
    );
    assert_eq!(parsed["items"][0]["id"], "seal_01");
    assert_eq!(parsed["beliefs"][0]["claim"], "井水可饮");
    assert_eq!(parsed["faction_stances"]["暗盟"], -0.5);

    let idx_rep = user.find("\"reputation\"").unwrap();
    let idx_items = user.find("\"items\"").unwrap();
    let idx_beliefs = user.find("\"beliefs\"").unwrap();
    let idx_stances = user.find("\"faction_stances\"").unwrap();
    let idx_whispers = user.find("\"whispers\"").unwrap();
    let idx_memories = user.find("\"memories\"").unwrap();
    assert!(
        idx_rep < idx_items
            && idx_items < idx_beliefs
            && idx_beliefs < idx_stances
            && idx_stances < idx_whispers
            && idx_whispers < idx_memories,
        "KV 动态尾顺序应为 reputation → items → beliefs → faction_stances → whispers → memories"
    );
}

#[test]
fn planner_prompt_trims_beliefs_then_items_after_tails() {
    let mut perception = sample_perception();
    perception.memories.clear();
    perception.world_rules.clear();
    let mut brief = sample_brief();
    brief.whispers.clear();
    brief.beliefs = vec![
        serde_json::json!({"subject":"茶馆","claim":"信念甲","confidence":0.9}),
        serde_json::json!({"subject":"茶馆","claim":"信念乙很长很长很长很长很长很长","confidence":0.8}),
    ];
    brief.items = vec![
        serde_json::json!({"id":"seal_01","name":"青铜印章甲很长很长很长很长"}),
        serde_json::json!({"id":"seal_02","name":"青铜印章乙很长很长很长很长"}),
    ];

    let full = app::planner::build_brief_prompt_json(&perception, &brief, &[], 10_000);
    let budget = full.chars().count().saturating_sub(8);
    let trimmed = app::planner::build_brief_prompt_json(&perception, &brief, &[], budget);
    let parsed: serde_json::Value = serde_json::from_str(&trimmed).unwrap();
    let beliefs = parsed["beliefs"].as_array().unwrap();
    let items = parsed["items"].as_array().unwrap();
    assert!(
        beliefs.len() < 2 || items.len() < 2,
        "尾项已空且超预算时应裁信念或物品：beliefs={beliefs:?} items={items:?}"
    );
    if beliefs.len() == 2 {
        assert!(
            items.len() < 2,
            "信念尚未裁完时不应先裁物品：items={items:?}"
        );
    }
    assert!(parsed.get("faction_stances").is_some());
}

#[test]
fn planner_prompt_json_contains_persona_templates_when_present() {
    let perception = sample_perception();
    let brief = sample_brief();
    let templates = vec![
        "jung.archetype: 原型取向：孤儿原型下的自立倾向，不主动依附既有秩序。".to_string(),
        "freud.id: 驱力取向保守：先争取当下能拿到的满足，回避需要延迟满足的安排。".to_string(),
    ];
    let user = app::planner::build_brief_prompt_json_with_templates(
        &perception,
        &brief,
        &["查明真相".to_string()],
        &templates,
        app::planner::PLANNER_PROMPT_CHAR_BUDGET,
    );
    let parsed: serde_json::Value = serde_json::from_str(&user).unwrap();
    let rows = parsed["persona_templates"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0], templates[0]);
    assert!(parsed.get("actor").is_some());
    assert!(parsed.get("goals").is_some());

    let empty = app::planner::build_brief_prompt_json(
        &perception,
        &brief,
        &["查明真相".to_string()],
        app::planner::PLANNER_PROMPT_CHAR_BUDGET,
    );
    let empty_parsed: serde_json::Value = serde_json::from_str(&empty).unwrap();
    assert_eq!(
        empty_parsed["persona_templates"].as_array().unwrap().len(),
        0,
        "画像缺席时应写入空 persona_templates 数组"
    );
}

#[test]
fn planner_prompt_trims_persona_templates_after_tails_before_beliefs() {
    let mut perception = sample_perception();
    perception.memories.clear();
    perception.world_rules.clear();
    let mut brief = sample_brief();
    brief.whispers.clear();
    brief.beliefs = vec![
        serde_json::json!({"subject":"茶馆","claim":"信念甲","confidence":0.9}),
        serde_json::json!({"subject":"茶馆","claim":"信念乙","confidence":0.8}),
    ];
    brief.items = vec![
        serde_json::json!({"id":"seal_01","name":"青铜印章甲"}),
        serde_json::json!({"id":"seal_02","name":"青铜印章乙"}),
    ];
    let templates = vec![
        "jung.archetype: 模板甲很长很长很长很长很长很长很长很长".to_string(),
        "freud.id: 模板乙很长很长很长很长很长很长很长很长很长".to_string(),
    ];
    let full = app::planner::build_brief_prompt_json_with_templates(
        &perception,
        &brief,
        &[],
        &templates,
        10_000,
    );
    let budget = full.chars().count().saturating_sub(8);
    let trimmed = app::planner::build_brief_prompt_json_with_templates(
        &perception,
        &brief,
        &[],
        &templates,
        budget,
    );
    let parsed: serde_json::Value = serde_json::from_str(&trimmed).unwrap();
    let kept_templates = parsed["persona_templates"].as_array().unwrap();
    let beliefs = parsed["beliefs"].as_array().unwrap();
    let items = parsed["items"].as_array().unwrap();
    assert!(
        kept_templates.len() < 2,
        "尾项已空且超预算时应先裁 persona_templates：{kept_templates:?}"
    );
    assert_eq!(beliefs.len(), 2, "模板尚未裁完时不应先裁信念");
    assert_eq!(items.len(), 2, "模板尚未裁完时不应先裁物品");
    assert!(parsed.get("actor").is_some());
    assert!(parsed.get("location").is_some());
    assert!(parsed.get("goals").is_some());
}

#[test]
fn parse_proposal_reads_in_loop_self_report() {
    let perception = sample_perception();
    let parsed = app::planner::parse_proposal(
        r#"{"kind":"act","action":"继续观察","in_loop":true}"#,
        &perception,
    )
    .unwrap();
    assert!(parsed.in_loop);
    let silent =
        app::planner::parse_proposal(r#"{"kind":"act","action":"继续观察"}"#, &perception).unwrap();
    assert!(!silent.in_loop);
}
