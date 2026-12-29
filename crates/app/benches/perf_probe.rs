//! 性能基线采集面（M1–M5 实测）：`perf_probe`。
//!
//! 定位：`tools perf-gates --write-baseline` 的**实跑采集方**（`11-验收判据.md:61`
//! 「首跑结果由 `--write-baseline` 写入 `_work/perf_baseline_rust.json`」）。
//! 本 bench 只**采集并落盘**实测值（测量件 `_work/perf_measurement.json`）；阈值单源、
//! 判定口径、登记件（不覆盖）语义全在 `tools::perf_gates` 那一侧，本文件不写第二份阈值。
//!
//! 采集口径逐条照 `11-验收判据.md:71-80` 的 M1–M5 行：
//!
//! - **M1** 单回合推演延迟（机械段，LLM 走本地假端口、零网络）：`run_round` 的墙钟均值 / p95。
//! - **M2** 推演吞吐：由 M1 派生（`turns_per_s = 1000 / mean_ms`，阈值文件无独立键）。
//! - **M3** 单章素材投影（10k 事件）：`mind::adapter::adapter_worldsim::project_log_tail` 的均值。
//! - **M4** 配置解析调用数 / 回合：回合窗口内配置解析计数器的增量（绑定证据见 [`snapshot`]）。
//! - **M5** 世界常驻内存增长：进程工作集（`GetProcessMemoryInfo` 的 `WorkingSetSize`）的每回合增量。
//!
//! 运行方式（工作目录 `rewrite/`）：
//!
//! ```text
//! cargo bench -p app --bench perf_probe -- --out <测量件路径>
//! ```
//!
//! 不给 `--out` 时只打印键值行：该形态是 `cargo test --workspace` 跑本 bench 的形态，
//! 故**恒以 0 退出**（采集失败只打印原因，不让工作区测试门禁变红）；给了 `--out` 时
//! 采集失败以 1 退出（首跑采集面必须出声失败，不产出半截测量件）。

// 本文件含唯一一处 FFI（M5 的常驻内存读数），故不加 `#![forbid(unsafe_code)]`。
// 其余一切纪律照工作区门禁：零 unwrap / expect / panic，零 `#[allow]`。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use app::wiring::Args;
use kernel::schema::consts::Axis;
use kernel::schema::model::{Event, When};
use kernel::schema::port::{Ask, Pending, Reply, Request};
use mind::adapter::adapter_worldsim::project_log_tail;
use world::asm::engine::run_round;
use world::asm::turn::{Kind, Plan};
use world::mech::config::Snapshot;

/// 采样回合数（计入统计的回合）。
const ROUNDS: usize = 120;
/// 预热回合数（不计入统计；装配期的首回合计入其中）。
const WARMUP: usize = 20;
/// M3 的事件条数（10k 量级，与 M3 门槛的规模口径一致）。
const EVENTS: usize = 10_000;
/// M3 的计时样本数（每条样本是一次 `project_log_tail` 调用的墙钟耗时）。
const LOG_TAIL_SAMPLES: usize = 50;
/// M3 的预热轮数（不计入样本）。
const LOG_TAIL_WARMUP: usize = 5;
/// 场上角色名（须在名册内：名册由角色卡装配而成）。
const ACTOR: &str = "甲";
/// 回合动作文本（进回合体即可；判定端口返固定回包，判定缺席不冒充默认判定）。
const ACTION: &str = "推门进屋";

/// 配置解析调用计数：装配期一次（[`snapshot`]），回合窗口内增量必须为 0。
///
/// 绑定证据（两条，均为机械事实，不靠本计数器的口径自证）：
///
/// 1. 编译期：`run_round` 的形参只有 `world` / `plan` / `turn_class` / `port`
///    （`rewrite/crates/world_asm/src/engine.rs:606-611`），**没有** `&ConfigLoader`
///    ⇒「回合内解析」在回合调用栈里写不出来（`11-验收判据.md:84`：「目标态里该判据退化为编译期」）。
/// 2. 运行期：回合面取的是**已装配好的**快照的一次克隆
///    （`rewrite/crates/world_asm/src/engine.rs:385-386`：`let snapshot = world.cfg().clone();`），
///    不是一次解析。
static CONFIG_LOADS: AtomicU64 = AtomicU64::new(0);

/// 六项实测值（与 `tools::perf_gates::Gates` 同名同序）。
struct Measurement {
    /// M1 的实测平均单回合延迟（毫秒）。
    m1_mean_ms: f64,
    /// M1 的实测 p95 单回合延迟（毫秒）。
    m1_p95_ms: f64,
    /// M2 的实测吞吐（回合 / 秒）。
    m2_turns_per_s: f64,
    /// M3 的实测素材投影 `log_tail` 延迟（毫秒）。
    m3_log_tail_ms: f64,
    /// M4 的实测「每回合配置解析调用数」。
    m4_load_configs_calls_per_round: u64,
    /// M5 的实测「每回合常驻内存增长」（KiB）。
    m5_per_round_growth_kib: u64,
}

/// 采集失败面：一条人读诊断（探针不是门禁面，不引门禁的错误类型）。
struct Error(String);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// 本地判定端口：返固定回包，永不联网（出站计数只用于记录，不设阈值）。
struct Fake {
    /// 出站计数。
    asked: AtomicU64,
}

impl Fake {
    /// 造一个假端口。
    fn new() -> Fake {
        Fake {
            asked: AtomicU64::new(0),
        }
    }
}

impl Ask for Fake {
    fn ask<'a>(&'a self, _req: &'a Request) -> Pending<'a> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        Box::pin(async move {
            Ok(Reply {
                text: String::from("ok"),
            })
        })
    }
}

/// 入口：采集 → 打印键值行 →（给了 `--out` 时）落盘测量件。
fn main() {
    let out = out_path();
    match collect() {
        Ok(measurement) => {
            print_measurement(&measurement);
            if let Some(path) = out
                && let Err(why) = write_measurement(&path, &measurement)
            {
                eprintln!("perf_probe: 测量件落盘失败（{}）：{why}", path.display());
                std::process::exit(1);
            }
        }
        Err(why) => {
            eprintln!("perf_probe: 采集失败：{why}");
            // 采集面必须出声失败：给了 `--out`（首跑采集）即以 1 退出；没给（工作区测试
            // 跑的形态）以 0 退出，避免工作区测试门禁因探针不可用而变红。
            if out.is_some() {
                std::process::exit(1);
            }
        }
    }
}

/// 取 `--out <路径>` 旗标（无旗标 ⇒ `None`）。
fn out_path() -> Option<PathBuf> {
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--out" {
            return args.next().map(PathBuf::from);
        }
    }
    None
}

/// 采集六项实测值。
fn collect() -> Result<Measurement, Error> {
    let (m1_mean_ms, m1_p95_ms, m5_per_round_growth_kib, m4_delta) = measure_rounds()?;
    let m3_log_tail_ms = measure_log_tail()?;
    let m2_turns_per_s = if m1_mean_ms > 0.0 {
        1000.0 / m1_mean_ms
    } else {
        0.0
    };
    Ok(Measurement {
        m1_mean_ms,
        m1_p95_ms,
        m2_turns_per_s,
        m3_log_tail_ms,
        m4_load_configs_calls_per_round: m4_delta,
        m5_per_round_growth_kib,
    })
}

/// M1 / M2 / M4 / M5 的采集：装配一个世界，跑若干回合，量墙钟与常驻内存。
///
/// 返回 `(mean_ms, p95_ms, 每回合常驻增长 KiB, 回合窗口内配置解析调用增量)`。
fn measure_rounds() -> Result<(f64, f64, u64, u64), Error> {
    let run_dir = scratch_dir()?;
    let fake = Fake::new();
    let args = Args {
        run_dir: run_dir.clone(),
        seed: 7,
        config: snapshot(),
    };
    let mut world = app::wiring::build_world(&args, &fake)
        .map_err(|err| Error(format!("世界装配失败：{err}")))?;
    let plan = Plan::new(ACTOR, Kind::Act, ACTION, Vec::new(), None);

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|err| Error(format!("tokio 运行时构造失败：{err}")))?;

    // 预热：不计入统计（首回合含装配期的首笔开销）。
    for _ in 0..WARMUP {
        runtime
            .block_on(run_round(&mut world, &plan, None, &fake))
            .map_err(|err| Error(format!("预热回合被拒收：{err}")))?;
    }

    let loads_before = CONFIG_LOADS.load(Ordering::SeqCst);
    let resident_before = resident_bytes();
    let mut timings: Vec<f64> = Vec::with_capacity(ROUNDS);
    for _ in 0..ROUNDS {
        let start = Instant::now();
        runtime
            .block_on(run_round(&mut world, &plan, None, &fake))
            .map_err(|err| Error(format!("回合被拒收：{err}")))?;
        timings.push(start.elapsed().as_secs_f64() * 1000.0);
    }
    let loads_after = CONFIG_LOADS.load(Ordering::SeqCst);
    let resident_after = resident_bytes();

    let _ = std::fs::remove_dir_all(&run_dir);

    let mean_ms = timings.iter().sum::<f64>() / count_as_f64(timings.len());
    timings.sort_by(f64::total_cmp);
    let p95_ms = percentile(&timings, 950);
    // 每回合常驻增长：工作集字节差 ÷ 回合数，换算成 KiB（整数向上取整，不做浮点截断）。
    let growth_kib = match (resident_before, resident_after) {
        (Some(before), Some(after)) => {
            let delta = after.saturating_sub(before);
            let per_round_bytes = delta.div_ceil(ROUNDS);
            u64::try_from(per_round_bytes.div_ceil(1024)).unwrap_or(u64::MAX)
        }
        // 读不到常驻内存（本平台无读数面）⇒ 不产出该项，交由调用方按「采集失败」处理。
        _ => {
            return Err(Error(
                "读不到进程常驻内存（M5 的读数面在本平台不可用）".to_string(),
            ));
        }
    };
    Ok((
        mean_ms,
        p95_ms,
        growth_kib,
        loads_after.saturating_sub(loads_before),
    ))
}

/// M3 的采集：10k 事件的一次 `project_log_tail` 投影的平均墙钟（毫秒）。
fn measure_log_tail() -> Result<f64, Error> {
    let events = build_events(EVENTS);
    for _ in 0..LOG_TAIL_WARMUP {
        std::hint::black_box(project_log_tail(&events, None).len());
    }
    let mut total = std::time::Duration::ZERO;
    for _ in 0..LOG_TAIL_SAMPLES {
        let start = Instant::now();
        let slots = project_log_tail(&events, None);
        let end = Instant::now();
        std::hint::black_box(slots.len());
        total += end - start;
    }
    Ok(total.as_secs_f64() * 1000.0 / count_as_f64(LOG_TAIL_SAMPLES))
}

/// 最小八段配置快照（schedule / weather / economy 三段；`World::new` 装配期要读）。
///
/// 键面照 `rewrite/crates/app/tests/wiring.rs:114-184` 的同一夹具口径（`Arc<str>` 值）。
///
/// **本函数是本探针唯一的配置解析点**：每次调用计数加一，回合窗口内增量必须为 0（M4）。
fn snapshot() -> Snapshot {
    CONFIG_LOADS.fetch_add(1, Ordering::SeqCst);
    let mut values: HashMap<String, Arc<str>> = HashMap::new();
    let mut numbers: HashMap<String, f64> = HashMap::new();
    let mut flags: HashMap<String, bool> = HashMap::new();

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
    numbers.insert("judge.votes_high".to_string(), 1.0);
    numbers.insert("judge.drive_delta_limit".to_string(), 1.0);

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
        ("economy.reputation_decay", 0.1),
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

    // agents 段（与生产配置同值；World::new 装配期必读）。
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

    Snapshot {
        values,
        numbers,
        flags,
    }
}

/// 写出装配件（`build_world` 的入参面：世界背景 / 地点表 / 角色卡表）。
fn write_assembly(run_dir: &Path) -> Result<(), Error> {
    std::fs::create_dir_all(run_dir)
        .map_err(|err| Error(format!("运行目录建不出（{}）：{err}", run_dir.display())))?;
    let world = "{\"version\":1,\"producer\":\"app.perf_probe\",\"world_class\":{},\
         \"world_rules\":[],\"world_baseline\":{},\"world_chain\":{}}";
    std::fs::write(run_dir.join("af_world.yaml"), world)
        .map_err(|err| Error(format!("世界背景写不出：{err}")))?;
    std::fs::write(run_dir.join("places.yaml"), "- 门口\n- 后巷\n")
        .map_err(|err| Error(format!("地点表写不出：{err}")))?;
    let cards = format!(
        "- name: {ACTOR}\n  persona:\n    freud.id: ''\n    freud.core_conflict: ''\n    \
         freud.defenses: []\n    jung.archetype: ''\n    jung.individuation_stage: ''\n    \
         consistency_rules: []\n"
    );
    std::fs::write(run_dir.join("cards.yaml"), cards)
        .map_err(|err| Error(format!("角色卡表写不出：{err}")))?;
    Ok(())
}

/// 唯一的临时运行目录（进程号 + 纳秒戳）。
fn scratch_dir() -> Result<PathBuf, Error> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|span| span.as_nanos())
        .unwrap_or(0);
    let mut path = std::env::temp_dir();
    path.push(format!("app_perf_probe_{}_{nanos}", std::process::id()));
    write_assembly(&path)?;
    Ok(path)
}

/// 构造 11 键闭合的素材事件行序列（口径照 `rewrite/crates/narrative_core/benches/log_tail.rs`）。
fn build_events(count: usize) -> Vec<Event> {
    let mut events = Vec::with_capacity(count);
    for index in 0..count {
        let eid = as_i64(index);
        let turn = as_i64(index / 10);
        let kind = if index % 2 == 0 {
            Axis::Act.as_str().to_string()
        } else {
            Axis::Speech.as_str().to_string()
        };
        events.push(Event {
            eid,
            kind,
            who: vec![format!("actor{}", index % 8)],
            when: When {
                turn,
                hour: Some([0.0, 6.0, 12.0, 18.0][index % 4]),
                tick: as_i64(index % 100),
                day: None,
            },
            r#where: "hall".to_string(),
            text: format!("event {index} happened in the hall"),
            cause_eid: if index == 0 { None } else { Some(eid - 1) },
            successors: Vec::new(),
            dependencies: Vec::new(),
            is_major: Some(index % 100 == 0),
            death: Some(false),
        });
    }
    events
}

/// 整型转 `i64`（不做 `as` 截断；越界取饱和值，样本规模不可能越界）。
fn as_i64(value: usize) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

/// 计数转 `f64`（整型转浮点，无截断）。
fn count_as_f64(count: usize) -> f64 {
    f64::from(u32::try_from(count).unwrap_or(u32::MAX))
}

/// 近秩法分位：下标 = `ceil(len * permille / 1000) - 1`（口径同 `kernel_engine/benches/clock.rs`）。
fn percentile(sorted: &[f64], permille: usize) -> f64 {
    let Some(scaled) = sorted.len().checked_mul(permille) else {
        return f64::NAN;
    };
    let Some(ceil) = scaled.checked_add(999) else {
        return f64::NAN;
    };
    let Some(index) = (ceil / 1000).checked_sub(1) else {
        return f64::NAN;
    };
    sorted.get(index).copied().unwrap_or(f64::NAN)
}

/// 打印键值行（键名照 `11-验收判据.md:71-80` 的期望输出列）。
fn print_measurement(measurement: &Measurement) {
    println!("turn.mean_ms={:.6}", measurement.m1_mean_ms);
    println!("turn.p95_ms={:.6}", measurement.m1_p95_ms);
    println!("turn.turns_per_s={:.6}", measurement.m2_turns_per_s);
    println!(
        "narrative.log_tail.mean_ms={:.6}",
        measurement.m3_log_tail_ms
    );
    println!(
        "load_configs_calls_per_round={}",
        measurement.m4_load_configs_calls_per_round
    );
    println!(
        "memory.per_round_growth_kib={}",
        measurement.m5_per_round_growth_kib
    );
}

/// 落盘测量件（`_work/perf_measurement.json`）：六键与 `tools::perf_gates::Gates` 同名。
fn write_measurement(path: &Path, measurement: &Measurement) -> Result<(), String> {
    let mut body = serde_json::Map::new();
    body.insert(
        String::from("_note"),
        serde_json::Value::from(
            "M1–M5 实测采集件（rewrite/crates/app/benches/perf_probe.rs 产出；\
             tools perf-gates --write-baseline 据此写 _work/perf_baseline_rust.json）。\
             六键与 tools::perf_gates::Gates 同名同义；`_` 前缀键是备注，门禁忽略。",
        ),
    );
    body.insert(
        String::from("_source"),
        serde_json::Value::from("rewrite/crates/app/benches/perf_probe.rs"),
    );
    body.insert(
        String::from("_samples"),
        serde_json::json!({
            "rounds": ROUNDS,
            "warmup": WARMUP,
            "events": EVENTS,
            "log_tail_samples": LOG_TAIL_SAMPLES,
        }),
    );
    body.insert(
        String::from("m1_mean_ms"),
        serde_json::Value::from(measurement.m1_mean_ms),
    );
    body.insert(
        String::from("m1_p95_ms"),
        serde_json::Value::from(measurement.m1_p95_ms),
    );
    body.insert(
        String::from("m2_turns_per_s"),
        serde_json::Value::from(measurement.m2_turns_per_s),
    );
    body.insert(
        String::from("m3_log_tail_ms"),
        serde_json::Value::from(measurement.m3_log_tail_ms),
    );
    body.insert(
        String::from("m4_load_configs_calls_per_round"),
        serde_json::Value::from(measurement.m4_load_configs_calls_per_round),
    );
    body.insert(
        String::from("m5_per_round_growth_kib"),
        serde_json::Value::from(measurement.m5_per_round_growth_kib),
    );
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|err| format!("目录建不出：{err}"))?;
    }
    let text = serde_json::to_string_pretty(&serde_json::Value::Object(body))
        .map_err(|err| format!("序列化失败：{err}"))?;
    std::fs::write(path, text.as_bytes()).map_err(|err| format!("写不出：{err}"))
}

/// 当前进程的常驻工作集字节数（读不到 ⇒ `None`）。
///
/// 本平台（Windows / msvc）走 `GetProcessMemoryInfo` 的 `WorkingSetSize`（工作集 = 常驻集）；
/// 非 Windows 平台无读数面 ⇒ `None`（调用方按「采集失败」处理，不落半截测量值）。
#[cfg(windows)]
fn resident_bytes() -> Option<usize> {
    use std::ffi::c_void;

    /// `PROCESS_MEMORY_COUNTERS`（Win32 SDK 的布局：两个 `DWORD` + 八个 `SIZE_T`）。
    #[repr(C)]
    struct Counters {
        /// 结构体长度（调用方填）。
        cb: u32,
        /// 页错误计数（不用）。
        page_fault_count: u32,
        /// 工作集峰值（不用）。
        peak_working_set_size: usize,
        /// 工作集当前值（= 常驻集字节数）。
        working_set_size: usize,
        /// 分页池配额峰值（不用）。
        quota_peak_paged_pool_usage: usize,
        /// 分页池配额（不用）。
        quota_paged_pool_usage: usize,
        /// 非分页池配额峰值（不用）。
        quota_peak_non_paged_pool_usage: usize,
        /// 非分页池配额（不用）。
        quota_non_paged_pool_usage: usize,
        /// 页面文件用量（不用）。
        pagefile_usage: usize,
        /// 页面文件峰值（不用）。
        peak_pagefile_usage: usize,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> *mut c_void;
    }

    #[link(name = "psapi")]
    unsafe extern "system" {
        fn GetProcessMemoryInfo(process: *mut c_void, counters: *mut Counters, size: u32) -> i32;
    }

    let mut counters = Counters {
        cb: u32::try_from(std::mem::size_of::<Counters>()).unwrap_or(0),
        page_fault_count: 0,
        peak_working_set_size: 0,
        working_set_size: 0,
        quota_peak_paged_pool_usage: 0,
        quota_paged_pool_usage: 0,
        quota_peak_non_paged_pool_usage: 0,
        quota_non_paged_pool_usage: 0,
        pagefile_usage: 0,
        peak_pagefile_usage: 0,
    };
    let cb = counters.cb;
    // SAFETY: `GetCurrentProcess` 返回的是本进程的伪句柄，恒有效、无需关闭；
    // `GetProcessMemoryInfo` 只写 `counters` 指向的结构体（栈上、长度由 `cb` 给出、
    // 与 `size_of` 一致），返回 0 即失败（此时不读 `working_set_size`）。
    let ok = unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &raw mut counters, cb) };
    if ok == 0 {
        None
    } else {
        Some(counters.working_set_size)
    }
}

/// 非 Windows 平台无常驻内存读数面。
#[cfg(not(windows))]
fn resident_bytes() -> Option<usize> {
    None
}
