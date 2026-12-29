//! `world::mech::consistency` 的测试：纯函数确定性 / ctx 闭合闸 / finding 键面闭合 / 零 LLM。
//!
//! 全部零网络：不引 `llm_client`、不出站、不碰随机源。

#![expect(
    clippy::expect_used,
    reason = "测试：本文件只用 expect 取断言值，不含 unwrap"
)]

#[path = "mech_common/mod.rs"]
mod common;

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use kernel::engine::clock::Clock;
use kernel::engine::space::Space;
use kernel::schema::schema_actor::Agent;
use kernel::store::atomlog::Stream;
use kernel::store::state::Store;
use support::assert_matches;
use world::mech::config::{Consistency, Period};
use world::mech::consistency::{Category, Ctx, FINDING_KEYS, Finding, Severity};
use world::mech::worldview::View;
use world::mech::{Config, Error};

/// 一致性段配置面：四类置信度 + 两个时段词窗。
fn cfg() -> Consistency {
    Consistency {
        conf: BTreeMap::from([
            ("时间线".to_string(), 0.9),
            ("事实".to_string(), 0.8),
            ("世界观".to_string(), 0.7),
            ("人物".to_string(), 0.6),
        ]),
        period_words: BTreeMap::from([
            ("清晨".to_string(), Period { lo: 5, hi: 8 }),
            ("夜晚".to_string(), Period { lo: 18, hi: 23 }),
        ]),
        digest_cap: 8.0,
    }
}

/// 带两个地点的空间（地点注册表 `place_cells` / `place_areas`，见 `consistency` 模块的待定口径）。
fn space_with_places() -> Space {
    let text = r#"{
        "version": 1,
        "producer": "kernel_engine.space",
        "w": 2,
        "h": 2,
        "origin": [0, 0],
        "layers": {},
        "place_cells": {"井底": [0, 1, 1], "矿道": [0, 0, 0]},
        "place_areas": {"井底": [[0, 1, 1]], "矿道": [[0, 0, 0]]},
        "sources": [],
        "objects": [],
        "rev": 0,
        "city": {},
        "entrance": {},
        "groups": {},
        "footprint": {}
    }"#;
    serde_json::from_str::<Space>(text).expect("解空间档")
}

/// 建状态仓并写入一个角色的三条状态记录。
fn store_with_agent(dir: &Path, name: &str, cell: [i64; 3], alive: bool, rules: &[&str]) -> Store {
    let stream = Stream::open(dir).expect("开流件句柄");
    let mut store = Store::open(dir, Arc::new(stream)).expect("开状态仓");
    store
        .write_entry(
            &format!("agent/{name}/cell"),
            &serde_json::json!(cell),
            "test",
        )
        .expect("写位置");
    store
        .write_entry(
            &format!("agent/{name}/alive"),
            &serde_json::json!(alive),
            "test",
        )
        .expect("写存活位");
    store
        .write_entry(
            &format!("agent/{name}/consistency_rules"),
            &serde_json::json!(rules),
            "test",
        )
        .expect("写画像规则");
    store
}

/// 本回合的行动者（身份取形参 `agent.name`；角色态从状态面按 `agent/<名>/…` 读）。
fn agent(name: &str) -> Agent {
    Agent {
        name: name.to_string(),
        needs: BTreeMap::new(),
        anxiety: 0.0,
        aggression: 0.0,
    }
}

/// 四类判据各产出一条（时间线① / 时间线② / 事实 / 人物）。
#[test]
fn four_criteria_each_produce_one_finding() {
    let tmp = common::Tmp::new("consistency").expect("建临时目录");
    let store = store_with_agent(tmp.path(), "张三", [0, 0, 0], false, &["不该独自下矿"]);
    let space = space_with_places();
    let cfg = cfg();
    let clock = Clock::new(Some(20.0), 1).expect("建钟");
    let ctx =
        Ctx::checked(Some(&cfg), Some(&store), Some(&space), None, Some(&clock)).expect("ctx 闭合");
    let text = "清晨我在井底，不该独自下矿";

    let findings = world::mech::consistency::check_turn(&agent("张三"), text, &ctx);

    assert_eq!(findings.len(), 4, "四类判据各出一条：{findings:?}");
    assert_matches!(findings[0].category, Category::Timeline);
    assert_matches!(findings[0].severity, Severity::High);
    assert_eq!(findings[0].rule, "dead_acting");
    assert_eq!(findings[0].who, "张三");
    assert_matches!(findings[1].category, Category::Timeline);
    assert_matches!(findings[1].severity, Severity::Low);
    assert_eq!(findings[1].rule, "清晨");
    assert_matches!(findings[2].category, Category::Fact);
    assert_matches!(findings[2].severity, Severity::Medium);
    assert_eq!(findings[2].rule, "井底");
    assert_matches!(findings[3].category, Category::Persona);
    assert_matches!(findings[3].severity, Severity::Medium);
    assert_eq!(findings[3].rule, "不该独自下矿");
    assert_eq!(findings[2].conf, 0.8, "置信度取 consistency.conf 表");
}

/// 多角色状态面：仍以**传入的** `agent` 判死而行动（不从状态面反推 actor）。
///
/// 状态面里有甲（死）与乙（活）两个 `agent/<名>/…` 前缀；传入乙 ⇒ 不产「死而行动」
/// finding；传入甲 ⇒ 产出且 `who == 甲`。旧实现「恰好一个前缀」的启发式在这里恒 `None`，
/// 三条角色态判据永不触发——本用例把它钉住。
#[test]
fn who_comes_from_passed_agent_even_with_multiple_agents() {
    let tmp = common::Tmp::new("consistency-multi").expect("建临时目录");
    let stream = Stream::open(tmp.path()).expect("开流件句柄");
    let mut store = Store::open(tmp.path(), Arc::new(stream)).expect("开状态仓");
    for (name, alive) in [("甲", false), ("乙", true)] {
        store
            .write_entry(
                &format!("agent/{name}/cell"),
                &serde_json::json!([0, 0, 0]),
                "test",
            )
            .expect("写位置");
        store
            .write_entry(
                &format!("agent/{name}/alive"),
                &serde_json::json!(alive),
                "test",
            )
            .expect("写存活位");
    }
    let space = space_with_places();
    let cfg = cfg();
    let ctx = Ctx::checked(Some(&cfg), Some(&store), Some(&space), None, None).expect("ctx 闭合");

    let dead = world::mech::consistency::check_turn(&agent("甲"), "我独自行动", &ctx);
    assert!(
        dead.iter()
            .any(|f| f.rule == "dead_acting" && f.who == "甲"),
        "传入已死的甲 ⇒ 产出「死而行动」且 who 为甲：{dead:?}"
    );

    let alive = world::mech::consistency::check_turn(&agent("乙"), "我独自行动", &ctx);
    assert!(
        !alive.iter().any(|f| f.rule == "dead_acting"),
        "传入存活的乙 ⇒ 不产「死而行动」（不看甲的存活位）：{alive:?}"
    );
}

/// 存活位缺键 ⇒ 显式不判（不按存活兜底，也不误报）。
#[test]
fn missing_alive_key_is_skipped_not_assumed_alive() {
    let tmp = common::Tmp::new("consistency-noalive").expect("建临时目录");
    let stream = Stream::open(tmp.path()).expect("开流件句柄");
    let mut store = Store::open(tmp.path(), Arc::new(stream)).expect("开状态仓");
    store
        .write_entry("agent/丙/cell", &serde_json::json!([0, 0, 0]), "test")
        .expect("写位置");
    let space = space_with_places();
    let cfg = cfg();
    let ctx = Ctx::checked(Some(&cfg), Some(&store), Some(&space), None, None).expect("ctx 闭合");

    let findings = world::mech::consistency::check_turn(&agent("丙"), "我独自行动", &ctx);
    assert!(
        !findings.iter().any(|f| f.rule == "dead_acting"),
        "存活位缺 ⇒ 跳过该闸：{findings:?}"
    );
}

/// 纯函数：同一输入两次产出逐条相等。
#[test]
fn same_input_twice_yields_equal_findings() {
    let tmp = common::Tmp::new("consistency-pure").expect("建临时目录");
    let store = store_with_agent(tmp.path(), "张三", [0, 0, 0], false, &["不该独自下矿"]);
    let space = space_with_places();
    let cfg = cfg();
    let clock = Clock::new(Some(20.0), 1).expect("建钟");
    let ctx =
        Ctx::checked(Some(&cfg), Some(&store), Some(&space), None, Some(&clock)).expect("ctx 闭合");
    let text = "清晨我在井底，不该独自下矿";

    let first = world::mech::consistency::check_turn(&agent("张三"), text, &ctx);
    let second = world::mech::consistency::check_turn(&agent("张三"), text, &ctx);

    assert_eq!(first, second, "判据是纯函数：两次产出逐条相等");
    assert!(!first.is_empty(), "样例输入确实产出 finding");
}

/// ctx 闭合闸：必填项缺一即 `Err`（装配期形态）。
#[test]
fn missing_required_ctx_is_err() {
    let err = Ctx::checked(
        None::<&Consistency>,
        None::<&Store>,
        None::<&Space>,
        None::<&View>,
        None::<&Clock>,
    )
    .expect_err("空 ctx 必须被拒");
    assert_matches!(
        err,
        Error::Config {
            why: Config::MissingKey { key: "cfg" },
            ..
        }
    );
}

/// 缺可选项（世界观 / 钟面）时仍能出结果。
#[test]
fn missing_optional_ctx_still_produces() {
    let tmp = common::Tmp::new("consistency-opt").expect("建临时目录");
    let store = store_with_agent(tmp.path(), "张三", [0, 0, 0], false, &["不该独自下矿"]);
    let space = space_with_places();
    let cfg = cfg();
    let ctx = Ctx::checked(Some(&cfg), Some(&store), Some(&space), None, None).expect("ctx 闭合");

    let findings =
        world::mech::consistency::check_turn(&agent("张三"), "清晨我在井底，不该独自下矿", &ctx);

    assert_eq!(findings.len(), 3, "钟面缺 ⇒ 时段词判据不判：{findings:?}");
    assert_matches!(findings[0].category, Category::Timeline);
    assert_matches!(findings[1].category, Category::Fact);
    assert_matches!(findings[2].category, Category::Persona);
}

/// finding 键面闭合：八键齐、多余键被拒、缺键被拒。
#[test]
fn finding_row_keys_are_closed() {
    let finding = Finding {
        category: Category::Fact,
        severity: Severity::Medium,
        who: "张三".to_string(),
        rule: "井底".to_string(),
        evidence: "清晨我在井底".to_string(),
        detail: "声称在『井底』".to_string(),
        conf: 0.8,
    };
    let row = finding.row(7);

    assert_eq!(row.len(), FINDING_KEYS.len(), "行键面恰八键");
    for key in FINDING_KEYS {
        assert!(row.contains_key(key), "行缺键：{key}");
    }
    assert!(Finding::check_row(&row).is_ok(), "齐整的行被收");

    let mut extra = row.clone();
    extra.insert("extra".to_string(), serde_json::Value::from(1));
    assert_matches!(
        Finding::check_row(&extra),
        Err(Error::Config {
            why: Config::UnknownKey { .. },
            ..
        })
    );

    let mut missing = row.clone();
    missing.remove("rule");
    assert_matches!(
        Finding::check_row(&missing),
        Err(Error::Config {
            why: Config::MissingKey { key: "rule" },
            ..
        })
    );
}

/// 状态面 `agent/<名>/cell` 按 `[z, x, y]` 还原；`y != 0` 时仍落到正确地点。
#[test]
fn cell_store_order_is_zxy_for_fact_check() {
    let tmp = common::Tmp::new("consistency-zxy").expect("建临时目录");
    let store = store_with_agent(tmp.path(), "张三", [0, 1, 1], true, &[]);
    let space = space_with_places();
    let cfg = cfg();
    let ctx = Ctx::checked(Some(&cfg), Some(&store), Some(&space), None, None).expect("ctx 闭合");

    let at_well = world::mech::consistency::check_turn(&agent("张三"), "我在井底", &ctx);
    assert!(
        !at_well.iter().any(|finding| finding.rule == "井底"),
        "落格 [0,1,1] 即井底，声称在井底不得报事实不符：{at_well:?}"
    );

    let at_mine = world::mech::consistency::check_turn(&agent("张三"), "我在矿道", &ctx);
    assert!(
        at_mine.iter().any(|finding| finding.rule == "矿道"),
        "人在井底却声称在矿道 ⇒ 事实 finding：{at_mine:?}"
    );
}

/// 空文本不产出 finding。
#[test]
fn empty_text_has_no_finding() {
    let tmp = common::Tmp::new("consistency-empty").expect("建临时目录");
    let store = store_with_agent(tmp.path(), "张三", [0, 0, 0], true, &[]);
    let space = space_with_places();
    let cfg = cfg();
    let ctx = Ctx::checked(Some(&cfg), Some(&store), Some(&space), None, None).expect("ctx 闭合");

    let findings = world::mech::consistency::check_turn(&agent("张三"), "   ", &ctx);

    assert!(findings.is_empty(), "空文本无发现：{findings:?}");
}

/// 零 LLM：模块源码内出站端口类名零命中。
#[test]
fn source_has_no_outbound_port_type() {
    let source = include_str!("../src/mech/consistency.rs");
    assert!(
        !source.contains("Ask"),
        "consistency 源码内不得出现出站端口类名"
    );
    assert!(
        !source.contains("Client"),
        "consistency 源码内不得出现客户端类名"
    );
}
