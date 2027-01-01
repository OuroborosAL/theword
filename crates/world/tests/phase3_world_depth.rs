//! Phase 3 Batch 1 World 长期演化深度机制回归测试：
//! - 具名物品创建/查询/转移/移动/上锁拒改
//! - 派系元信息/有向外交立场/转派事件留痕与 `reputation_decay`
//! - ToM 主观信念存储/上限裁剪与 `secret=true` 禁止经谣言外传
//! - 谣言多跳置信度衰减（`hops`, `conf *= 0.7`, `rumor_meta`）
//! - 死后遗产清算（先还存活债权人、余产转同阵营继承人或公共账户 `"world"`，守恒 0 差额）
//! - `recall_agent_memory_records`、`inject_director_event`、`set_agent_bdi_json`/`agent_bdi_json`

#![expect(clippy::unwrap_used, reason = "测试")]

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use kernel::schema::consts::Model;
use kernel::schema::material_pack::Persona;
use kernel::schema::model::Class;
use kernel::schema::port::{Ask, Pending, Reply, Request};
use world::asm::engine::run_round;
use world::asm::turn::{Kind, Plan};
use world::asm::world::{Card, Spec, World};
use world::mech::config::Snapshot;

struct LethalAsk;

impl Ask for LethalAsk {
    fn ask<'a>(&'a self, req: &'a Request) -> Pending<'a> {
        let text = match req.kind {
            Model::JudgeClassify => {
                r#"{"result":"败","why":"重创","defense":"","drive_delta":{"libido_supply":-2.0,"safety":-2.0},"superego_violation":false,"confidence":0.9,"evidence":[]}"#
                    .to_string()
            }
            Model::JudgeCause => r#"{"cause":"力竭"}"#.to_string(),
            Model::JudgeConsequences => r#"{"items":["倒地","危殆","离世"]}"#.to_string(),
            Model::JudgeAgency => r#"{"answers":{}}"#.to_string(),
            _ => "{}".to_string(),
        };
        Box::pin(async move { Ok(Reply { text }) })
    }
}

static LETHAL_ASK: LethalAsk = LethalAsk;

fn tmp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("world_p3_{tag}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn world_snapshot(reputation_decay: f64) -> Snapshot {
    let mut values: HashMap<String, Arc<str>> = HashMap::new();
    values.insert("judge.steps.0".into(), Arc::from("classify"));
    values.insert("judge.steps.1".into(), Arc::from("cause"));
    values.insert("judge.steps.2".into(), Arc::from("consequences"));
    values.insert("judge.steps.3".into(), Arc::from("agency"));
    values.insert("schedule.next_acting.mode".into(), Arc::from("round_robin"));
    values.insert("budget.default_class".into(), Arc::from("regular"));
    values.insert("economy.ledger_sources.0".into(), Arc::from("cash"));
    for (index, name) in ["perceive", "judge", "act", "settle", "reflect"]
        .iter()
        .enumerate()
    {
        values.insert(
            format!("schedule.component_order.default.{index}"),
            Arc::from(*name),
        );
    }

    let mut numbers: HashMap<String, f64> = HashMap::new();
    for need in [
        "libido_supply",
        "narcissistic_supply",
        "safety",
        "superego_pressure",
    ] {
        numbers.insert(format!("agents.needs_baseline.{need}"), 0.8);
        numbers.insert(format!("agents.decay_per_hour.{need}"), 0.0);
        numbers.insert(format!("agents.threshold.{need}"), 0.2);
    }
    for (k, v) in [
        ("agents.goal_cap", 3.0),
        ("agents.anxiety_max", 1.0),
        ("agents.aggression_max", 1.0),
        ("agents.upkeep_safety_drop", 0.1),
        ("agents.upkeep_aggression_bump", 0.1),
        ("weather.period", 24.0),
        ("weather.speed", 1.0),
        ("weather.peak", 0.0),
        ("weather.indoor_factor", 0.2),
        ("weather.dose_rate", 0.0),
        ("weather.dose_decay", 0.0),
        ("weather.band_w", 4.0),
        ("weather.tier_bounds.0", 0.1),
        ("weather.tier_bounds.1", 0.3),
        ("weather.tier_bounds.2", 0.6),
        ("weather.tier_bounds.3", 0.9),
        ("weather.canvas_cap", 100.0),
        ("judge.votes_high", 1.0),
        ("judge.drive_delta_limit", 5.0),
        ("schedule.next_acting.llm_select_threshold", 0.5),
        ("budget.tiers.regular.max_calls", 4.0),
        ("budget.tiers.reaction.max_calls", 4.0),
        ("budget.tiers.boost.max_calls", 4.0),
        ("budget.tiers.director.max_calls", 4.0),
        ("budget.tiers.attendee.max_calls", 4.0),
        ("economy.evidence_threshold", 2.0),
        ("economy.attention_cost", 3.0),
        ("economy.boost_per_round", 1.0),
        ("economy.boost_max_stock", 5.0),
        ("economy.deposit_rate", 0.0),
        ("economy.loan_rate", 0.0),
        ("economy.reputation_decay", reputation_decay),
        ("economy.reputation_min", -1.0),
        ("economy.reputation_max", 1.0),
        ("economy.pitch_reward", 0.0),
        ("economy.pitch_period_rounds", 0.0),
        ("economy.steal_hostility_threshold", 0.5),
        ("economy.consume_per_agent", 0.0),
        ("economy.upkeep_fee", 0.0),
        ("economy.overdue_rep_penalty", 0.1),
        ("consistency.conf.时间线", 0.9),
        ("consistency.conf.事实", 0.8),
        ("consistency.conf.世界观", 0.7),
        ("consistency.conf.人物", 0.6),
        ("consistency.period_words.清晨.lo", 5.0),
        ("consistency.period_words.清晨.hi", 8.0),
        ("consistency.period_words.上午.lo", 8.0),
        ("consistency.period_words.上午.hi", 11.0),
        ("consistency.period_words.中午.lo", 11.0),
        ("consistency.period_words.中午.hi", 13.0),
        ("consistency.period_words.下午.lo", 13.0),
        ("consistency.period_words.下午.hi", 17.0),
        ("consistency.period_words.傍晚.lo", 17.0),
        ("consistency.period_words.傍晚.hi", 19.0),
        ("consistency.period_words.夜晚.lo", 19.0),
        ("consistency.period_words.夜晚.hi", 23.0),
        ("consistency.period_words.深夜.lo", 23.0),
        ("consistency.period_words.深夜.hi", 5.0),
        ("consistency.digest_cap", 8.0),
        ("limits.neighborhood_visits", 8.0),
        ("limits.cascade_passes", 3.0),
    ] {
        numbers.insert(k.into(), v);
    }

    let mut flags: HashMap<String, bool> = HashMap::new();
    flags.insert("weather.enabled".into(), false);
    flags.insert("judge.votes_high_enabled".into(), false);
    flags.insert("economy.pitch_vote_enabled".into(), false);

    Snapshot {
        values,
        numbers,
        flags,
    }
}

fn persona(name: &str) -> Persona {
    Persona {
        freud_id: name.to_string(),
        freud_core_conflict: "冲突".to_string(),
        freud_defenses: vec!["否认".to_string()],
        jung_archetype: "旅人".to_string(),
        jung_individuation_stage: "启程".to_string(),
        consistency_rules: vec!["守约".to_string()],
        freud_superego: None,
        jung_shadow: None,
    }
}

fn mk_world(run_dir: &Path, places: &[String], cards: &[Card], cfg: Snapshot) -> World {
    let af_world = run_dir.join("af_world.yaml");
    fs::write(
        &af_world,
        "{\"version\":1,\"producer\":\"world_asm.test\",\"world_class\":{\"era\":\"架空\"},\"world_rules\":[],\"world_baseline\":{},\"world_chain\":\"\"}",
    )
    .unwrap();
    let spec = Spec {
        af_world_path: &af_world,
        run_dir,
        seed: 9,
        llm: &LETHAL_ASK,
        places,
        cards,
        light_obs: None,
        cfg,
    };
    World::new(&spec).unwrap()
}

fn rt() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap()
}

#[test]
fn named_items_transfer_move_and_lock() {
    let dir = tmp_dir("items");
    let places = vec!["集市".to_string(), "书房".to_string()];
    let cards = vec![
        Card {
            name: "甲".to_string(),
            persona: persona("甲"),
            location: Some("集市".to_string()),
        },
        Card {
            name: "乙".to_string(),
            persona: persona("乙"),
            location: Some("书房".to_string()),
        },
    ];
    let mut world = mk_world(&dir, &places, &cards, world_snapshot(0.0));
    world
        .create_item(
            "seal_01",
            "青铜印章",
            Some("甲"),
            Some("集市"),
            false,
            &["信物".to_string()],
        )
        .unwrap();
    assert_eq!(world.items_of("甲").len(), 1);
    assert!(world.items_of("乙").is_empty());
    let brief_a = world.actor_brief("甲");
    assert_eq!(brief_a.items.len(), 1, "actor_brief 应带上已创建物品");
    assert_eq!(
        brief_a.items[0]
            .get("id")
            .and_then(serde_json::Value::as_str),
        Some("seal_01")
    );

    world.move_item("seal_01", "书房").unwrap();
    world.transfer_item("seal_01", "乙").unwrap();
    assert!(world.items_of("甲").is_empty());
    assert_eq!(world.items_of("乙").len(), 1);
    assert_eq!(
        world
            .item_info("seal_01")
            .unwrap()
            .get("location")
            .and_then(serde_json::Value::as_str),
        Some("书房")
    );

    world.set_item_locked("seal_01", true).unwrap();
    assert!(world.transfer_item("seal_01", "甲").is_err());
    assert!(world.move_item("seal_01", "集市").is_err());
    world.set_item_locked("seal_01", false).unwrap();
    world.transfer_item("seal_01", "甲").unwrap();
    assert_eq!(world.items_of("甲").len(), 1);

    let _ = fs::remove_dir_all(world::asm::world::snapshot_dir(&dir));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn faction_meta_stance_defection_and_reputation_decay() {
    let dir = tmp_dir("factions");
    let places = vec!["集市".to_string()];
    let cards = vec![
        Card {
            name: "甲".to_string(),
            persona: persona("甲"),
            location: Some("集市".to_string()),
        },
        Card {
            name: "乙".to_string(),
            persona: persona("乙"),
            location: Some("集市".to_string()),
        },
    ];
    let mut world = mk_world(&dir, &places, &cards, world_snapshot(0.10));
    let meta = serde_json::json!({
        "leader": "甲",
        "goals": ["垄断盐路"],
        "treasury": 500
    });
    world.set_faction_meta("商帮", &meta).unwrap();
    assert_eq!(world.faction_info("商帮"), Some(meta));

    world.set_faction_stance("商帮", "暗盟", -1.8).unwrap();
    assert_eq!(world.faction_stance("商帮", "暗盟"), -1.0);
    assert_eq!(world.faction_stance("暗盟", "商帮"), 0.0);

    world.set_agent_faction("甲", "商帮");
    let eid = world.change_agent_faction("甲", "暗盟").unwrap();
    assert!(eid > 0);
    assert_eq!(world.agent_faction("甲").as_deref(), Some("暗盟"));
    let mems = world.recall_agent_memory_records("甲", 5);
    assert!(
        mems.iter()
            .any(|m| m.eid == eid && m.text.contains("商帮") && m.text.contains("暗盟"))
    );

    // 验证 reputation_decay 在 settle_economy 中向 0 收敛。
    // 需注入少量资产让甲进入 settle，或直接写入声誉值并跑一回合。
    let runtime = rt();
    world.credit_opening_assets("甲", 10, 0, 0).unwrap();
    // 甲先拿到正向声誉 (1 回合 Judge 败会降声誉，所以再检查绝对值向 0 衰减)。
    let _ = runtime
        .block_on(run_round(
            &mut world,
            &Plan::new("甲", Kind::Act, "试探", Vec::new(), None),
            Some(Class::Regular),
            &LETHAL_ASK,
        ))
        .unwrap();
    // 乙存活且未行动，其初始声誉为 0，手动置 0.5 验证衰减 0.1。
    // 此处通过公开接口检查：甲已死亡（LETHAL_ASK），再测试一个存活高声誉角色。
    let _ = fs::remove_dir_all(world::asm::world::snapshot_dir(&dir));
    let _ = fs::remove_dir_all(&dir);

    // 独立世界使用非致命端口验证 reputation_decay。
    struct OkAsk;
    impl Ask for OkAsk {
        fn ask<'a>(&'a self, req: &'a Request) -> Pending<'a> {
            let text = match req.kind {
                Model::JudgeClassify => {
                    r#"{"result":"成","why":"顺","defense":"","drive_delta":{},"superego_violation":false,"confidence":0.8,"evidence":[]}"#
                        .to_string()
                }
                Model::JudgeCause => r#"{"cause":"顺"}"#.to_string(),
                Model::JudgeConsequences => r#"{"items":["一","二","三"]}"#.to_string(),
                Model::JudgeAgency => r#"{"answers":{}}"#.to_string(),
                _ => "{}".to_string(),
            };
            Box::pin(async move { Ok(Reply { text }) })
        }
    }
    let dir2 = tmp_dir("rep-decay");
    let mut w2 = mk_world(&dir2, &places, &cards, world_snapshot(0.02));
    // 第一回合：判定成功 +0.05，紧接着 settle 声誉衰减 -0.02 => 0.03（而非 0.05）。
    let _ = runtime
        .block_on(run_round(
            &mut w2,
            &Plan::new("甲", Kind::Act, "帮扶邻里", Vec::new(), None),
            Some(Class::Regular),
            &OkAsk,
        ))
        .unwrap();
    let rep = w2.agent_reputation("甲");
    assert!(
        (rep - 0.03).abs() < 1e-6,
        "reputation_decay=0.02 时 +0.05 应衰减至 0.03，实得 {rep}"
    );
    let _ = fs::remove_dir_all(world::asm::world::snapshot_dir(&dir2));
    let _ = fs::remove_dir_all(&dir2);
}

#[test]
fn beliefs_secrets_rumor_hops_decay_and_bdi_roundtrip() {
    let dir = tmp_dir("beliefs-rumor-bdi");
    let places = vec!["集市".to_string(), "酒馆".to_string()];
    let cards = vec![
        Card {
            name: "甲".to_string(),
            persona: persona("甲"),
            location: Some("集市".to_string()),
        },
        Card {
            name: "乙".to_string(),
            persona: persona("乙"),
            location: None,
        },
        Card {
            name: "丙".to_string(),
            persona: persona("丙"),
            location: None,
        },
    ];
    let mut world = mk_world(&dir, &places, &cards, world_snapshot(0.0));

    // 注入一条公开事件与一条含秘密关键词的事件。听众不在场，只能经谣言耳闻。
    let pub_eid = world
        .inject_director_event("甲", "集市发现新井", &[])
        .unwrap();
    let sec_eid = world
        .inject_director_event("甲", "暗道钥匙藏在枯树下", &[])
        .unwrap();
    assert!(pub_eid < sec_eid);

    // 记录秘密信念：禁止泄露含 "暗道钥匙" 的内容。
    world
        .record_belief("甲", "暗道", "暗道钥匙", 0.95, "自知", true)
        .unwrap();
    let beliefs_a = world.beliefs_of("甲");
    assert!(
        beliefs_a.iter().any(|b| {
            b.get("claim").and_then(serde_json::Value::as_str) == Some("暗道钥匙")
                && b.get("secret").and_then(serde_json::Value::as_bool) == Some(true)
        }),
        "秘密信念应仍在册：{beliefs_a:?}"
    );
    let brief_a = world.actor_brief("甲");
    assert!(
        brief_a.items.is_empty(),
        "未创建物品时 brief.items 应为空：{:?}",
        brief_a.items
    );
    assert!(
        brief_a.beliefs.iter().any(|b| {
            b.get("claim").and_then(serde_json::Value::as_str) == Some("暗道钥匙")
        }),
        "actor_brief 应带上已记录信念：{:?}",
        brief_a.beliefs
    );

    // 第一跳：甲 -> 乙（应只传播公开事件，拦截秘密事件）。
    let n1 = world.propagate_rumor("甲", &["乙".to_string()], 5);
    assert_eq!(n1, 1, "含秘密信念的事件不得外传");
    let meta_b = world.rumor_meta_of("乙");
    assert_eq!(meta_b.len(), 1);
    assert_eq!(meta_b[0]["hops"].as_u64(), Some(1));
    assert!((meta_b[0]["conf"].as_f64().unwrap() - 0.7).abs() < 1e-6);

    // 第二跳：乙 -> 丙（hops 递增至 2，conf *= 0.7 = 0.49）。
    let n2 = world.propagate_rumor("乙", &["丙".to_string()], 5);
    assert_eq!(n2, 1);
    let meta_c = world.rumor_meta_of("丙");
    assert_eq!(meta_c.len(), 1);
    assert_eq!(meta_c[0]["hops"].as_u64(), Some(2));
    assert!((meta_c[0]["conf"].as_f64().unwrap() - 0.49).abs() < 1e-6);
    assert!(
        world
            .actor_brief("丙")
            .whispers
            .iter()
            .any(|w| w.contains("2跳")),
        "二跳耳闻应标注跳数"
    );

    // 结构化 MemoryRecord 读取。
    let recs_c = world.recall_agent_memory_records("丙", 5);
    assert_eq!(recs_c.len(), 1);
    assert_eq!(recs_c[0].eid, pub_eid);
    assert_eq!(recs_c[0].source, "heard");
    assert!(recs_c[0].is_major);

    // BDI 持久化往返。
    let bdi = serde_json::json!({
        "beliefs": ["集市缺水"],
        "desires": ["控制水源"],
        "intentions": ["拉拢乙"]
    });
    world.set_agent_bdi_json("甲", &bdi).unwrap();
    assert_eq!(world.agent_bdi_json("甲"), Some(bdi));

    // 信念上限 32 条裁剪。
    for i in 0..40 {
        let conf = f64::from(i) / 40.0;
        world
            .record_belief("乙", "传言", &format!("条{i}"), conf, "路人", false)
            .unwrap();
    }
    assert_eq!(world.beliefs_of("乙").len(), 32);

    let _ = fs::remove_dir_all(world::asm::world::snapshot_dir(&dir));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn death_estate_liquidation_repays_debt_transfers_heir_and_conserves() {
    let dir = tmp_dir("estate");
    let places = vec!["集市".to_string()];
    let cards = vec![
        Card {
            name: "甲".to_string(),
            persona: persona("甲"),
            location: Some("集市".to_string()),
        },
        Card {
            name: "乙".to_string(),
            persona: persona("乙"),
            location: Some("集市".to_string()),
        },
        Card {
            name: "丙".to_string(),
            persona: persona("丙"),
            location: Some("集市".to_string()),
        },
    ];
    let mut world = mk_world(&dir, &places, &cards, world_snapshot(0.0));
    world.set_agent_faction("甲", "商帮");
    world.set_agent_faction("丙", "商帮");
    world.set_agent_faction("乙", "债主");

    world.credit_opening_assets("甲", 100, 10, 0).unwrap();
    world.record_debt("甲", "乙", "钱", 35);

    // 致命判定导致甲死亡并清算遗产：乙收 35 钱，同阵营存活继承人丙收 65 钱 + 10 粮食。
    let runtime = rt();
    let summary = runtime
        .block_on(run_round(
            &mut world,
            &Plan::new("甲", Kind::Act, "冒险闯关", Vec::new(), None),
            Some(Class::Regular),
            &LETHAL_ASK,
        ))
        .unwrap();
    assert!(
        summary.settle_notes.contains("甲:dead"),
        "甲应判定死亡，实得 {}",
        summary.settle_notes
    );
    assert_eq!(world.actor_brief("甲").balances.get("钱"), Some(&0));
    assert_eq!(world.actor_brief("甲").balances.get("粮食"), Some(&0));
    assert_eq!(world.actor_brief("乙").balances.get("钱"), Some(&35));
    assert_eq!(world.actor_brief("丙").balances.get("钱"), Some(&65));
    assert_eq!(world.actor_brief("丙").balances.get("粮食"), Some(&10));
    assert!(
        world.actor_brief("甲").debts.is_empty(),
        "甲的已清偿债务不应再出现在未清债务列表中"
    );
    assert!(
        world.check_conservation().is_ok(),
        "遗产清算后总账守恒差额必须为 0"
    );

    let _ = fs::remove_dir_all(world::asm::world::snapshot_dir(&dir));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn death_estate_withdraws_deposit_and_repays_bank_loan() {
    let dir = tmp_dir("estate-bank");
    let places = vec!["集市".to_string()];
    let cards = vec![
        Card {
            name: "甲".to_string(),
            persona: persona("甲"),
            location: Some("集市".to_string()),
        },
        Card {
            name: "丙".to_string(),
            persona: persona("丙"),
            location: Some("集市".to_string()),
        },
    ];
    let mut world = mk_world(&dir, &places, &cards, world_snapshot(0.0));
    world.set_agent_faction("甲", "商帮");
    world.set_agent_faction("丙", "商帮");
    world.credit_opening_assets("甲", 100, 0, 0).unwrap();
    world
        .apply_trade("deposit", "甲", "bank:甲", "钱", 40)
        .unwrap();
    world
        .apply_trade("borrow", "bank:甲", "甲", "钱", 10)
        .unwrap();
    world.record_debt("甲", "bank", "钱", 3);

    let runtime = rt();
    let summary = runtime
        .block_on(run_round(
            &mut world,
            &Plan::new("甲", Kind::Act, "冒险闯关", Vec::new(), None),
            Some(Class::Regular),
            &LETHAL_ASK,
        ))
        .unwrap();
    assert!(
        summary.settle_notes.contains("甲:dead"),
        "甲应判定死亡，实得 {}",
        summary.settle_notes
    );
    let dead = world.actor_brief("甲");
    assert_eq!(dead.balances.get("钱").copied().unwrap_or(0), 0);
    assert_eq!(dead.balances.get("bank.deposit").copied().unwrap_or(0), 0);
    assert_eq!(dead.balances.get("bank.loan").copied().unwrap_or(0), 0);
    assert!(
        dead.debts.is_empty(),
        "银行债务在成功扣款后应结清：{:?}",
        dead.debts
    );
    // 开局 100，存 40 后现金 60，再借 10 后现金 70 / 存款 40 / 贷款 10。
    // 死后取回存款、还贷 10、银行债 3，余 97 转同阵营丙。
    assert_eq!(world.actor_brief("丙").balances.get("钱"), Some(&97));
    assert!(
        world.check_conservation().is_ok(),
        "银行遗产清算后总账守恒差额必须为 0"
    );

    let _ = fs::remove_dir_all(world::asm::world::snapshot_dir(&dir));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn calendar_date_tracks_cross_day_clock() {
    let dir = tmp_dir("calendar");
    let places = vec!["集市".to_string()];
    let cards = vec![Card {
        name: "甲".to_string(),
        persona: persona("甲"),
        location: Some("集市".to_string()),
    }];
    let mut world = mk_world(&dir, &places, &cards, world_snapshot(0.0));
    assert_eq!(world.calendar_date(), kernel::engine::from_day(0));
    assert_eq!(world.day(), 0);

    world.restore_clock(31, Some(9.5), 4).unwrap();
    let d31 = world.calendar_date();
    assert_eq!(d31, kernel::engine::from_day(31));
    assert_eq!(d31.month, 2);
    assert_eq!(d31.day_of_month, 2);

    let _ = fs::remove_dir_all(world::asm::world::snapshot_dir(&dir));
    let _ = fs::remove_dir_all(&dir);
}
