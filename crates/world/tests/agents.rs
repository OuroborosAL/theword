//! 角色建档与驱力的验收用例（`specs/world_mech.md` §3「agents.rs」测试清单 + §4.4 测试
//! 文件清单）。
//!
//! 零网络：状态写口用 `kernel::store::Store`（crate 根聚合体）的临时目录实例，账口用本
//! 文件里的计数替身（实现 `kernel::schema::port::Sink`）；断言一律走 `Store` 的读面
//! （`state_mut()` 句柄口），不直接摸流件文件。

#![expect(clippy::unwrap_used, reason = "测试")]

use std::collections::BTreeMap;
use std::sync::Mutex;

use kernel::schema::consts::{Domain, Model};
use kernel::schema::material_pack::Persona;
use kernel::schema::model::When;
use kernel::schema::port::{Ctx, Kind, Loud, Sink};
use kernel::schema::schema_actor::{Agent, Mood, Need};
use support::assert_matches;

use world::mech::agents;
use world::mech::config;

#[path = "mech_common/mod.rs"]
mod common;

/// 计数替身账口：实现 `port::Sink`，只记条数与备注。
struct Ledger {
    /// 已记条目。
    entries: Mutex<Vec<(Kind, String)>>,
}

impl Ledger {
    /// 新替身账本（空）。
    fn new() -> Self {
        Self {
            entries: Mutex::new(Vec::new()),
        }
    }

    /// 已记条数。
    fn count(&self) -> usize {
        self.entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .len()
    }

    /// 记一条。
    fn push(&mut self, kind: Kind, note: &str) {
        self.entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push((kind, note.to_string()));
    }
}

impl Sink for Ledger {
    fn degrade(&mut self, kind: Kind, _ctx: Ctx<'_>, note: &str) {
        self.push(kind, note);
    }

    fn drop_item(&mut self, kind: Kind, _ctx: Ctx<'_>, note: &str) {
        self.push(kind, note);
    }

    fn tick(&mut self, kind: Kind, _n: u64) {
        self.push(kind, "tick");
    }

    fn fail(&mut self, kind: Kind, _ctx: Ctx<'_>, note: &str) -> Loud {
        self.push(kind, note);
        Loud {
            kind,
            note: note.to_string(),
        }
    }
}

/// `agents` 段（测试夹具；键面照 `crate::config::Agents` 的字段面）。
fn cfg() -> config::Agents {
    config::Agents {
        needs_baseline: needs_map(0.9),
        decay_per_hour: needs_map(0.05),
        threshold: needs_map(0.2),
        goal_cap: 3.0,
        anxiety_max: 1.0,
        aggression_max: 1.0,
        upkeep_safety_drop: 0.1,
        upkeep_aggression_bump: 0.2,
    }
}

/// 驱力四键的数值表（键名照参照实现 `worldsim/schema.py:51` 的四键）。
fn needs_map(value: f64) -> BTreeMap<String, f64> {
    BTreeMap::from([
        ("libido_supply".to_string(), value),
        ("narcissistic_supply".to_string(), value),
        ("safety".to_string(), value),
        ("superego_pressure".to_string(), value),
    ])
}

/// 时刻（回合 1）。
fn when() -> When {
    When {
        turn: 1,
        hour: Some(8.0),
        tick: 0,
        day: None,
    }
}

/// 驱力键（闭集单源在 L1；表外键取不到）。
fn key(name: &str) -> Need {
    Need::try_from(name).unwrap()
}

/// 完整画像（三标记齐备 ⇒ 对应基线取低档）。
fn persona() -> Persona {
    Persona {
        freud_id: "个体-甲".to_string(),
        freud_core_conflict: "冲突-甲".to_string(),
        freud_defenses: vec!["否认".to_string(), "投射".to_string()],
        jung_archetype: "原型-甲".to_string(),
        jung_individuation_stage: "阶段-甲".to_string(),
        consistency_rules: vec!["守约".to_string()],
        freud_superego: None,
        jung_shadow: None,
    }
}

/// 无三标记的画像（非全缺 ⇒ 不走模板占位；无标记 ⇒ 基线不降档）。
fn plain_persona() -> Persona {
    Persona {
        freud_id: String::new(),
        freud_core_conflict: String::new(),
        freud_defenses: Vec::new(),
        jung_archetype: "原型-甲".to_string(),
        jung_individuation_stage: "阶段-甲".to_string(),
        consistency_rules: vec!["守约".to_string()],
        freud_superego: None,
        jung_shadow: None,
    }
}

/// 空画像（六个字段全缺 ⇒ 模板占位）。
fn blank_persona() -> Persona {
    Persona {
        freud_id: String::new(),
        freud_core_conflict: String::new(),
        freud_defenses: Vec::new(),
        jung_archetype: String::new(),
        jung_individuation_stage: String::new(),
        consistency_rules: Vec::new(),
        freud_superego: None,
        jung_shadow: None,
    }
}

/// 临时状态写口（crate 根聚合体；临时目录随夹具一起活到用例结束）。
fn open_store(tag: &str) -> common::Fixture {
    common::Fixture::open(tag).unwrap()
}

/// needs 基线由 `agents` 段与阈值派生；三标记在场 ⇒ 对应基线取低档。
#[test]
fn baseline_is_derived_from_config() {
    let mut fx = open_store("agent-baseline");
    let mut ledger = Ledger::new();
    let agent = agents::build_agent(
        "甲",
        &persona(),
        &when(),
        &cfg(),
        &mut fx.store,
        &mut ledger,
    )
    .unwrap();
    assert_eq!(agent.needs.len(), Need::ALL.len());
    // 个体标识 / 核心冲突 / 防御 ≥ 2 ⇒ 三键取低档 min(0.9, 0.2) = 0.2。
    assert_eq!(agent.needs.get(&key("libido_supply")).copied(), Some(0.2));
    assert_eq!(
        agent.needs.get(&key("narcissistic_supply")).copied(),
        Some(0.2)
    );
    assert_eq!(agent.needs.get(&key("safety")).copied(), Some(0.2));
    // 超我压力无标记 ⇒ 保持基线。
    assert_eq!(
        agent.needs.get(&key("superego_pressure")).copied(),
        Some(0.9)
    );
    assert_eq!(ledger.count(), 0, "画像齐备时不发声");
}

/// 画像缺键走模板占位并出声；占位不冒充真画像（不降档）。
#[test]
fn missing_persona_falls_back_to_template_and_voices() {
    let mut fx = open_store("agent-template");
    let mut ledger = Ledger::new();
    let agent = agents::build_agent(
        "乙",
        &blank_persona(),
        &when(),
        &cfg(),
        &mut fx.store,
        &mut ledger,
    )
    .unwrap();
    assert_eq!(ledger.count(), 1, "画像全缺应出声一次（账上可查）");
    assert_eq!(agent.needs.get(&key("libido_supply")).copied(), Some(0.9));
    assert_eq!(agent.needs.get(&key("safety")).copied(), Some(0.9));
}

/// 建档七写落在状态写口（`Store` 的读面断言，不直接摸文件）。
#[test]
fn build_agent_writes_state_entries() {
    let mut fx = open_store("agent-write");
    let mut ledger = Ledger::new();
    agents::build_agent(
        "丙",
        &persona(),
        &when(),
        &cfg(),
        &mut fx.store,
        &mut ledger,
    )
    .unwrap();
    for need in Need::ALL {
        assert!(
            fx.store
                .state_mut()
                .read(&format!("agent/丙/{}", need.as_str()))
                .is_some(),
            "缺键面：agent/丙/{}",
            need.as_str()
        );
    }
    assert!(fx.store.state_mut().read("agent/丙/alive").is_some());
    assert!(fx.store.state_mut().read("agent/丙/anxiety").is_some());
    assert!(fx.store.state_mut().read("agent/丙/aggression").is_some());
}

/// 建档后 `agent/{name}/persona` 可读，且能还原为 L1 `Persona`。
#[test]
fn build_agent_writes_readable_persona_key() {
    let mut fx = open_store("agent-persona");
    let mut ledger = Ledger::new();
    let expected = persona();
    agents::build_agent("壬", &expected, &when(), &cfg(), &mut fx.store, &mut ledger).unwrap();
    let stored = fx
        .store
        .state_mut()
        .read("agent/壬/persona")
        .expect("建档必须落 agent/{name}/persona");
    let parsed: Persona = serde_json::from_value(stored.value.clone()).unwrap();
    assert_eq!(parsed.freud_id, expected.freud_id);
    assert_eq!(parsed.jung_archetype, expected.jung_archetype);
    assert_eq!(parsed.consistency_rules, expected.consistency_rules);
}

/// `tick_needs` 在同一 `hours` 下逐字可复现；四键各衰减一次并 clamp 到 `[0, 1]`。
#[test]
fn tick_needs_is_reproducible_and_clamped() {
    let mut fx = open_store("agent-tick");
    let mut ledger = Ledger::new();
    let mut agent = agents::build_agent(
        "丁",
        &plain_persona(),
        &when(),
        &cfg(),
        &mut fx.store,
        &mut ledger,
    )
    .unwrap();
    let first = agents::tick_needs(&mut fx.store, &mut agent, 4.0, &cfg()).unwrap();
    assert_eq!(first.len(), 4, "四键各衰减一次");
    // 0.9 − 0.05 × 4 = 0.7（未越阈，不泄压）。
    assert_eq!(agent.needs.get(&key("libido_supply")).copied(), Some(0.7));
    for need in Need::ALL {
        let value = agent.needs.get(need).copied().unwrap();
        assert!((0.0..=1.0).contains(&value), "needs 值域越界：{value}");
        assert!(
            fx.store
                .state_mut()
                .read(&format!("agent/丁/{}", need.as_str()))
                .is_some(),
            "缺键面：agent/丁/{}",
            need.as_str()
        );
    }
    // 重放同一输入：逐字可复现。
    let mut fx2 = open_store("agent-tick2");
    let mut ledger2 = Ledger::new();
    let mut twin = agents::build_agent(
        "丁",
        &plain_persona(),
        &when(),
        &cfg(),
        &mut fx2.store,
        &mut ledger2,
    )
    .unwrap();
    let second = agents::tick_needs(&mut fx2.store, &mut twin, 4.0, &cfg()).unwrap();
    assert_eq!(first, second);
    assert_eq!(agent.needs, twin.needs);
}

/// `satisfy` 的回填量 clamp 到 `[0, 1]`。
#[test]
fn satisfy_clamps_to_unit_interval() {
    let mut fx = open_store("agent-satisfy");
    let mut ledger = Ledger::new();
    let mut agent = agents::build_agent(
        "戊",
        &persona(),
        &when(),
        &cfg(),
        &mut fx.store,
        &mut ledger,
    )
    .unwrap();
    let high = agents::satisfy(&mut fx.store, &mut agent, key("libido_supply"), 5.0).unwrap();
    assert_eq!(high, 1.0);
    let low = agents::satisfy(&mut fx.store, &mut agent, key("libido_supply"), -5.0).unwrap();
    assert_eq!(low, 0.0);
    let mid = agents::satisfy(&mut fx.store, &mut agent, key("safety"), 0.25).unwrap();
    assert!((0.0..=1.0).contains(&mid));
}

/// 表外 need 在类型层不可构造（闭集单源在 L1）：表外字面取不到键。
#[test]
fn out_of_set_need_is_not_constructible() {
    assert!(Need::try_from("institution").is_err());
    assert_eq!(Need::ALL.len(), 4);
}

/// 表外焦虑档在类型层不可构造；「无」档是零效果。
#[test]
fn anxiety_none_is_a_no_op() {
    let mut fx = open_store("agent-anxiety");
    let mut ledger = Ledger::new();
    let mut agent = agents::build_agent(
        "己",
        &persona(),
        &when(),
        &cfg(),
        &mut fx.store,
        &mut ledger,
    )
    .unwrap();
    let none = Mood::ALL[0];
    agents::bump_anxiety(&mut fx.store, &mut agent, none, 0.5, &cfg()).unwrap();
    assert_eq!(agent.anxiety, 0.0, "「无」档零效果");
    let real = Mood::ALL[1];
    agents::bump_anxiety(&mut fx.store, &mut agent, real, 0.5, &cfg()).unwrap();
    assert_eq!(agent.anxiety, 0.5);
    assert!(fx.store.state_mut().read("agent/己/anxiety").is_some());
}

/// 维持压力：safety 降、aggression 升，效果量走配置单源。
#[test]
fn upkeep_pressure_moves_safety_and_aggression() {
    let mut fx = open_store("agent-upkeep");
    let mut ledger = Ledger::new();
    let mut agent = agents::build_agent(
        "庚",
        &persona(),
        &when(),
        &cfg(),
        &mut fx.store,
        &mut ledger,
    )
    .unwrap();
    let safety_before = agent.needs.get(&key("safety")).copied().unwrap();
    agents::apply_upkeep_pressure(&mut fx.store, &mut agent, 1.0, &cfg()).unwrap();
    let safety_after = agent.needs.get(&key("safety")).copied().unwrap();
    assert_eq!(safety_after, safety_before - 0.1);
    assert_eq!(agent.aggression, 0.2);
    assert!(fx.store.state_mut().read("agent/庚/safety").is_some());
    assert!(fx.store.state_mut().read("agent/庚/aggression").is_some());
}

/// 建档产生的 `Agent` 键面闭合（多余键 / 缺键即拒，见模块内自闸）。
#[test]
fn agent_state_key_face_is_closed() {
    let mut fx = open_store("agent-closed");
    let mut ledger = Ledger::new();
    let agent: Agent = agents::build_agent(
        "辛",
        &persona(),
        &when(),
        &cfg(),
        &mut fx.store,
        &mut ledger,
    )
    .unwrap();
    assert_eq!(agent.needs.len(), Need::ALL.len());
    for &need in Need::ALL {
        assert_matches!(agent.needs.get(&need), Some(_));
    }
}

/// 降级 ctx 面用得到（替身账口的 `Ctx` 构造面与 L1 一致）。
#[test]
fn sink_context_is_constructible() {
    let ctx = Ctx {
        kind: Model::WorldlayersPatch,
        domain: Domain::Storygen,
        run_dir: None,
    };
    assert_eq!(ctx.kind, Model::WorldlayersPatch);
}
