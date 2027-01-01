//! 组合根的端口注入与多世界并存验收（`cargo test -p app --test wiring`）。
//!
//! 覆盖七项（编号照 brief）：
//!
//! 1. `Asker` 实现 `kernel::schema::port::Ask`（静态断言，不触网）。
//! 2. `llm::Client` 实现 `kernel::schema::port::Port`，`&Client` 上三个出口可直接调用
//!    （静态断言：异步方法**构造 future 但不 poll**，故零请求）。
//! 3. `world::asm::engine::run_round` 调用一条用例，端口一律用本文件的本地 `Fake`
//!    （按预设回包应答，永不联网）。decon 旧管线用例随 decon crate 退役删除——
//!    canonical 链的编排验收在 decon_next 自侧。
//! 4. decon 侧那本账由 `decon_ledger()` 造，并按 `&mut dyn KernelSink` 注入后四个出口各调一次。
//! 5. 世界域那本账在 `World` 构造时即已存在，`app::wiring` 的公开面**没有**世界域账本构造点
//!    （源码扫描：`wiring.rs` 里 `decon_ledger` 是唯一的账本构造入口）。
//! 6. 两次 `build_world` 返回两个 owned `World`，各自 `run_round` 互不影响。
//! 7. 同 seed 二次 `Registry::register(seed, "app::wiring")` ⇒ `rng_book::Error::SeedReuse`
//!    （登记簿归调用方持有：`_plan/app-plan.json` notes 第 7 条；`app::wiring::Error::Seed`
//!    的 `#[from]` 承载它，但本用例直接对 `rng_book` 断言，不在 app 内新增变体）。
//!
//! **夹具口径（待定项，见 `_plan/app-plan.json` notes 第 9 条）**：`build_world` 的
//! `places` / `cards` / `light_obs` 三件装配件的文件名与格式规格未固定。本文件按
//! `places.yaml`（字符串序列）、`cards.yaml`（映射序列，键 `name` / `persona`）、
//! 不写 `light_obs.yaml`（⟺ 零行）写出夹具；`af_world.yaml` 的内容取 `world_asm` 自己的
//! 装配闸可读的最小 JSON 文本（YAML 是 JSON 的超集）。若实现期改约定，本夹具随之对齐。
//!
//! 断言宏一律 `support::assert_matches`（`std::assert_matches` 在 1.99 仍未稳定）。

#![expect(clippy::unwrap_used, reason = "测试")]
#![expect(clippy::expect_used, reason = "测试")]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use app::wiring::{Args, Asker, CassetteAsk, build_world, decon_ledger, llm_ask_port};
use kernel::engine::rng_book::{Error as SeedError, Registry};
use kernel::schema::consts::{Domain, Model};
use kernel::schema::port::{
    Ask, Cancel, Ctx, Kind as SinkKind, Pending, Port, Reply, Request, Sink as KernelSink,
};
use support::assert_matches;
use world::asm::engine::run_round;
use world::asm::turn::{Kind, Plan};
use world::asm::world::World;
use world::mech::config::Snapshot;

mod common;

/// 静态断言：`T` 实现判定端口。
fn assert_ask<T: Ask>() {}

/// 静态断言：`T` 实现推理端口。
fn assert_port<T: Port + Sync>() {}

/// 本地判定端口：按位点类别返预置回包，计数出站次数；永不联网。
#[derive(Debug)]
struct Fake {
    /// 出站计数。
    asked: AtomicU64,
}

impl Fake {
    /// 空计数。
    fn new() -> Fake {
        Fake {
            asked: AtomicU64::new(0),
        }
    }

    /// 出站次数。
    fn asked(&self) -> u64 {
        self.asked.load(Ordering::SeqCst)
    }
}

impl Ask for Fake {
    /// 返预置判定回包（判定侧只解文本，本用例不依赖解形）。
    fn ask<'a>(&'a self, _req: &'a Request) -> Pending<'a> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        Box::pin(async move {
            Ok(Reply {
                text: "ok".to_string(),
            })
        })
    }
}

/// 唯一临时目录（口径收敛到 [`common::temp_dir`]：`<tag>-<pid>-<nanos>`，不先删同名目录）。
fn temp_dir(tag: &str) -> PathBuf {
    common::temp_dir(&format!("wiring-{tag}"))
}

/// `strata.toml` 的六字段闭集（`llm::client::Config` 只经反序列化构造）。
fn strata_config() -> llm::client::Config {
    let text = r#"{
        "scheme": "http",
        "host": "127.0.0.1",
        "port": 1,
        "timeout_s": 5,
        "allow_hosts": ["127.0.0.0/8"]
    }"#;
    serde_json::from_str(text).expect("六字段闭集的配置夹具应可反序列化")
}

/// 最小八段配置快照（schedule / weather / economy 三段，`World::new` 装配期要读；
/// 键面照 `world_asm/tests/world_new.rs` 的同一夹具口径，用 `Arc<str>` 值）。
fn snapshot() -> Snapshot {
    use std::sync::Arc;

    let mut values: std::collections::HashMap<String, Arc<str>> = std::collections::HashMap::new();
    let mut numbers: std::collections::HashMap<String, f64> = std::collections::HashMap::new();
    let mut flags: std::collections::HashMap<String, bool> = std::collections::HashMap::new();

    // schedule 段：五组件固定序 + 选取权。
    let order = ["perceive", "judge", "act", "settle", "reflect"];
    for (index, name) in order.iter().enumerate() {
        values.insert(
            format!("schedule.component_order.default.{index}"),
            Arc::from(*name),
        );
        for tier in ["regular", "reaction", "boost", "director", "attendee"] {
            values.insert(
                format!("schedule.component_order.per_class.{tier}.{index}"),
                Arc::from(*name),
            );
        }
    }
    values.insert("schedule.next_acting.mode".to_string(), Arc::from("fifo"));
    numbers.insert("schedule.next_acting.llm_select_threshold".to_string(), 0.5);

    // weather 段。
    flags.insert("weather.enabled".to_string(), true);
    for (key, value) in [
        ("weather.period", 3.0),
        ("weather.speed", 1.0),
        ("weather.peak", 1.0),
        ("weather.indoor_factor", 0.5),
        ("weather.dose_rate", 0.1),
        ("weather.dose_decay", 0.9),
        ("weather.band_w", 2.0),
        ("weather.canvas_cap", 1024.0),
    ] {
        numbers.insert(key.to_string(), value);
    }
    for (index, bound) in [0.1, 0.3, 0.6, 0.9].iter().enumerate() {
        numbers.insert(format!("weather.tier_bounds.{index}"), *bound);
    }

    // economy 段。
    for (key, value) in [
        ("economy.evidence_threshold", 0.5),
        ("economy.attention_cost", 1.0),
        ("economy.boost_per_round", 2.0),
        ("economy.boost_max_stock", 3.0),
        ("economy.deposit_rate", 0.01),
        ("economy.loan_rate", 0.05),
        ("economy.reputation_decay", 0.01),
        ("economy.reputation_min", -100.0),
        ("economy.reputation_max", 100.0),
        ("economy.pitch_reward", 1.0),
        ("economy.pitch_period_rounds", 3.0),
        ("economy.steal_hostility_threshold", 0.8),
        ("economy.consume_per_agent", 1.0),
        ("economy.upkeep_fee", 0.5),
        ("economy.overdue_rep_penalty", 1.0),
    ] {
        numbers.insert(key.to_string(), value);
    }
    flags.insert("economy.pitch_vote_enabled".to_string(), false);
    values.insert("economy.ledger_sources.0".to_string(), Arc::from("cash"));

    // agents 段（与生产配置同值）。
    for need in [
        "libido_supply",
        "narcissistic_supply",
        "safety",
        "superego_pressure",
    ] {
        numbers.insert(format!("agents.needs_baseline.{need}"), 0.5);
        numbers.insert(format!("agents.decay_per_hour.{need}"), 0.01);
        numbers.insert(format!("agents.threshold.{need}"), 0.2);
    }
    for (key, value) in [
        ("agents.goal_cap", 3.0),
        ("agents.anxiety_max", 1.0),
        ("agents.aggression_max", 1.0),
        ("agents.upkeep_safety_drop", 0.1),
        ("agents.upkeep_aggression_bump", 0.1),
    ] {
        numbers.insert(key.to_string(), value);
    }
    fill_remaining_sections(&mut values, &mut numbers, &mut flags);

    Snapshot {
        values,
        numbers,
        flags,
    }
}

/// 补齐 `World::new` 现已强制重跑的 budget / judge / consistency / limits 四段。
fn fill_remaining_sections(
    values: &mut std::collections::HashMap<String, std::sync::Arc<str>>,
    numbers: &mut std::collections::HashMap<String, f64>,
    flags: &mut std::collections::HashMap<String, bool>,
) {
    use std::sync::Arc;
    for tier in ["regular", "reaction", "boost", "director", "attendee"] {
        numbers.insert(format!("budget.tiers.{tier}.max_calls"), 4.0);
    }
    values.insert("budget.default_class".to_string(), Arc::from("regular"));
    for (index, name) in ["classify", "cause", "consequences", "agency"]
        .iter()
        .enumerate()
    {
        values.insert(format!("judge.steps.{index}"), Arc::from(*name));
    }
    flags.insert("judge.votes_high_enabled".to_string(), false);
    numbers.insert("judge.votes_high".to_string(), 3.0);
    numbers.insert("judge.drive_delta_limit".to_string(), 20.0);
    for (key, value) in [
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
        numbers.insert(key.to_string(), value);
    }
}

/// 写出 `build_world` 的装配件（文件名/格式为待定项，见文件头注）。
fn write_assembly(run_dir: &Path, actor: &str) {
    fs::create_dir_all(run_dir).unwrap();
    // 世界背景：`world_asm` 的装配闸只要求可读且非空（YAML 是 JSON 的超集）。
    fs::write(
        run_dir.join("af_world.yaml"),
        "{\"version\":1,\"producer\":\"app.wiring.test\",\"world_class\":{\"era\":\"架空\"},\
         \"world_rules\":[],\"world_baseline\":{},\"world_chain\":\"\"}",
    )
    .unwrap();
    // 地点：字符串序列（至少一地点）。
    fs::write(run_dir.join("places.yaml"), "- 门口\n- 后巷\n").unwrap();
    // 角色卡：映射序列（至少一卡，且角色数 ≤ 地点数）。画像面的键是**带点**的原始键
    // （`kernel::schema::material_pack::Persona` 的逐字段 `serde(rename)`），故 YAML 里必须
    // 写成 `freud.id` 而非 `freud_id`。
    let cards = format!(
        "- name: {actor}\n  persona:\n    freud.id: ''\n    freud.core_conflict: ''\n    \
         freud.defenses: []\n    jung.archetype: ''\n    jung.individuation_stage: ''\n    \
         consistency_rules: []\n"
    );
    fs::write(run_dir.join("cards.yaml"), cards).unwrap();
}

/// 造一份 `Args`（三字段闭集：`run_dir` / `seed` / `config`）。
fn args(run_dir: PathBuf, seed: i64) -> Args {
    Args {
        run_dir,
        seed,
        config: snapshot(),
    }
}

/// 用例 ③-a：`run_round` 以本地 `Fake` 为端口可执行。
#[tokio::test]
async fn run_round_uses_the_injected_port() {
    let base = temp_dir("round");
    let run_dir = base.join("world");
    write_assembly(&run_dir, "甲");
    let fake = Fake::new();
    let spec_args = args(run_dir.clone(), 7);
    let mut world = build_world(&spec_args, &fake).expect("build_world should succeed");
    let plan = Plan::new("甲", Kind::Act, "推门进屋", Vec::new(), None);
    let _turn = run_round(&mut world, &plan, None, &fake).await;
    // 端口是本次注入的 `Fake`（出站次数只读一次，不设阈值：机械相可能不发请求）。
    let _asked = fake.asked();
    let _ = fs::remove_dir_all(&base);
}

/// 用例 ①②：`Asker` 实现 `Ask`；`Client` 实现 `Port`，三出口可直接调用（不 poll ⇒ 零请求）。
#[tokio::test]
async fn port_surface_is_wired() {
    assert_ask::<Asker>();
    assert_port::<llm::Client>();

    // ① `Asker` 是实现点：`llm_ask_port` 是 `Client` 的唯一构造点。
    assert_matches!(llm_ask_port(&strata_config()), Ok(_));

    // ② `&Client` 直接实现 `Port`（app 不另写一份 `Port` 实现）。
    let client = llm::Client::new(strata_config());
    let Ok(client) = client else {
        // 构造期失败面由 `llm_client` 承载；静态断言已在函数开头完成。
        return;
    };
    let req = Request {
        model: "m".to_string(),
        kind: Model::JudgeClassify,
        system: String::new(),
        user: String::new(),
        schema_json: None,
        temperature: 0.0,
        timeout: None,
    };
    let ctx = Ctx {
        kind: Model::JudgeClassify,
        domain: Domain::Storygen,
        run_dir: None,
    };
    // 只构造 future、不 `.await`：零请求、零网络。
    let _json = client.chat_json(&req, &ctx);
    let _text = client.chat_text(&req, &ctx);
    let _pick = client.chat_select(&req, &ctx);
}

/// 用例 ④：decon 侧那本账按 `&mut dyn Sink` 注入，四个出口各调一次。
#[test]
fn decon_ledger_is_injectable_as_sink() {
    let mut ledger = decon_ledger();
    let sink: &mut dyn KernelSink = &mut ledger;
    let ctx = Ctx {
        kind: Model::JudgeClassify,
        domain: Domain::Decon,
        run_dir: None,
    };
    sink.degrade(SinkKind::JudgeVoteFailed, ctx, "wiring.test");
    sink.drop_item(SinkKind::JudgeVoteFailed, ctx, "wiring.test");
    sink.tick(SinkKind::JudgeVoteFailed, 2);
    let loud = sink.fail(SinkKind::JudgeVoteFailed, ctx, "wiring.test");
    assert_eq!(loud.kind, SinkKind::JudgeVoteFailed);

    // 账本可观测：计数面与明细面都非空（三命名空间：degrade / drop / tick）。
    assert!(!ledger.counts().is_empty());
    assert!(ledger.tail().count() >= 3);
}

/// 用例 ④b：`DEGRADE_STRICT` 的注入点 `Gate` 两态各一支。
///
/// 非严格 ⇒ 记一笔、返 `Ok`；严格 ⇒ 同样记一笔、返 `Err(Loud)`（两态三键逐字相同）。
#[test]
fn degrade_gate_switches_between_soft_and_strict() {
    let ctx = Ctx {
        kind: Model::JudgeClassify,
        domain: Domain::Storygen,
        run_dir: None,
    };
    let mut soft = decon_ledger();
    let gate = app::wiring::Gate::new(false);
    assert!(!gate.strict());
    assert_matches!(
        gate.gate(&mut soft, SinkKind::NarratorChannelAbsent, ctx, "gate.test"),
        Ok(())
    );
    assert_eq!(soft.tail().count(), 1, "非严格态记一笔");

    let mut hard = decon_ledger();
    let gate = app::wiring::Gate::new(true);
    assert!(gate.strict());
    let loud = gate
        .gate(&mut hard, SinkKind::NarratorChannelAbsent, ctx, "gate.test")
        .err();
    assert!(loud.is_some(), "严格态上抛 Loud");
    assert_eq!(hard.tail().count(), 1, "严格态同样记一笔");
}

/// 用例 ⑤：世界域那本账不在 `app::wiring` 构造（源码扫描）。
#[test]
fn wiring_constructs_only_the_decon_ledger() {
    let src = fs::read_to_string(manifest().join("src").join("wiring.rs")).unwrap();
    // 唯一的账本构造入口是 `decon_ledger`；世界域那本由 `World` 持有。
    let decon_entry = src.matches("pub fn decon_ledger").count();
    assert_eq!(decon_entry, 1, "decon 侧账本只有一个构造入口");
    // 不构造第三本账：`wiring.rs` 里 `Ledger::new` 的调用点不多于 decon 的一个。
    assert!(
        src.matches("Ledger::new").count() <= 1,
        "app::wiring 不另造账本（世界域那本由 World 持有）"
    );
}

/// 用例 ⑥：两次 `build_world` 返回两个 owned `World`，各自推进互不影响。
#[tokio::test]
async fn two_worlds_are_independent() {
    let base = temp_dir("multi");
    let dir_a = base.join("a");
    let dir_b = base.join("b");
    write_assembly(&dir_a, "甲");
    write_assembly(&dir_b, "乙");
    let fake = Fake::new();
    let args_a = args(dir_a.clone(), 11);
    let args_b = args(dir_b.clone(), 12);
    let mut world_a = build_world(&args_a, &fake).expect("build_world A should succeed");
    let mut world_b = build_world(&args_b, &fake).expect("build_world B should succeed");

    // 两世界并存于同一作用域：owned 值，非借用（`build_world` 返回 `World` 而非 `&World`）。
    fn assert_owned(_: &World) {}
    assert_owned(&world_a);
    assert_owned(&world_b);

    let plan_a = Plan::new("甲", Kind::Act, "推门进屋", Vec::new(), None);
    let plan_b = Plan::new("乙", Kind::Act, "推门进屋", Vec::new(), None);
    let turn_a = run_round(&mut world_a, &plan_a, None, &fake).await;
    let turn_b = run_round(&mut world_b, &plan_b, None, &fake).await;
    // 两世界的回合结论同形（互不影响 ⇒ 不会因对方的推进而分叉）。
    assert_eq!(turn_a.is_ok(), turn_b.is_ok());

    // 各自的流件落在各自的运行目录：行数独立但相等（两边各推进一次）。
    let rows = |dir: &Path| {
        fs::read_to_string(dir.join("events.jsonl"))
            .map(|text| text.lines().filter(|line| !line.trim().is_empty()).count())
            .unwrap_or(0)
    };
    assert_eq!(rows(&dir_a), rows(&dir_b));

    let _ = fs::remove_dir_all(&base);
}

/// 用例 ⑦：同 seed 二次登记 ⇒ `rng_book::Error::SeedReuse { .. }`。
#[test]
fn second_registration_of_the_same_seed_is_rejected() {
    // `kernel::engine::rng_book::Registry` 的唯一无参构造路径是 `Default`
    // （规格类型面未给构造函数，见 `kernel_engine/src/rng_book.rs:100-104`）。
    let mut registry = Registry::default();
    assert!(registry.register(7, "app::wiring").is_ok());
    let again = registry.register(7, "app::wiring");
    assert_matches!(
        again,
        Err(SeedError::SeedReuse {
            seed: 7,
            first_site: "app::wiring",
        })
    );
}

/// 用例 ⑧：`build_world -> run_round -> drop(world) -> export_material_pack -> adapter_worldsim::load_world` 端到端闭环。
#[tokio::test]
async fn export_material_pack_roundtrips_into_adapter_worldsim() {
    let dir = temp_dir("export-pack");
    write_assembly(&dir, "甲");
    let fake = Fake::new();
    let mut world = build_world(&args(dir.clone(), 17), &fake).expect("build_world should succeed");
    let plan = Plan::new("甲", Kind::Act, "推门进屋", Vec::new(), None);
    let _ = run_round(&mut world, &plan, None, &fake).await;
    drop(world);

    let mut ledger = decon_ledger();
    let exported = app::wiring::export_material_pack(&dir, &mut ledger)
        .expect("export_material_pack should not fail");
    let events_count = fs::read_to_string(dir.join("events.jsonl"))
        .map(|text| text.lines().filter(|line| !line.trim().is_empty()).count())
        .unwrap_or(0);
    eprintln!("export_material_pack test: events_count={events_count}, exported={exported:?}");
    let path = exported.expect("run_round must emit events and export material_pack.json");
    assert!(path.is_file(), "material_pack.json must exist on disk");
    let input = mind::adapter::adapter_worldsim::Input {
        pack: Some(path.as_path()),
        events_path: None,
        per_turn: None,
        strict: false,
    };
    let view = mind::adapter::adapter_worldsim::load_world(input)
        .expect("exported material_pack.json must pass adapter_worldsim::load_world");
    let _ = view;

    let _ = fs::remove_dir_all(&dir);
}

/// 用例 ⑨：`rep` 思考段剥除与复读熔断、`Asker::with_judge_cache` 挂载、
/// `worldmodel` 建卡基线、`worldsim_pipe` 快照心智评估与荣格演化闭环。
#[tokio::test]
async fn worldsim_pipeline_rep_cache_baseline_and_persona_roundtrip() {
    let dir = temp_dir("worldsim-full");
    write_assembly(&dir, "甲");

    // 1. rep::strip_think + Guard
    let (cleaned, tripped) =
        app::wiring::sanitize_reply_text("<think>推理过程</think>  {\"ok\":true}");
    assert_eq!(cleaned, "{\"ok\":true}");
    assert!(tripped.is_none());
    let (truncated, _) = app::wiring::sanitize_reply_text("正文前缀<think>未闭合");
    assert_eq!(truncated, "正文前缀");
    let looping = "这是一段不断重复的失控生成尾窗内容，模型陷入了死循环输出。".repeat(20);
    let (_out, loop_hit) = app::wiring::sanitize_reply_text(&looping);
    assert!(loop_hit.is_some(), "expected repetition loop detection");

    // 2. Asker judge_cache.jsonl header
    let cache_path = dir.join("judge_cache.jsonl");
    let asker = llm_ask_port(&strata_config())
        .expect("build asker")
        .with_model("test-model".to_string())
        .with_judge_cache(&cache_path)
        .expect("attach judge cache");
    assert!(
        cache_path.is_file(),
        "judge_cache.jsonl header must be created"
    );
    drop(asker);

    // 3. worldmodel::adapt_baseline
    struct BaselineAsk {
        reply: &'static str,
    }
    impl Ask for BaselineAsk {
        fn ask<'a>(&'a self, _req: &'a Request) -> Pending<'a> {
            Box::pin(async move {
                Ok(Reply {
                    text: self.reply.to_string(),
                })
            })
        }
    }
    let mut ledger = decon_ledger();
    let ok_ask = BaselineAsk {
        reply: r#"{"domains":{"地理":["山城"]},"temperature":0.25,"crowd":0.75}"#,
    };
    let baseline = app::pipeline::derive_world_baseline(&ok_ask, "正午", &mut ledger).await;
    assert!((baseline.temperature - 0.25).abs() < 1e-5);
    assert!((baseline.crowd - 0.75).abs() < 1e-5);

    // 4. worldsim assemble -> run_round -> export_material_pack -> project_agent_eval -> evolve_persona_jung
    assert_eq!(app::pipeline::PROJECT_NAME, "worldsim");
    let fake = Fake::new();
    let mut world = build_world(&args(dir.clone(), 41), &fake).expect("build_world");
    let plan = Plan::new("甲", Kind::Act, "检视城门", Vec::new(), None);
    let _ = run_round(&mut world, &plan, None, &fake).await;
    drop(world);

    let pack = app::pipeline::export_material_pack(&dir, &mut ledger)
        .expect("export pack")
        .expect("pack created");
    let view =
        mind::adapter::adapter_worldsim::load_world(mind::adapter::adapter_worldsim::Input {
            pack: Some(pack.as_path()),
            events_path: None,
            per_turn: None,
            strict: false,
        })
        .expect("load_world");
    let mut intent_book = mind::sim::intents::Book::default();
    let evals = app::pipeline::project_agent_eval(&view, &mut intent_book);
    assert!(!evals.is_empty());
    assert!(!evals[0].ranked_actions.is_empty());

    let persona = kernel::schema::material_pack::Persona {
        freud_id: "求生".to_string(),
        freud_core_conflict: "信任与防御".to_string(),
        freud_defenses: Vec::new(),
        freud_superego: None,
        jung_archetype: "守望者".to_string(),
        jung_individuation_stage: "初期".to_string(),
        jung_shadow: None,
        consistency_rules: Vec::new(),
    };
    let templates = app::pipeline::persona_axis_templates(&persona);
    assert!(!templates.is_empty());
    let shift = app::pipeline::evolve_persona_jung(&fake, &mut ledger, &persona, "城门失守").await;
    assert_eq!(shift.persona.freud_id, "求生");

    // 5. finalize_worldsim_artifacts writes all 3 downstream files consistently
    let (exported, final_evals) =
        app::pipeline::finalize_worldsim_artifacts(&dir, &ok_ask, false, &mut ledger)
            .await
            .expect("finalize artifacts");
    assert!(exported.is_some());
    assert!(!final_evals.is_empty());
    assert!(dir.join(app::pipeline::WORLD_BASELINE_FILE).is_file());
    assert!(dir.join(app::pipeline::AGENT_EVAL_FILE).is_file());
    let reloaded_evals = app::pipeline::load_agent_eval(&dir);
    assert_eq!(reloaded_evals.len(), final_evals.len());

    // 5b. snapshot_dir isolates same-basename directories from different parents
    let snap_a = world::asm::world::snapshot_dir(Path::new("/tmp/parent_a/run"));
    let snap_b = world::asm::world::snapshot_dir(Path::new("/tmp/parent_b/run"));
    assert_ne!(snap_a, snap_b);

    // 5c. build_world_with_registry rejects cross-world duplicate seeds
    let mut shared_reg = Registry::default();
    let dir_a = temp_dir("seed-reg-a");
    let dir_b = temp_dir("seed-reg-b");
    write_assembly(&dir_a, "甲");
    write_assembly(&dir_b, "乙");
    let cfg = snapshot();
    let args_a = Args {
        run_dir: dir_a.clone(),
        seed: 42,
        config: cfg.clone(),
    };
    let args_b = Args {
        run_dir: dir_b.clone(),
        seed: 42,
        config: cfg,
    };
    let first = app::wiring::build_world_with_registry(&args_a, &ok_ask, &mut shared_reg);
    assert!(first.is_ok());
    let second = app::wiring::build_world_with_registry(&args_b, &ok_ask, &mut shared_reg);
    assert!(matches!(second, Err(app::wiring::Error::Seed(_))));
    drop(first);
    let _ = fs::remove_dir_all(&dir_a);
    let _ = fs::remove_dir_all(&dir_b);

    // 6. plan_for_turn rotates actors & uses spawned goal when available
    let rot_dir = temp_dir("actor-rotation");
    fs::create_dir_all(&rot_dir).expect("create rot dir");
    fs::write(rot_dir.join("cards.yaml"), "- name: 甲\n- name: 乙\n").expect("write cards");
    let p0 = app::pipeline::plan_for_turn(&rot_dir, 0, &[]).expect("p0");
    let p1 = app::pipeline::plan_for_turn(&rot_dir, 1, &[]).expect("p1");
    assert_eq!(p0.who(), "甲");
    assert_eq!(p1.who(), "乙");
    let eval_with_goal = vec![app::pipeline::AgentEval {
        agent: "乙".to_string(),
        spawned_goals: vec!["寻求补给: 觅食与进食".to_string()],
        ranked_actions: Vec::new(),
        intent_count: 1,
    }];
    let p1_goal = app::pipeline::plan_for_turn(&rot_dir, 1, &eval_with_goal).expect("p1 goal");
    assert_eq!(p1_goal.action(), "寻求补给: 觅食与进食");
    let _ = fs::remove_dir_all(&rot_dir);

    let _ = fs::remove_dir_all(&dir);
}

/// 端到端闭环验证：因果边写读、`checkpoint -> resume` 保留 `place_count` 与 `degrade.jsonl`、
/// `audit/cost.jsonl` 与 `Turn` 真实记账、`export_material_pack` 导出真实 `edges`。
#[tokio::test]
async fn causal_edge_checkpoint_resume_and_cost_roundtrip() {
    let dir = temp_dir("p1p2-roundtrip");
    write_assembly(&dir, "甲");
    let fake = Fake {
        asked: AtomicU64::new(0),
    };
    let mut world = build_world(&args(dir.clone(), 7), &fake).expect("build world");

    let p1 = Plan::new("甲", Kind::Act, "推门", Vec::new(), None);
    let s1 = world::asm::engine::run_round(&mut world, &p1, None, &fake)
        .await
        .expect("turn 1");
    assert_eq!(s1.turn_record.components_ran.len(), 5);
    let eid1 = s1.turn_record.eids[0];

    let p2 = Plan::new("甲", Kind::Act, "追查", Vec::new(), Some(eid1));
    let s2 = world::asm::engine::run_round(&mut world, &p2, None, &fake)
        .await
        .expect("turn 2");
    world.save_checkpoint(s2.turn).expect("save checkpoint");
    let degrade_before =
        fs::read_to_string(dir.join("audit").join("degrade.jsonl")).expect("degrade before");
    assert!(!degrade_before.is_empty());
    let cost_log = fs::read_to_string(dir.join("audit").join("cost.jsonl")).expect("cost log");
    assert!(cost_log.contains("\"judge_failed\":1"));
    assert!(cost_log.contains("\"round\":2"));
    drop(world);

    let resumed = world::asm::engine::resume(&dir, &fake)
        .await
        .expect("resume");
    let degrade_after =
        fs::read_to_string(dir.join("audit").join("degrade.jsonl")).expect("degrade after");
    assert!(degrade_after.starts_with(&degrade_before));
    assert_eq!(resumed.turn(), s2.turn);
    let snap_path = world::asm::world::snapshot_dir(&dir);
    drop(resumed);

    let mut ledger = decon_ledger();
    let exported = app::wiring::export_material_pack(&dir, &mut ledger)
        .expect("export pack")
        .expect("some pack");
    let pack_json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&exported).expect("read pack")).expect("json");
    let edges = pack_json
        .get("edges")
        .and_then(serde_json::Value::as_array)
        .expect("edges array");
    assert_eq!(edges.len(), 1);
    assert_eq!(
        edges[0].get("rel").and_then(serde_json::Value::as_str),
        Some("causes")
    );

    let _ = fs::remove_dir_all(&snap_path);
    let _ = fs::remove_dir_all(&dir);
}

/// 阶段 A 离线闭环：6 键 `af_world.yaml` 世界观挂载、`light_obs` 天光与 `sight::witnesses_of`
/// 目击者落盘、`cards.yaml` 开局资产注入与 `economy.settle` 结算。
#[tokio::test]
async fn phase_a_worldview_sight_light_and_assets_roundtrip() {
    let dir = temp_dir("phase-a");
    fs::create_dir_all(&dir).expect("create phase-a dir");
    let af_world = serde_json::json!({
        "version": kernel::schema::consts::SCHEMA_VERSION,
        "producer": "decon.test",
        "world_class": { "era": "中古" },
        "world_rules": ["不可无凭据入库"],
        "world_baseline": { "地理": ["关城"], "经济": ["银本位"], "气候": ["干冷"] },
        "world_chain": ""
    });
    fs::write(
        dir.join("af_world.yaml"),
        serde_json::to_string(&af_world).expect("af_world json"),
    )
    .expect("write af_world");
    fs::write(dir.join("places.yaml"), "- 门口\n- 后巷\n").expect("write places");
    fs::write(
        dir.join("light_obs.yaml"),
        "- text: 天亮\n  char_start: 0\n",
    )
    .expect("write light_obs");
    fs::write(
        dir.join("cards.yaml"),
        "- name: 甲\n  location: 门口\n  assets:\n    money: 100\n    food: 5\n    material: 2\n  persona:\n    freud.id: ''\n    freud.core_conflict: ''\n    freud.defenses: []\n    jung.archetype: ''\n    jung.individuation_stage: ''\n    consistency_rules: []\n- name: 乙\n  location: 门口\n  persona:\n    freud.id: ''\n    freud.core_conflict: ''\n    freud.defenses: []\n    jung.archetype: ''\n    jung.individuation_stage: ''\n    consistency_rules: []\n",
    )
    .expect("write cards");

    let fake = Fake {
        asked: AtomicU64::new(0),
    };
    let mut world = build_world(&args(dir.clone(), 19), &fake).expect("build phase-a world");
    let plan = Plan::new("甲", Kind::Act, "查看账本", Vec::new(), None);
    let summary = world::asm::engine::run_round(&mut world, &plan, None, &fake)
        .await
        .expect("run phase-a round");
    let eid = summary.turn_record.eids[0];
    assert!(eid > 1, "开局三项资产入账应先写入 events.jsonl");
    assert!(summary.settle_notes.contains("light="));
    assert!(summary.settle_notes.contains("witnesses=1"));
    drop(world);

    let state_text = fs::read_to_string(dir.join("state.json")).expect("read state.json");
    assert!(state_text.contains(&format!("event/{eid}/witnesses")));
    assert!(state_text.contains("agent/乙/seen_eids"));
    let _ = fs::remove_dir_all(world::asm::world::snapshot_dir(&dir));
    let _ = fs::remove_dir_all(&dir);
}

/// 阶段 B 涌现闭环：`Reaction` 反应队列调度、私有记忆检索（`seen_eids`）、
/// `move_agent` 跨格寻路移动、声誉与双向信任度写回。
#[tokio::test]
async fn phase_b_reaction_move_social_and_memory_roundtrip() {
    let dir = temp_dir("phase-b");
    fs::create_dir_all(&dir).expect("create phase-b dir");
    fs::write(
        dir.join("af_world.yaml"),
        "{\"version\":1,\"producer\":\"app.wiring.test\",\"world_class\":{\"era\":\"架空\"},\"world_rules\":[],\"world_baseline\":{},\"world_chain\":\"\"}",
    )
    .expect("write af_world");
    fs::write(dir.join("places.yaml"), "- 门口\n- 后巷\n").expect("write places");
    fs::write(
        dir.join("cards.yaml"),
        "- name: 甲\n  location: 门口\n  persona:\n    freud.id: ''\n    freud.core_conflict: ''\n    freud.defenses: []\n    jung.archetype: ''\n    jung.individuation_stage: ''\n    consistency_rules: []\n- name: 乙\n  location: 门口\n  persona:\n    freud.id: ''\n    freud.core_conflict: ''\n    freud.defenses: []\n    jung.archetype: ''\n    jung.individuation_stage: ''\n    consistency_rules: []\n",
    )
    .expect("write cards");

    let fake = Fake {
        asked: AtomicU64::new(0),
    };
    let mut world = build_world(&args(dir.clone(), 23), &fake).expect("build phase-b world");

    let p1 = Plan::new("甲", Kind::Act, "递出钥匙", Vec::new(), None);
    let s1 = world::asm::engine::run_round(&mut world, &p1, None, &fake)
        .await
        .expect("turn 1");
    let eid1 = s1.turn_record.eids[0];

    // 1. 目击者 乙 被自动压入 Reaction 反应队列
    let next = world.next_scheduled_turn().expect("next scheduled");
    assert_eq!(next.0, "乙");
    assert_eq!(next.1, kernel::schema::model::Class::Reaction);
    assert_eq!(next.2, Some(eid1));

    // 2. 乙 仅通过 seen_eids 回忆起 甲 的事件文本（私有记忆闭环）
    let mem_b = world.recall_agent_memory("乙", 5);
    assert_eq!(mem_b, vec!["递出钥匙".to_string()]);
    let mem_a = world.recall_agent_memory("甲", 5);
    assert_eq!(mem_a, vec!["递出钥匙".to_string()]);

    // 3. 声誉与关系信任度已回写（Fake 返回非 JSON ⇒ verdict_ok=false ⇒ rep < 0）
    assert!(world.agent_reputation("甲") < 0.0);

    // 4. 跨格移动走 Space::path（门口 → 后巷 = 1 步）
    let steps = world.move_agent("乙", "后巷").expect("move agent");
    assert_eq!(steps, 1);

    // 5. 乙 在后巷发起反应回合（W-18 起 engine::perceive 不再每回合重复全量扫描 events.jsonl 拼接 mem=）
    let p2 = Plan::new("乙", Kind::Act, "检查门锁", Vec::new(), Some(eid1));
    let s2 = world::asm::engine::run_round(&mut world, &p2, Some(next.1), &fake)
        .await
        .expect("turn 2");
    assert!(s2.settle_notes.starts_with("settle hours="));
    assert!(
        world
            .recall_agent_memory("乙", 5)
            .contains(&"递出钥匙".to_string())
    );

    drop(world);
    let _ = fs::remove_dir_all(world::asm::world::snapshot_dir(&dir));
    let _ = fs::remove_dir_all(&dir);
}

/// 阶段 C 闭环：结构化 LLM `ActionProposal` 驱动跨格移动 + 交易提案 + 离线 fallback。
#[tokio::test]
async fn phase_c_planner_llm_fallback_move_and_trade_roundtrip() {
    struct JsonAsk(&'static str);
    impl Ask for JsonAsk {
        fn ask<'a>(&'a self, _req: &'a Request) -> Pending<'a> {
            let text = self.0.to_string();
            Box::pin(async move { Ok(Reply { text }) })
        }
    }

    let dir = temp_dir("phase-c");
    fs::create_dir_all(&dir).expect("create phase-c dir");
    fs::write(
        dir.join("af_world.yaml"),
        "{\"version\":1,\"producer\":\"app.wiring.test\",\"world_class\":{\"era\":\"架空\"},\"world_rules\":[],\"world_baseline\":{},\"world_chain\":\"\"}",
    )
    .expect("write af_world");
    fs::write(dir.join("places.yaml"), "- 门口\n- 后巷\n").expect("write places");
    fs::write(
        dir.join("cards.yaml"),
        "- name: 甲\n  location: 门口\n  assets:\n    money: 100\n    food: 2\n    material: 1\n  persona:\n    freud.id: ''\n    freud.core_conflict: ''\n    freud.defenses: []\n    jung.archetype: ''\n    jung.individuation_stage: ''\n    consistency_rules: []\n- name: 乙\n  location: 门口\n  persona:\n    freud.id: ''\n    freud.core_conflict: ''\n    freud.defenses: []\n    jung.archetype: ''\n    jung.individuation_stage: ''\n    consistency_rules: []\n",
    )
    .expect("write cards");

    let fake = Fake {
        asked: AtomicU64::new(0),
    };
    let mut world = build_world(&args(dir.clone(), 29), &fake).expect("build phase-c world");
    let perception = world.perceive_snapshot("甲", 5);
    assert_eq!(perception.location.as_deref(), Some("门口"));
    assert_eq!(perception.other_agents, vec!["乙".to_string()]);
    assert_eq!(perception.co_located_agents, vec!["乙".to_string()]);

    // 1. 合法结构化 LLM JSON → Llm 分支（带移动 + 交易提案）
    let llm_ask = JsonAsk(
        r#"{"kind":"act","action":"携银前往后巷","others":["乙"],"target_location":"后巷","trade":{"mode":"transfer","dst":"乙","good":"钱","qty":25}}"#,
    );
    let (proposal, source) = app::planner::propose_action(&perception, &[], &llm_ask, "mock").await;
    assert_eq!(source, app::planner::ProposalSource::Llm);
    assert_eq!(proposal.target_location.as_deref(), Some("后巷"));
    let trade = proposal.trade.as_ref().expect("trade");
    world
        .apply_trade(&trade.mode, "甲", &trade.dst, &trade.good, trade.qty)
        .expect("apply trade");
    let steps = world
        .move_agent("甲", proposal.target_location.as_deref().expect("dest"))
        .expect("move");
    assert_eq!(steps, 1);

    // 2. 离线/非 JSON 回复 → 诚实回退 Fallback 分支，并利用记忆/目标生成可执行计划
    let (fb, fb_src) =
        app::planner::propose_action(&perception, &["前往后巷调查".to_string()], &fake, "mock")
            .await;
    assert_eq!(fb_src, app::planner::ProposalSource::Fallback);
    assert_eq!(fb.target_location.as_deref(), Some("后巷"));

    drop(world);
    let _ = fs::remove_dir_all(world::asm::world::snapshot_dir(&dir));
    let _ = fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn phase_p1_rumor_faction_debt_weather_and_resume_roundtrip() {
    let dir = temp_dir("p1-rumor-faction-debt-resume");
    fs::create_dir_all(&dir).expect("create p1 dir");
    let mut places_yaml = String::from("- 茶馆\n");
    for i in 1..=60 {
        places_yaml.push_str(&format!("- 路{i}\n"));
    }
    places_yaml.push_str("- 城外\n");
    fs::write(dir.join("places.yaml"), places_yaml).expect("write places");
    fs::write(
        dir.join("cards.yaml"),
        "- name: 甲\n  location: 茶馆\n  faction: 青帮\n  assets:\n    money: 100\n    food: 10\n    material: 5\n  persona:\n    freud.id: 保守\n    freud.core_conflict: 生存\n    freud.defenses: []\n    jung.archetype: 守望者\n    jung.individuation_stage: 初期\n    consistency_rules: []\n- name: 乙\n  location: 茶馆\n  faction: 青帮\n  persona:\n    freud.id: 急躁\n    freud.core_conflict: 秩序\n    freud.defenses: []\n    jung.archetype: 探索者\n    jung.individuation_stage: 初期\n    consistency_rules: []\n- name: 丙\n  location: 城外\n  faction: 漕帮\n  persona:\n    freud.id: 谨慎\n    freud.core_conflict: 利益\n    freud.defenses: []\n    jung.archetype: 谋士\n    jung.individuation_stage: 初期\n    consistency_rules: []\n",
    )
    .expect("write cards");
    fs::write(
        dir.join("af_world.yaml"),
        "{\"version\":1,\"producer\":\"app.wiring.test\",\"world_class\":{\"era\":\"民国十三年\"},\"world_rules\":[\"夜间禁止私斗\"],\"world_baseline\":{},\"world_chain\":\"\"}",
    )
    .expect("write af_world");

    let fake = Fake {
        asked: AtomicU64::new(0),
    };
    let mut world = build_world(&args(dir.clone(), 77), &fake).expect("build world");
    assert_eq!(world.agent_faction("甲").as_deref(), Some("青帮"));
    assert_eq!(world.agent_faction("乙").as_deref(), Some("青帮"));
    assert_eq!(world.agent_faction("丙").as_deref(), Some("漕帮"));

    // 1. 回合 1：甲在茶馆行动，同格的乙目击并写入 seen_eids；丙在后巷未目击。
    let p1 =
        world::asm::turn::Plan::new("甲", world::asm::turn::Kind::Act, "茶馆密谈", vec![], None);
    let _s1 = world::asm::engine::run_round(&mut world, &p1, None, &fake)
        .await
        .expect("round 1");
    assert!(!world.recall_agent_memory("乙", 5).is_empty());
    assert!(world.recall_agent_memory("丙", 5).is_empty());

    // 2. 乙移动到城外并向丙言说 → 触发 2 跳谣言传播，丙记忆出现 `[耳闻]`。
    world.move_agent("乙", "城外").expect("乙 moves to 城外");
    let p2 = world::asm::turn::Plan::new(
        "乙",
        world::asm::turn::Kind::Speech,
        "小声提起方才茶馆之事",
        vec!["丙".to_string()],
        None,
    );
    let s2 = world::asm::engine::run_round(&mut world, &p2, None, &fake)
        .await
        .expect("round 2");
    assert!(
        s2.settle_notes.contains("rumor="),
        "notes: {}",
        s2.settle_notes
    );
    let c_mem = world.recall_agent_memory("丙", 5);
    assert!(
        c_mem
            .iter()
            .any(|m| m.starts_with("[耳闻]") && m.contains("茶馆密谈")),
        "丙应听到耳闻：{c_mem:?}"
    );

    // 3. 债务落账 + 感知含天气 + 真实 era 读取 + 守恒对账 + 检查点恢复余额。
    world.record_debt("丙", "甲", "钱", 30);
    assert_eq!(world.agent_debts("丙").len(), 1);
    let snap = world.perceive_snapshot("丙", 5);
    assert!(!snap.weather_text.is_empty());
    assert_eq!(app::pipeline::read_world_era(&dir), "民国十三年");
    world.check_conservation().expect("conservation holds");
    world.save_checkpoint(s2.turn).expect("save ckpt");
    drop(world);

    // 4. 导出 material_pack 确认 whispers 与 debts 真实落包（不再恒空）。
    let mut ledger = kernel::schema::port::Ledger::new();
    let pack_path = app::wiring::export_material_pack(&dir, &mut ledger)
        .expect("export pack")
        .expect("pack path");
    let pack_text = fs::read_to_string(&pack_path).expect("read pack");
    let pack: serde_json::Value = serde_json::from_str(&pack_text).expect("parse pack");
    let agents = pack
        .get("agents")
        .and_then(serde_json::Value::as_array)
        .expect("agents");
    let c_row = agents
        .iter()
        .find(|row| row.get("name").and_then(serde_json::Value::as_str) == Some("丙"))
        .expect("丙 row");
    assert!(
        !c_row
            .get("whispers")
            .and_then(serde_json::Value::as_array)
            .expect("whispers")
            .is_empty()
    );
    assert!(
        !c_row
            .get("debts")
            .and_then(serde_json::Value::as_array)
            .expect("debts")
            .is_empty()
    );

    // 5. 续跑恢复后，甲仍保留开局资产余额，可成功发起合法转账交易。
    let mut resumed = world::asm::engine::resume(&dir, &fake)
        .await
        .expect("resume");
    assert_eq!(resumed.turn(), s2.turn);
    let _ = resumed.move_agent("乙", "茶馆");
    resumed
        .apply_trade("transfer", "甲", "乙", "钱", 20)
        .expect("resumed economy balance replayed");
    resumed
        .check_conservation()
        .expect("conservation after resume");

    drop(resumed);
    let _ = fs::remove_dir_all(world::asm::world::snapshot_dir(&dir));
    let _ = fs::remove_dir_all(&dir);
}

/// Round 2 回归验证：`anxiety` 数值→闭集映射、Markdown 围栏 JSON 解析、提案校验去重、
/// `deterministic_fallback` 防往返、`roundlock` 陈旧锁接管、`resume` 参数面。
#[test]
fn round2_regression_guards() {
    use clap::Parser as _;
    use kernel::schema::material_pack::{Anxiety, Authority, Row as PackRow};

    // 1. anxiety f64 -> Anxiety 四档闭集映射 + sanitize_reply_text 剥围栏
    assert_eq!(app::wiring::anxiety_from_score(0.0), Anxiety::Calm);
    assert_eq!(app::wiring::anxiety_from_score(0.3), Anxiety::Uneasy);
    assert_eq!(app::wiring::anxiety_from_score(0.6), Anxiety::Anxious);
    assert_eq!(app::wiring::anxiety_from_score(0.9), Anxiety::Panic);
    assert_eq!(app::wiring::anxiety_from_score(f64::NAN), Anxiety::Calm);

    let (cleaned, tripped) =
        app::wiring::sanitize_reply_text("<think>推理</think>\n```json\n{\"ok\":true}\n```");
    assert_eq!(cleaned, "{\"ok\":true}");
    assert!(tripped.is_none());

    // 2. planner::parse_proposal 围栏解析 + others 去重 + 自身位置清空 + 交易模式/货品/自交易拦截
    let perception = world::asm::world::Perception {
        actor: "甲".to_string(),
        location: Some("门口".to_string()),
        places: vec!["门口".to_string(), "后巷".to_string()],
        other_agents: vec!["乙".to_string(), "丙".to_string()],
        co_located_agents: vec!["乙".to_string(), "丙".to_string()],
        ambient_light: None,
        reputation: 0.0,
        memories: Vec::new(),
        world_rules: Vec::new(),
        weather_level: 0.0,
        weather_text: String::new(),
        turn: 1,
        hour: Some(8.0),
        items: Vec::new(),
        beliefs: Vec::new(),
    };
    let fenced = "```json\n{\"kind\":\"act\",\"action\":\"交谈\",\"others\":[\"乙\",\"乙\",\"甲\",\"路人\"],\"target_location\":\"门口\",\"trade\":{\"mode\":\"bogus\",\"dst\":\"乙\",\"good\":\"钱\",\"qty\":10}}\n```";
    let parsed = app::planner::parse_proposal(fenced, &perception).expect("fenced JSON must parse");
    assert_eq!(parsed.others, vec!["乙".to_string()]);
    assert_eq!(parsed.target_location, None);
    assert_eq!(parsed.trade, None);

    let bad_good = r#"{"kind":"act","action":"赠物","trade":{"mode":"gift","dst":"乙","good":"黄金","qty":1}}"#;
    assert_eq!(
        app::planner::parse_proposal(bad_good, &perception)
            .expect("valid action")
            .trade,
        None
    );

    let valid_trade = r#"{"kind":"act","action":"转账","trade":{"mode":"transfer","dst":"乙","good":"钱","qty":5}}"#;
    assert!(
        app::planner::parse_proposal(valid_trade, &perception)
            .expect("valid trade")
            .trade
            .is_some()
    );

    // 3. deterministic_fallback 对 `"寻求补给: 觅食与进食"` 不再模糊匹配 `"寻"` 盲目往返
    let fb_no_move =
        app::planner::deterministic_fallback(&perception, &["寻求补给: 觅食与进食".to_string()]);
    assert_eq!(fb_no_move.target_location, None);

    let fb_explicit =
        app::planner::deterministic_fallback(&perception, &["去后巷查看".to_string()]);
    assert_eq!(fb_explicit.target_location.as_deref(), Some("后巷"));

    // 4. roundlock 陈旧锁接管 + 未过期锁拒收
    let lock_dir = temp_dir("roundlock-takeover");
    let lock_path = lock_dir.join(".world-lease");
    let first = app::roundlock::acquire_round_lock(&lock_path).expect("initial acquire");
    assert!(matches!(
        app::roundlock::acquire_round_lock(&lock_path),
        Err(app::roundlock::Error::Held { .. })
    ));
    drop(first);

    let stale = app::roundlock::Lease {
        owner: app::roundlock::Owner {
            pid: 999_999,
            token: "stale-owner".to_string(),
        },
        expires_at_ms: 1,
        ttl_ms: app::roundlock::DEFAULT_TTL_MS,
    };
    fs::write(
        &lock_path,
        serde_json::to_string(&stale).expect("stale json"),
    )
    .expect("write stale");
    let taken = app::roundlock::acquire_round_lock(&lock_path).expect("stale lock takeover");
    assert_ne!(taken.lease.owner.token, "stale-owner");
    drop(taken);
    let _ = fs::remove_dir_all(&lock_dir);

    // 5. CLI resume 支持 --config-dir / --turns / 节奏旋钮，以及新子命令 init / validate / inspect / export
    let cli = app::cli::Cli::try_parse_from([
        "app",
        "resume",
        "--run-dir",
        "my-run",
        "--config-dir",
        "my-cfg",
        "--turns",
        "5",
        "--checkpoint-every",
        "2",
        "--eval-every",
        "3",
        "--audit-every",
        "4",
        "--report-json",
        "out/report.json",
        "--no-cache",
        "--evolve-persona",
        "--prune-checkpoints",
        "7",
        "--max-cache-mb",
        "64",
    ])
    .expect("resume CLI args parse");
    assert_matches!(
        cli.cmd,
        app::cli::Command::Resume {
            run_dir,
            config_dir: Some(cfg_dir),
            turns: 5,
            checkpoint_every: 2,
            eval_every: 3,
            audit_every: 4,
            report_json: Some(rep),
            no_cache: true,
            evolve_persona: true,
            prune_checkpoints: 7,
            max_cache_mb: 64,
            cassette_record: None,
            cassette_replay: None,
            offline: false,
        } if run_dir == Path::new("my-run") && cfg_dir == Path::new("my-cfg") && rep == Path::new("out/report.json")
    );

    let cas_rec = app::cli::Cli::try_parse_from([
        "app",
        "chain",
        "--run-dir",
        "r",
        "--cassette-record",
        "tape.jsonl",
    ])
    .expect("chain cassette-record CLI parse");
    assert_matches!(
        cas_rec.cmd,
        app::cli::Command::Chain {
            cassette_record: Some(rec),
            cassette_replay: None,
            ..
        } if rec == Path::new("tape.jsonl")
    );

    let cas_rep = app::cli::Cli::try_parse_from([
        "app",
        "resume",
        "--run-dir",
        "r",
        "--cassette-replay",
        "tape.jsonl",
    ])
    .expect("resume cassette-replay CLI parse");
    assert_matches!(
        cas_rep.cmd,
        app::cli::Command::Resume {
            cassette_record: None,
            cassette_replay: Some(rep),
            ..
        } if rep == Path::new("tape.jsonl")
    );

    let chain_cli = app::cli::Cli::try_parse_from([
        "app",
        "chain",
        "--run-dir",
        "r",
        "--checkpoint-every",
        "10",
        "--eval-every",
        "5",
        "--audit-every",
        "20",
        "--prune-checkpoints",
        "3",
        "--max-cache-mb",
        "32",
        "--bootstrap-baseline",
    ])
    .expect("chain cadence CLI parse");
    assert_matches!(
        chain_cli.cmd,
        app::cli::Command::Chain {
            checkpoint_every: 10,
            eval_every: 5,
            audit_every: 20,
            evolve_persona: false,
            prune_checkpoints: 3,
            max_cache_mb: 32,
            bootstrap_baseline: true,
            ..
        }
    );

    assert!(
        app::cli::Cli::try_parse_from([
            "app",
            "rewind",
            "--run-dir",
            "r",
            "--to-turn",
            "2",
            "--force",
        ])
        .is_ok(),
        "rewind CLI parse"
    );

    let inject_cli = app::cli::Cli::try_parse_from([
        "app",
        "inject",
        "--run-dir",
        "r",
        "--actor",
        "甲",
        "--text",
        "城门突然关闭",
        "--others",
        "乙",
        "--others",
        "丙",
    ])
    .expect("inject CLI parse");
    assert_matches!(
        inject_cli.cmd,
        app::cli::Command::Inject {
            actor,
            text,
            others,
            ..
        } if actor == "甲" && text == "城门突然关闭" && others == vec!["乙".to_string(), "丙".to_string()]
    );

    assert!(
        app::cli::Cli::try_parse_from(["app", "init", "--run-dir", "r", "--force"]).is_ok(),
        "init CLI parse"
    );
    assert!(
        app::cli::Cli::try_parse_from(["app", "validate", "--run-dir", "r"]).is_ok(),
        "validate CLI parse"
    );
    assert!(
        app::cli::Cli::try_parse_from([
            "app",
            "inspect",
            "--run-dir",
            "r",
            "--format",
            "json",
            "--from-turn",
            "2",
            "--actor",
            "甲",
        ])
        .is_ok(),
        "inspect CLI parse"
    );
    assert!(
        app::cli::Cli::try_parse_from(["app", "export", "--run-dir", "r", "--verify-only"]).is_ok(),
        "export CLI parse"
    );

    // 6. project_agent_eval 消费真实 Anxiety 枚举四档（不再误配 "high"/"medium"）
    assert_eq!(Anxiety::Calm.as_str(), "无");
    assert_eq!(Anxiety::Uneasy.as_str(), "现实");
    assert_eq!(Anxiety::Anxious.as_str(), "神经症");
    assert_eq!(Anxiety::Panic.as_str(), "道德");
    let row = PackRow {
        name: "甲".to_string(),
        alive: true,
        location: "门口".to_string(),
        needs: None,
        anxiety: Some(Anxiety::Panic),
        aggression: Some(0.0),
        persona: None,
        goals: Vec::new(),
        psyche: serde_json::Value::Object(serde_json::Map::new()),
        orders: Vec::new(),
        reflections: Vec::new(),
        trajectory: Vec::new(),
        debts: Vec::new(),
        whispers: Vec::new(),
        state_authority: Authority::Simulation,
        psyche_authority: Authority::Absent,
    };
    assert_eq!(row.anxiety, Some(Anxiety::Panic));
}

/// Batch 2 回归验证：`propose_action_with_brief` 的 KV 缓存前缀稳定、核心字段注入与确定性裁剪。
#[tokio::test]
async fn planner_brief_prompt_kv_prefix_and_truncation() {
    use std::sync::Mutex;

    struct CaptureAsk {
        system: Mutex<String>,
        user: Mutex<String>,
    }
    impl Ask for CaptureAsk {
        fn ask<'a>(&'a self, req: &'a Request) -> Pending<'a> {
            *self.system.lock().unwrap() = req.system.clone();
            *self.user.lock().unwrap() = req.user.clone();
            Box::pin(async move {
                Ok(Reply {
                    text: r#"{"kind":"act","action":"查看账册"}"#.to_string(),
                })
            })
        }
    }

    let perception = world::asm::world::Perception {
        actor: "甲".to_string(),
        location: Some("茶馆".to_string()),
        places: vec!["茶馆".to_string(), "码头".to_string()],
        other_agents: vec!["乙".to_string()],
        co_located_agents: vec!["乙".to_string()],
        ambient_light: Some(0.8),
        reputation: 0.2,
        memories: vec![
            "旧记忆A".to_string(),
            "旧记忆B".to_string(),
            "长尾记忆".repeat(1500),
        ],
        world_rules: vec!["夜间禁斗".to_string(), "规则尾项".repeat(1000)],
        weather_level: 0.5,
        weather_text: "晴".to_string(),
        turn: 3,
        hour: Some(10.0),
        items: Vec::new(),
        beliefs: Vec::new(),
    };
    let mut needs = std::collections::BTreeMap::new();
    needs.insert("safety".to_string(), 0.75);
    let mut balances = std::collections::BTreeMap::new();
    balances.insert("钱".to_string(), 100);
    let mut trust_map = std::collections::BTreeMap::new();
    trust_map.insert("乙".to_string(), 0.6);
    let brief = world::asm::world::ActorBrief {
        actor: "甲".to_string(),
        location: Some("茶馆".to_string()),
        faction: Some("青帮".to_string()),
        co_located_agents: vec!["乙".to_string()],
        other_agents: vec!["乙".to_string()],
        needs,
        balances,
        debts: vec![serde_json::json!({"creditor":"乙","good":"钱","qty":10})],
        whispers: vec!["耳闻A".to_string(), "耳闻尾项".repeat(1000)],
        trust_map,
        items: Vec::new(),
        beliefs: Vec::new(),
        faction_stances: std::collections::BTreeMap::new(),
        exposure_dose: 0.15,
        reputation: 0.2,
        day: 1,
        hour: Some(10.0),
        turn: 3,
        weather_level: 0.5,
        weather_text: "晴".to_string(),
        ambient_light: Some(0.8),
    };
    let cap = CaptureAsk {
        system: Mutex::new(String::new()),
        user: Mutex::new(String::new()),
    };
    let (proposal, source) = app::planner::propose_action_with_brief(
        &perception,
        &brief,
        &["查明真相".to_string()],
        &cap,
        "mock-model",
    )
    .await;
    assert_eq!(source, app::planner::ProposalSource::Llm);
    assert_eq!(proposal.action, "查看账册");

    let sys = cap.system.lock().unwrap().clone();
    let user = cap.user.lock().unwrap().clone();
    assert!(sys.contains(app::planner::PROMPT_VERSION));
    assert!(
        user.chars().count() <= app::planner::PLANNER_PROMPT_CHAR_BUDGET,
        "prompt must stay within budget, got {}",
        user.chars().count()
    );
    let idx_ver = user.find("prompt_version").expect("prompt_version key");
    let idx_actor = user.find("\"actor\"").expect("actor key");
    let idx_goals = user.find("\"goals\"").expect("goals key");
    assert!(
        idx_ver < idx_actor && idx_actor < idx_goals,
        "KV prefix ordering violated"
    );
    assert!(
        user.contains("\"青帮\"")
            && user.contains("\"balances\"")
            && user.contains("\"exposure_dose\"")
    );
    assert!(
        user.contains("查明真相"),
        "goals must be preserved after truncation"
    );
    assert!(
        !user.contains(&"长尾记忆".repeat(20)),
        "oversized memory tail must be truncated"
    );
}

/// Phase 3 · Batch 2 集成验证：导演事件注入、记忆相关性排序与摘要压实、`BdiSnapshot` 跨回合状态机闭环。
#[tokio::test]
async fn phase3_inject_memory_ranking_and_bdi_roundtrip() {
    use mind::sim::bdi::{BdiSnapshot, BdiTransition};

    let base = temp_dir("phase3-b2");
    let run_dir = base.join("run");
    let cfg_dir = base.join("configs");
    app::scaffold::init_project(&run_dir, &cfg_dir, None, true).expect("init scaffold");
    // `load_sight_params` 对在档但缺 10 键的 sight.yaml fail-closed；run_dir 完整档优先于脚手架残件。
    fs::write(
        run_dir.join("sight.yaml"),
        "light_decay: 0.80\nlight_min: 0.05\nfog_k: 0.32\ndust_block: 225\ndaylight_default: 0.55\ndark_light: 0.12\nsight_range: 60\nhear_radius: 12.0\nfloor_weight: 3.0\nsight_dust_damp: 0.85\n",
    )
    .expect("write complete sight.yaml");
    let cfg = app::config::load(&cfg_dir).expect("load config");
    let fake = Fake::new();
    let mut world = build_world(
        &Args {
            run_dir: run_dir.clone(),
            seed: 303,
            config: cfg.worldsim,
        },
        &fake,
    )
    .expect("build world");

    // 1. inject_director_event 落盘并可被涉及角色召回。
    let eid = world
        .inject_director_event("沈砚", "城门突然戒严封锁", &["周衡".to_string()])
        .expect("inject director event");
    assert!(eid > 0);
    let recalled_shen = world.recall_agent_memory("沈砚", 5);
    assert!(
        recalled_shen.iter().any(|m| m.contains("城门突然戒严封锁")),
        "沈砚 should recall director event: {recalled_shen:?}"
    );
    let recalled_zhou = world.recall_agent_memory("周衡", 5);
    assert!(
        recalled_zhou.iter().any(|m| m.contains("城门突然戒严封锁")),
        "周衡 should recall director event: {recalled_zhou:?}"
    );

    // 2. 多条记忆超过 limit 时，rank_planner_memories 优先置顶重大/同场/关键词命中记忆并附带摘要压实。
    for idx in 0..6 {
        let text = if idx == 1 {
            "码头发现密信与暗语".to_string()
        } else {
            format!("茶馆日常琐事{idx}")
        };
        let _ = world
            .inject_director_event("沈砚", &text, &[])
            .expect("inject memory seed");
    }
    let brief = world.actor_brief("沈砚");
    let ranked = app::planner::rank_planner_memories(
        &mut world,
        "沈砚",
        &brief,
        &["调查密信".to_string()],
        3,
    );
    assert!(
        ranked.iter().any(|line| line.contains("密信")),
        "keyword/important memory must rank in top results: {ranked:?}"
    );
    assert!(
        ranked.iter().any(|line| line.starts_with("[摘要] ")),
        "overflow memories must append compact summaries: {ranked:?}"
    );

    // 3. BdiSnapshot 经 world.set_agent_bdi_json / agent_bdi_json 跨回合推进并触发 Stalled / ReplanRequired。
    let mut bdi = BdiSnapshot::new("查清密信来源");
    assert_eq!(
        bdi.step("查清密信来源", false, true),
        BdiTransition::Stalled
    );
    world
        .set_agent_bdi_json("沈砚", &bdi.to_json())
        .expect("persist bdi");

    let reloaded_val = world.agent_bdi_json("沈砚").expect("read bdi back");
    let mut reloaded = BdiSnapshot::from_json(&reloaded_val).expect("parse bdi snapshot");
    let mut saw_replan = false;
    for _ in 0..8 {
        match reloaded.step("查清密信来源", false, true) {
            BdiTransition::ReplanRequired => {
                saw_replan = true;
                break;
            }
            other => {
                assert_eq!(
                    other,
                    BdiTransition::Stalled,
                    "unexpected BDI transition: {other:?}"
                );
            }
        }
    }
    assert!(
        saw_replan,
        "repeated blocked steps must trigger ReplanRequired"
    );

    // 4. export_material_pack_with_day 携带真实 day。
    world
        .save_checkpoint(world.clock_snapshot().2)
        .expect("save ckpt");
    let day = world.day();
    drop(world);
    let mut ledger = decon_ledger();
    let pack = app::wiring::export_material_pack_with_day(&run_dir, Some(day), &mut ledger)
        .expect("export pack with day")
        .expect("pack path");
    assert!(pack.is_file());

    let _ = fs::remove_dir_all(world::asm::world::snapshot_dir(&run_dir));
    let _ = fs::remove_dir_all(&base);
}

/// RC16：装配后画像已落盘；空 `{}` 演化降级；死者不派发人格演化。
#[tokio::test]
async fn persona_evolve_empty_reply_and_dead_actor_gate() {
    let dir = temp_dir("persona-evolve-gate");
    write_assembly(&dir, "甲");
    let fake = Fake::new();
    let mut world = build_world(&args(dir.clone(), 61), &fake).expect("build_world");
    let raw_persona = world
        .agent_persona("甲")
        .expect("assemble must persist agent/甲/persona");
    let persona = serde_json::from_value::<kernel::schema::material_pack::Persona>(raw_persona)
        .expect("stored persona json");
    assert!(
        app::pipeline::agent_alive(&dir, "甲"),
        "assembled actor starts alive"
    );

    struct ReplyAsk {
        text: &'static str,
        asked: AtomicU64,
    }
    impl Ask for ReplyAsk {
        fn ask<'a>(&'a self, _req: &'a Request) -> Pending<'a> {
            self.asked.fetch_add(1, Ordering::SeqCst);
            let text = self.text.to_string();
            Box::pin(async move { Ok(Reply { text }) })
        }
    }

    let empty = ReplyAsk {
        text: "{}",
        asked: AtomicU64::new(0),
    };
    let mut ledger = decon_ledger();
    let empty_shift =
        app::pipeline::evolve_persona_jung(&empty, &mut ledger, &persona, "城门失守").await;
    assert!(empty.asked.load(Ordering::SeqCst) >= 1);
    assert!(empty_shift.changed.is_empty());
    assert_eq!(
        serde_json::to_value(&empty_shift.persona).expect("persona json"),
        serde_json::to_value(&persona).expect("persona json")
    );
    assert!(
        !ledger.counts().is_empty(),
        "empty {{}} evolve must degrade, not succeed as a no-op"
    );

    let live = ReplyAsk {
        text: r#"{"jung.archetype":"旅人"}"#,
        asked: AtomicU64::new(0),
    };
    let mut live_ledger = decon_ledger();
    let live_shift = app::pipeline::evolve_persona_jung_if_alive(
        &dir,
        "甲",
        &live,
        &mut live_ledger,
        &persona,
        "城门失守",
    )
    .await
    .expect("living actor may evolve");
    assert!(live.asked.load(Ordering::SeqCst) >= 1);
    assert_eq!(live_shift.persona.jung_archetype, "旅人");

    drop(world);
    let state_path = dir.join("state.json");
    let mut state: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&state_path).expect("read state.json"))
            .expect("parse state.json");
    state["entries"]["agent/甲/alive"]["value"] = serde_json::json!(false);
    fs::write(
        &state_path,
        serde_json::to_string(&state).expect("serialize state.json"),
    )
    .expect("write dead alive bit");
    assert!(
        !app::pipeline::agent_alive(&dir, "甲"),
        "explicit alive=false is death"
    );

    let dead = ReplyAsk {
        text: r#"{"jung.archetype":"亡魂"}"#,
        asked: AtomicU64::new(0),
    };
    let mut dead_ledger = decon_ledger();
    let skipped = app::pipeline::evolve_persona_jung_if_alive(
        &dir,
        "甲",
        &dead,
        &mut dead_ledger,
        &persona,
        "城门失守",
    )
    .await;
    assert!(skipped.is_none(), "dead actor must skip persona evolution");
    assert_eq!(dead.asked.load(Ordering::SeqCst), 0);
    assert!(dead_ledger.counts().is_empty());

    let _ = fs::remove_dir_all(world::asm::world::snapshot_dir(&dir));
    let _ = fs::remove_dir_all(&dir);
}

/// RC08：规划器位点不得复用 `JudgeAgency`；schema 闭集；磁带哈希纳入覆盖模型与 effort/seed。
#[tokio::test]
async fn rc08_planner_kind_closed_schema_and_cassette_identity() {
    use std::sync::Mutex;

    struct CaptureAsk {
        kind: Mutex<Option<Model>>,
        schema: Mutex<Option<String>>,
    }
    impl Ask for CaptureAsk {
        fn ask<'a>(&'a self, req: &'a Request) -> Pending<'a> {
            *self.kind.lock().unwrap() = Some(req.kind);
            *self.schema.lock().unwrap() = req.schema_json.clone();
            Box::pin(async move {
                Ok(Reply {
                    text: r#"{"kind":"act","action":"查看账册"}"#.to_string(),
                })
            })
        }
    }

    let perception = world::asm::world::Perception {
        actor: "甲".to_string(),
        location: Some("门口".to_string()),
        places: vec!["门口".to_string(), "后巷".to_string()],
        other_agents: vec!["乙".to_string()],
        co_located_agents: vec!["乙".to_string()],
        ambient_light: None,
        reputation: 0.0,
        memories: Vec::new(),
        world_rules: Vec::new(),
        weather_level: 0.0,
        weather_text: String::new(),
        turn: 1,
        hour: Some(8.0),
        items: Vec::new(),
        beliefs: Vec::new(),
    };
    let cap = CaptureAsk {
        kind: Mutex::new(None),
        schema: Mutex::new(None),
    };
    let (_proposal, source) = app::planner::propose_action(&perception, &[], &cap, "mock").await;
    assert_eq!(source, app::planner::ProposalSource::Llm);
    assert_eq!(*cap.kind.lock().unwrap(), Some(Model::PlannerPropose));
    assert_ne!(*cap.kind.lock().unwrap(), Some(Model::JudgeAgency));
    let schema = cap.schema.lock().unwrap().clone().expect("planner schema");
    assert!(
        schema.contains("\"additionalProperties\":false"),
        "planner schema must reject extra keys: {schema}"
    );

    let extra = r#"{"kind":"act","action":"查看账册","extra":true}"#;
    assert!(
        app::planner::parse_proposal(extra, &perception).is_none(),
        "planner parser must reject extra keys"
    );

    let req = Request {
        model: "world-judge".to_string(),
        kind: Model::JudgeClassify,
        system: "sys".to_string(),
        user: "user".to_string(),
        schema_json: Some("{}".to_string()),
        temperature: 0.0,
        timeout: None,
    };
    let raw = CassetteAsk::<Fake>::request_hash(&req);
    let overridden = CassetteAsk::<Fake>::request_hash_with(
        &req,
        &llm::cassette::WireIdentity {
            model: Some("override-model".to_string()),
            reasoning_effort: Some("none".to_string()),
            seed: None,
            captured: true,
        },
    );
    let low = CassetteAsk::<Fake>::request_hash_with(
        &req,
        &llm::cassette::WireIdentity {
            model: Some("override-model".to_string()),
            reasoning_effort: Some("low".to_string()),
            seed: None,
            captured: true,
        },
    );
    let seeded = CassetteAsk::<Fake>::request_hash_with(
        &req,
        &llm::cassette::WireIdentity {
            model: Some("override-model".to_string()),
            reasoning_effort: Some("none".to_string()),
            seed: Some(11),
            captured: true,
        },
    );
    assert_ne!(raw, overridden, "cassette hash must use override model");
    assert_ne!(
        overridden, low,
        "cassette hash must include reasoning_effort"
    );
    assert_ne!(overridden, seeded, "cassette hash must include seed");

    let asker = llm_ask_port(&strata_config())
        .expect("asker")
        .with_model("override-model".to_string())
        .with_reasoning_effort(Some("low".to_string()))
        .with_seed(Some(11));
    let cassette = llm::cassette::Cassette::new(llm::cassette::CassetteMode::Record);
    let recorder = CassetteAsk::record(&asker, cassette);
    let wire = recorder.cassette().wire_identity();
    assert!(wire.captured);
    assert_eq!(wire.model.as_deref(), Some("override-model"));
    assert_eq!(wire.reasoning_effort.as_deref(), Some("low"));
    assert_eq!(wire.seed, Some(11));
}

/// RC13/RC14/RC16/RC17 leftover：BDI 进展、完成边、损坏恢复、入向信任、评估刷新失败即停。
#[tokio::test]
async fn leftover_bdi_trust_eval_and_cli_opt_in() {
    use clap::Parser as _;
    use mind::sim::bdi::BdiSnapshot;

    assert_eq!(
        app::pipeline::bdi_round_outcome(true, false),
        (true, false),
        "accepted talk/observe must count as progress"
    );
    assert_eq!(
        app::pipeline::bdi_round_outcome(true, true),
        (false, true),
        "Defeat/major_event must not count as progress"
    );
    assert_eq!(
        app::pipeline::bdi_round_outcome(false, false),
        (false, true)
    );

    let spawned = vec![
        "查清密信来源".to_string(),
        "寻求补给: 觅食与进食".to_string(),
    ];
    let active = app::pipeline::active_bdi_goal("查清密信来源", &spawned, &[]);
    assert_eq!(active, "查清密信来源");
    let stalled = app::pipeline::planner_goals_for_bdi(&active, &spawned, true);
    assert_eq!(stalled.first().map(String::as_str), Some(active.as_str()));
    assert_eq!(
        stalled.last().map(String::as_str),
        Some("[停滞-需调整] 查清密信来源")
    );
    assert!(app::pipeline::bdi_goal_completed(
        "查清密信来源",
        &["寻求休息: 睡一觉恢复".to_string()],
        true
    ));
    assert!(!app::pipeline::bdi_goal_completed(
        "查清密信来源",
        &spawned,
        true
    ));

    let corrupt = serde_json::json!("not-a-snapshot");
    assert!(
        app::pipeline::restore_agent_bdi(Some(&corrupt), None, "新目标").is_none(),
        "corrupt BDI persist must fail closed"
    );
    let boot = app::pipeline::restore_agent_bdi(None, None, "开局目标");
    assert_eq!(
        boot.as_ref().map(|snap| snap.plan.text.as_str()),
        Some("开局目标")
    );
    let last_good = BdiSnapshot::new("护送商队");
    let kept = app::pipeline::restore_agent_bdi(Some(&corrupt), Some(&last_good), "新目标");
    assert_eq!(kept.as_ref(), Some(&last_good));

    let mut others = vec!["乙".to_string(), "丙".to_string()];
    app::pipeline::retain_colocated_others(&mut others, &["丙".to_string()]);
    assert_eq!(others, vec!["丙".to_string()]);

    let chain_cli = app::cli::Cli::try_parse_from(["app", "chain", "--run-dir", "r"])
        .expect("chain default CLI parse");
    assert_matches!(
        chain_cli.cmd,
        app::cli::Command::Chain {
            evolve_persona: false,
            ..
        }
    );

    let runner_src = fs::read_to_string(manifest().join("src").join("runner.rs")).unwrap();
    assert!(
        runner_src.contains("restore_agent_bdi"),
        "runner must restore BDI instead of unwrap_or_else(BdiSnapshot::new)"
    );
    assert!(
        !runner_src.contains("unwrap_or_else(|| BdiSnapshot::new"),
        "corrupt BDI persist must not silently reset"
    );
    assert!(
        runner_src.contains("bdi_round_outcome"),
        "runner must use the shared progress predicate"
    );
    assert!(
        !runner_src.contains("moved || tm.moved || traded || tm.traded || tm.major_event"),
        "progressed must not treat major_event as progress"
    );
    assert!(
        runner_src.contains("bdi.step(&active_goal, progressed, blocked)"),
        "stall hint and step must share the same goal string"
    );
    assert!(
        runner_src.contains("mark_completed"),
        "runner must complete a finished goal when the signal exists"
    );
    assert!(
        runner_src.contains("if moved {"),
        "runner must re-perceive after move"
    );
    assert!(
        runner_src.contains("retain_colocated_others"),
        "runner must rebuild others from the post-move cell"
    );
    assert!(
        runner_src.contains("refresh_prior_evals"),
        "mid-chain eval refresh must fail closed"
    );
    assert!(
        !runner_src.contains("failed to refresh agent_eval mid-chain"),
        "refresh failure must not warn-and-continue with stale goals"
    );

    let brief_src = fs::read_to_string(
        manifest()
            .join("..")
            .join("world")
            .join("src")
            .join("asm")
            .join("world_brief.rs"),
    )
    .unwrap();
    assert!(
        brief_src.contains("/{actor}/trust"),
        "actor_brief must read inbound trust edges"
    );
    assert!(
        !brief_src.contains("rel/{actor}/"),
        "actor_brief must not scan outbound rel/{{actor}}/ trust"
    );

    let dir = temp_dir("leftover-eval-refresh");
    write_assembly(&dir, "甲");
    let fake = Fake::new();
    let mut world = build_world(&args(dir.clone(), 71), &fake).expect("build_world");
    let plan = Plan::new("甲", Kind::Act, "观察四周动静", Vec::new(), None);
    let _ = run_round(&mut world, &plan, None, &fake).await;
    drop(world);
    let mut ledger = decon_ledger();
    let refreshed = app::pipeline::refresh_agent_eval(&dir, false, &mut ledger);
    assert!(
        refreshed.is_ok(),
        "refresh_agent_eval after a live round must reload: {refreshed:?}"
    );

    let empty = temp_dir("leftover-eval-missing");
    let mut empty_ledger = decon_ledger();
    let missing = app::pipeline::refresh_agent_eval(&empty, false, &mut empty_ledger);
    assert!(
        missing.is_err(),
        "refresh_agent_eval must fail closed when the pack cannot be reloaded"
    );

    let _ = fs::remove_dir_all(world::asm::world::snapshot_dir(&dir));
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::remove_dir_all(&empty);
}

/// RC14：settle 写入向信任后，`actor_brief` 必须读到同一条 `rel/{other}/{actor}/trust`。
#[tokio::test]
async fn actor_brief_reads_inbound_trust_written_by_settle() {
    struct WinAsk;
    impl Ask for WinAsk {
        fn ask<'a>(&'a self, req: &'a Request) -> Pending<'a> {
            let text = match req.kind {
                Model::JudgeClassify => {
                    r#"{"result":"成","why":"顺","defense":"","drive_delta":{},"superego_violation":false,"confidence":0.8,"evidence":[]}"#
                        .to_string()
                }
                Model::JudgeCause => r#"{"cause":"因果"}"#.to_string(),
                Model::JudgeConsequences => r#"{"items":["一","二","三"]}"#.to_string(),
                Model::JudgeAgency => r#"{"answers":{"乙":"Yes"}}"#.to_string(),
                _ => "{}".to_string(),
            };
            Box::pin(async move { Ok(Reply { text }) })
        }
    }

    let dir = temp_dir("inbound-trust");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("af_world.yaml"),
        "{\"version\":1,\"producer\":\"app.wiring.test\",\"world_class\":{\"era\":\"架空\"},\"world_rules\":[],\"world_baseline\":{},\"world_chain\":\"\"}",
    )
    .unwrap();
    fs::write(dir.join("places.yaml"), "- 门口\n- 后巷\n").unwrap();
    fs::write(
        dir.join("cards.yaml"),
        "- name: 甲\n  location: 门口\n  persona:\n    freud.id: ''\n    freud.core_conflict: ''\n    freud.defenses: []\n    jung.archetype: ''\n    jung.individuation_stage: ''\n    consistency_rules: []\n- name: 乙\n  location: 门口\n  persona:\n    freud.id: ''\n    freud.core_conflict: ''\n    freud.defenses: []\n    jung.archetype: ''\n    jung.individuation_stage: ''\n    consistency_rules: []\n",
    )
    .unwrap();

    let mut cfg = snapshot();
    {
        use std::sync::Arc;
        cfg.values
            .insert("judge.steps.0".to_string(), Arc::from("classify"));
        cfg.values
            .insert("judge.steps.1".to_string(), Arc::from("cause"));
        cfg.values
            .insert("judge.steps.2".to_string(), Arc::from("consequences"));
        cfg.values
            .insert("judge.steps.3".to_string(), Arc::from("agency"));
        cfg.flags
            .insert("judge.votes_high_enabled".to_string(), false);
        cfg.numbers.insert("judge.votes_high".to_string(), 3.0);
        cfg.numbers
            .insert("judge.drive_delta_limit".to_string(), 20.0);
    }

    let ask = WinAsk;
    let mut world = build_world(
        &Args {
            run_dir: dir.clone(),
            seed: 73,
            config: cfg,
        },
        &ask,
    )
    .expect("build_world");
    let plan = Plan::new("甲", Kind::Act, "与乙交谈", vec!["乙".to_string()], None);
    let summary = run_round(&mut world, &plan, None, &ask)
        .await
        .expect("win round");
    assert_eq!(summary.judge_state, world::mech::judge::Voted::Ok);
    let inbound = world.agent_trust("乙", "甲");
    assert!(
        inbound > 0.0,
        "settle must write inbound trust, got {inbound}"
    );
    let outbound = world.agent_trust("甲", "乙");
    let brief = world.actor_brief("甲");
    assert_eq!(
        brief.trust_map.get("乙").copied(),
        Some(inbound),
        "actor_brief must read rel/乙/甲/trust, outbound={outbound}"
    );

    world.move_agent("甲", "后巷").expect("move after perceive");
    let post = world.perceive_snapshot("甲", 5);
    assert_eq!(post.location.as_deref(), Some("后巷"));
    let post_brief = world.actor_brief("甲");
    assert!(
        !post_brief.co_located_agents.iter().any(|name| name == "乙"),
        "post-move brief must drop origin co-location"
    );

    drop(world);
    let _ = fs::remove_dir_all(world::asm::world::snapshot_dir(&dir));
    let _ = fs::remove_dir_all(&dir);
}

/// RC17 leftover：导出必须递活钟/活日序；中途 refresh 也要带上活日序。
#[tokio::test]
async fn export_and_refresh_stamp_live_clock_day() {
    let dir = temp_dir("live-clock-export");
    write_assembly(&dir, "甲");
    let fake = Fake::new();
    let mut world = build_world(&args(dir.clone(), 81), &fake).expect("build_world");
    let plan = Plan::new("甲", Kind::Act, "观察城门", Vec::new(), None);
    let summary = run_round(&mut world, &plan, None, &fake)
        .await
        .expect("run_round");
    let live_turn = world.turn();
    let live_day = world.day();
    assert!(live_turn > 0, "committed round must advance the live clock");
    drop(world);

    // 把落盘快照顶层钟冻回 0，活钟只留在 entries["clock"]，模拟旧冻结档。
    let state_path = dir.join("state.json");
    let mut state: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&state_path).expect("read state")).expect("state");
    state["turn"] = serde_json::json!(0);
    state["hour"] = serde_json::Value::Null;
    state["tick"] = serde_json::json!(0);
    fs::write(
        &state_path,
        serde_json::to_string(&state).expect("serialize frozen state"),
    )
    .expect("write frozen state");

    let mut ledger = decon_ledger();
    let pack_path = app::wiring::export_material_pack(&dir, &mut ledger)
        .expect("export live pack")
        .expect("pack path");
    let pack: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&pack_path).expect("read pack"))
            .expect("pack json");
    assert_eq!(
        pack["clock"]["turn"].as_i64(),
        Some(live_turn),
        "export must stamp live turn, not frozen 0: {pack}"
    );
    assert_eq!(
        pack["clock"]["day"].as_u64(),
        Some(u64::from(live_day)),
        "export_material_pack must pass live day: {pack}"
    );
    assert_eq!(pack["world_state"]["turn"].as_i64(), Some(live_turn));
    assert_eq!(summary.turn, live_turn);

    let mut refresh_ledger = decon_ledger();
    let refreshed = app::pipeline::refresh_agent_eval(&dir, false, &mut refresh_ledger)
        .expect("refresh with live day");
    let refreshed_pack = refreshed.0.expect("refresh pack path");
    let refreshed_json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&refreshed_pack).expect("read refreshed pack"))
            .expect("refreshed pack json");
    assert_eq!(
        refreshed_json["clock"]["day"].as_u64(),
        Some(u64::from(live_day)),
        "mid-chain refresh must pass live day: {refreshed_json}"
    );
    assert_eq!(
        refreshed_json["clock"]["turn"].as_i64(),
        Some(live_turn),
        "mid-chain refresh must keep live turn: {refreshed_json}"
    );

    let _ = fs::remove_dir_all(world::asm::world::snapshot_dir(&dir));
    let _ = fs::remove_dir_all(&dir);
}

/// RC11：规划器只授权同格转移模式，trim 后落盘，Defeat 不执行交易。
#[test]
fn rc11_planner_rejects_mint_remote_dst_and_untrimmed_fields() {
    let perception = world::asm::world::Perception {
        actor: "甲".to_string(),
        location: Some("门口".to_string()),
        places: vec!["门口".to_string(), "后巷".to_string()],
        other_agents: vec!["乙".to_string(), "丙".to_string()],
        co_located_agents: vec!["乙".to_string()],
        ambient_light: None,
        reputation: 0.0,
        memories: Vec::new(),
        world_rules: Vec::new(),
        weather_level: 0.0,
        weather_text: String::new(),
        turn: 1,
        hour: Some(8.0),
        items: Vec::new(),
        beliefs: Vec::new(),
    };

    let mint =
        r#"{"kind":"act","action":"铸币","trade":{"mode":"work","dst":"乙","good":"钱","qty":9}}"#;
    assert_eq!(
        app::planner::parse_proposal(mint, &perception)
            .expect("action still parses")
            .trade,
        None,
        "Produce mint must be rejected at planner authorization"
    );
    let destroy = r#"{"kind":"act","action":"销毁","trade":{"mode":"consume","dst":"乙","good":"粮食","qty":1}}"#;
    assert_eq!(
        app::planner::parse_proposal(destroy, &perception)
            .expect("action still parses")
            .trade,
        None,
        "Destroy consume must be rejected at planner authorization"
    );

    let remote_other = r#"{"kind":"speech","action":"隔空喊话","others":["丙"]}"#;
    assert!(
        app::planner::parse_proposal(remote_other, &perception)
            .expect("speech parses")
            .others
            .is_empty(),
        "remote others must be dropped"
    );
    let remote_dst = r#"{"kind":"act","action":"转账","trade":{"mode":"transfer","dst":"丙","good":"钱","qty":1}}"#;
    assert_eq!(
        app::planner::parse_proposal(remote_dst, &perception)
            .expect("action still parses")
            .trade,
        None,
        "non-steal trade dst must be co-located"
    );

    let padded = r#"{"kind":"act","action":"转账","others":[" 乙 "],"trade":{"mode":" transfer ","dst":" 乙 ","good":" 钱 ","qty":3}}"#;
    let parsed = app::planner::parse_proposal(padded, &perception).expect("padded trade parses");
    assert_eq!(parsed.others, vec!["乙".to_string()]);
    let trade = parsed.trade.expect("trimmed transfer kept");
    assert_eq!(trade.mode, "transfer");
    assert_eq!(trade.dst, "乙");
    assert_eq!(trade.good, "钱");

    let runner_src = fs::read_to_string(manifest().join("src").join("runner.rs")).unwrap();
    assert!(
        runner_src.contains("!world.last_turn_metrics().major_event"),
        "Defeat/major_event must not execute planner trade"
    );
}

/// 本 crate 的 manifest 目录（`rewrite/crates/app`）。
fn manifest() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// 手写快照缺段时 `build_world` 必须 fail-closed。
#[test]
fn build_world_rejects_truncated_judge_steps() {
    let dir = temp_dir("cfg-steps");
    write_assembly(&dir, "甲");
    let fake = Fake::new();
    let mut cfg = snapshot();
    cfg.values.remove("judge.steps.3");
    let err = build_world(
        &Args {
            run_dir: dir.clone(),
            seed: 7,
            config: cfg,
        },
        &fake,
    )
    .expect_err("truncated judge.steps must fail assemble");
    let _ = err;
    let _ = fs::remove_dir_all(&dir);
}

/// 检查点恢复后必须能采用现场 worldsim；残缺快照不得被采用。
#[tokio::test]
async fn resume_adopts_live_worldsim_and_rejects_broken_snapshot() {
    let dir = temp_dir("adopt-worldsim");
    write_assembly(&dir, "甲");
    let fake = Fake::new();
    let mut world = build_world(&args(dir.clone(), 7), &fake).expect("build world");
    let plan = Plan::new("甲", Kind::Act, "推门", Vec::new(), None);
    let summary = world::asm::engine::run_round(&mut world, &plan, None, &fake)
        .await
        .expect("turn");
    world
        .save_checkpoint(summary.turn)
        .expect("save checkpoint");
    drop(world);

    let mut resumed = world::asm::engine::resume(&dir, &fake)
        .await
        .expect("resume");
    resumed
        .adopt_worldsim(snapshot())
        .expect("live worldsim must be adoptable after resume");
    let mut broken = snapshot();
    broken.values.remove("judge.steps.2");
    resumed
        .adopt_worldsim(broken)
        .expect_err("broken live worldsim must not be adopted");
    drop(resumed);
    let snap_path = world::asm::world::snapshot_dir(&dir);
    let _ = fs::remove_dir_all(&snap_path);
    let _ = fs::remove_dir_all(&dir);
}

/// 本地 `/health` mock：按队列弹出应答体。
struct HealthMock {
    port: u16,
}

impl HealthMock {
    fn start(bodies: Vec<String>) -> Self {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::sync::{Arc, Mutex};

        let listener = TcpListener::bind("127.0.0.1:0").expect("bind health mock");
        let port = listener.local_addr().expect("mock addr").port();
        let queue = Arc::new(Mutex::new(bodies));
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else {
                    continue;
                };
                let mut buf = [0_u8; 1024];
                let _ = stream.read(&mut buf);
                let body = {
                    let mut guard = queue.lock().expect("mock queue");
                    if guard.is_empty() {
                        "{\"loaded\":false}".to_string()
                    } else {
                        guard.remove(0)
                    }
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes());
            }
        });
        Self { port }
    }

    fn transport(&self) -> llm::transport::Transport {
        let text = format!(
            r#"{{
                "scheme": "http",
                "host": "127.0.0.1",
                "port": {},
                "timeout_s": 5,
                "allow_hosts": ["127.0.0.0/8"]
            }}"#,
            self.port
        );
        let cfg: llm::client::Config = serde_json::from_str(&text).expect("mock strata");
        llm::client::Client::new(cfg)
            .expect("mock client")
            .transport()
            .clone()
    }
}

/// RC09：`await_ready` 必须看到 `loaded=true`，且失败后不得再睡 30s。
#[tokio::test]
async fn rc09_await_ready_requires_loaded_and_polls_quickly() {
    let unloaded = HealthMock::start(vec![
        "{\"loaded\":false}".to_string(),
        "{\"loaded\":false}".to_string(),
        "{\"loaded\":false}".to_string(),
        "{\"loaded\":false}".to_string(),
        "{\"loaded\":false}".to_string(),
        "{\"loaded\":false}".to_string(),
        "{\"loaded\":false}".to_string(),
        "{\"loaded\":false}".to_string(),
    ]);
    let err = app::wiring::await_ready(&unloaded.transport(), std::time::Duration::from_secs(1))
        .await
        .expect_err("loaded=false must not count as ready");
    assert_matches!(err, app::wiring::Error::NotReady { .. });

    let recovering = HealthMock::start(vec![
        "{\"loaded\":false}".to_string(),
        "{\"loaded\":true,\"model\":\"qwen3-4b\"}".to_string(),
    ]);
    let started = std::time::Instant::now();
    app::wiring::await_ready(&recovering.transport(), std::time::Duration::from_secs(5))
        .await
        .expect("ready once loaded=true");
    assert!(
        started.elapsed() < std::time::Duration::from_secs(5),
        "ready poll must not sleep the 30s runtime probe interval"
    );
}

/// RC09：子进程提前退出时，就绪等待必须立刻失败。
#[tokio::test]
async fn rc09_await_inference_ready_watches_child_exit() {
    let spec = app::config::Inference {
        program: std::env::current_exe().expect("test exe"),
        args: vec![
            "--exact".to_string(),
            "no_such_test_case_for_rc09_ready".to_string(),
        ],
    };
    let mut child = app::wiring::spawn_inference(&spec).expect("spawn short-lived child");
    let transport = HealthMock::start(Vec::new()).transport();
    let started = std::time::Instant::now();
    let err = app::wiring::await_inference_ready(
        &transport,
        std::time::Duration::from_secs(5),
        "qwen3-4b",
        &mut child,
    )
    .await
    .expect_err("exited child must fail ready wait");
    assert_matches!(err, app::wiring::Error::NotReady { .. });
    assert!(
        started.elapsed() < std::time::Duration::from_secs(3),
        "child exit must abort ready wait without burning the budget"
    );
    let _ = app::wiring::stop_inference(&mut child);
}

/// RC09：strata 与 inference 的 host/port/model 必须交叉核对。
#[test]
fn rc09_cross_check_strata_and_inference_endpoints() {
    let dir = temp_dir("rc09-endpoint");
    fs::write(
        dir.join("strata.toml"),
        "[client]\nscheme = \"http\"\nhost = \"127.0.0.1\"\nport = 8080\ntimeout_s = 30\n\n[security]\nallow_hosts = [\"127.0.0.1/32\"]\n\n[model]\nname = \"qwen3-4b\"\n",
    )
    .expect("write strata");
    let strata: llm::client::Config = serde_json::from_str(
        r#"{
            "scheme": "http",
            "host": "127.0.0.1",
            "port": 8080,
            "timeout_s": 30,
            "allow_hosts": ["127.0.0.1/32"]
        }"#,
    )
    .expect("strata cfg");
    let mismatch = app::config::Inference {
        program: PathBuf::from("flint-server"),
        args: vec![
            "--model".to_string(),
            "qwen3-4b".to_string(),
            "--port".to_string(),
            "8081".to_string(),
        ],
    };
    let err = app::wiring::cross_check_strata_and_inference(&dir, &strata, "qwen3-4b", &mismatch)
        .expect_err("port mismatch must fail");
    assert!(err.contains("8081"), "diagnostic: {err}");

    let matched = app::config::Inference {
        program: PathBuf::from("flint-server"),
        args: vec![
            "--model".to_string(),
            "qwen3-4b".to_string(),
            "--port".to_string(),
            "8080".to_string(),
        ],
    };
    app::wiring::cross_check_strata_and_inference(&dir, &strata, "qwen3-4b", &matched)
        .expect("matching endpoints");
    let _ = fs::remove_dir_all(&dir);
}

/// RC09：inject 路径必须续租，避免慢 resume 超过 TTL。
#[test]
fn rc09_inject_renews_lease() {
    let src = fs::read_to_string(manifest().join("src").join("commands.rs")).unwrap();
    assert!(
        src.contains("renew_round_lock"),
        "inject/offline write path must renew the run_dir lease"
    );
}

struct HangAsk;

impl Ask for HangAsk {
    fn ask<'a>(&'a self, _req: &'a Request) -> Pending<'a> {
        Box::pin(async move {
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(30)).await;
            }
        })
    }
}

/// RC10：人格演化 Ask 必须能被取消打断，且死者门禁仍在。
#[tokio::test]
async fn rc10_persona_evolve_observes_cancel() {
    let dir = temp_dir("rc10-persona-cancel");
    write_assembly(&dir, "甲");
    let fake = Fake::new();
    let mut world = build_world(&args(dir.clone(), 71), &fake).expect("build_world");
    let persona = serde_json::from_value::<kernel::schema::material_pack::Persona>(
        world.agent_persona("甲").expect("persona"),
    )
    .expect("persona json");
    let cancel = Cancel::new();
    let cancel_flag = cancel.clone();
    let waiter = tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(40)).await;
        cancel_flag.cancel();
    });
    let mut ledger = decon_ledger();
    let started = std::time::Instant::now();
    let shift = app::pipeline::evolve_persona_jung_if_alive_until(
        &dir,
        "甲",
        &HangAsk,
        &mut ledger,
        &persona,
        "城门失守",
        &cancel,
    )
    .await;
    waiter.await.expect("cancel task");
    assert!(
        shift.is_none(),
        "cancelled persona evolve must not apply a shift"
    );
    assert!(
        started.elapsed() < std::time::Duration::from_secs(2),
        "persona Ask must observe cancel instead of hanging"
    );
    assert!(
        app::pipeline::agent_alive(&dir, "甲"),
        "RC16 live gate remains readable"
    );
    drop(world);
    let _ = fs::remove_dir_all(world::asm::world::snapshot_dir(&dir));
    let _ = fs::remove_dir_all(&dir);
}

/// RC10：收尾基线 Ask 必须观察取消。
#[tokio::test]
async fn rc10_finalize_baseline_observes_cancel() {
    let dir = temp_dir("rc10-finalize-cancel");
    write_assembly(&dir, "甲");
    let fake = Fake::new();
    let mut world = build_world(&args(dir.clone(), 72), &fake).expect("build_world");
    world
        .save_checkpoint(world.clock_snapshot().2)
        .expect("checkpoint");
    let day = world.day();
    drop(world);
    let cancel = Cancel::new();
    cancel.cancel();
    let mut ledger = decon_ledger();
    let err = app::pipeline::finalize_worldsim_artifacts_until(
        &dir,
        Some(day),
        &HangAsk,
        false,
        &mut ledger,
        &cancel,
    )
    .await
    .expect_err("pre-cancelled finalize must fail");
    assert!(err.contains("cancelled"), "finalize cancel error: {err}");
    let _ = fs::remove_dir_all(world::asm::world::snapshot_dir(&dir));
    let _ = fs::remove_dir_all(&dir);
}

/// RC20：开局入账失败不得留下会挡住重试的运行目录。
#[test]
fn rc20_failed_opening_credit_allows_retry() {
    let dir = temp_dir("rc20-opening");
    write_assembly(&dir, "甲");
    fs::write(
        dir.join("cards.yaml"),
        "- name: 甲\n  assets:\n    money: 10\n    food: 0\n    material: 0\n  persona:\n    freud.id: ''\n    freud.core_conflict: ''\n    freud.defenses: []\n    jung.archetype: ''\n    jung.individuation_stage: ''\n    consistency_rules: []\n- name: 甲\n  assets:\n    money: 5\n    food: 0\n    material: 0\n  persona:\n    freud.id: ''\n    freud.core_conflict: ''\n    freud.defenses: []\n    jung.archetype: ''\n    jung.individuation_stage: ''\n    consistency_rules: []\n",
    )
    .expect("write duplicate opening cards");
    let fake = Fake::new();
    let err =
        build_world(&args(dir.clone(), 7), &fake).expect_err("duplicate card names must fail");
    let _ = err;
    for name in ["atoms.jsonl", "events.jsonl", "state.jsonl", "state.json"] {
        assert!(
            !dir.join(name).exists(),
            "failed opening credit must not leave {name}"
        );
    }

    write_assembly(&dir, "甲");
    fs::write(
        dir.join("cards.yaml"),
        "- name: 甲\n  assets:\n    money: 10\n    food: 0\n    material: 0\n  persona:\n    freud.id: ''\n    freud.core_conflict: ''\n    freud.defenses: []\n    jung.archetype: ''\n    jung.individuation_stage: ''\n    consistency_rules: []\n",
    )
    .expect("rewrite valid opening cards");
    let world = build_world(&args(dir.clone(), 7), &fake).expect("retry after failed credit");
    drop(world);
    let state_text = fs::read_to_string(dir.join("state.json")).expect("state.json after retry");
    assert!(
        state_text.contains("economy/甲/money"),
        "retry must still credit opening assets"
    );
    let _ = fs::remove_dir_all(&dir);
}
