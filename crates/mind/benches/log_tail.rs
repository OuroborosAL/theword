//! M3 性能门 bench：素材包日志尾投影（`project_log_tail`）的墙钟基线。
//!
//! 阈值唯一数据源：`rewrite/perf/thresholds.json` 的 `m3_log_tail_ms` 键
//! （`02-crate与目标文件.md:727` 登记行）。本文件**不写第二份阈值字面、不内嵌常量
//! 默认值**：文件不存在时只输出实测 `mean_ms`（阈值目录尚未建立），文件存在但读出即
//! 校验失败（缺键 / 类型不符 / 非有限 / 为负）时**报错退出**（退出码 1），不 panic、
//! 不落回任何内嵌常量（`10-能力-画面组合根与门禁.md:742`）。
//!
//! 依赖纪律：workspace 依赖清单（`rewrite/Cargo.toml` 的 `[workspace.dependencies]`）
//! 里没有 criterion，禁自加版本号或引第三方 bench 框架；故本 bench 以
//! `harness = false` 的自定义 `main` 计时（`Cargo.toml` 的 `[[bench]]` 段声明）。
//!
//! 墙钟读点口径：`SystemTime::now()` / `Instant::now()` 的零命中约束只针对
//! `rewrite/crates/narrative_core/src/`；本文件在 `benches/` 之下，允许用
//! `std::time::Instant` 计时，`src/` 内仍是零命中。
//!
//! 输入面：直接构造 11 键闭合的素材事件行序列（`kernel::schema::model::Event`），
//! 全程零 HTTP、零 LLM——`project_log_tail` 是纯函数。

#![forbid(unsafe_code)]

use std::fmt::Write as _;
use std::num::NonZeroU32;
use std::path::Path;
use std::time::{Duration, Instant};

use kernel::schema::consts::Axis;
use kernel::schema::model::{Event, When};
use mind::adapter::adapter_worldsim::project_log_tail;

/// 事件条数（10k 量级，与 M3 门槛的规模口径一致）。
const EVENTS: usize = 10_000;
/// 每组的计时样本数（每条样本是一次 `project_log_tail` 调用的墙钟耗时）。
const SAMPLES: usize = 50;
/// 预热轮数（不计入样本）。
const WARMUP: usize = 5;
/// 截断组保留的回合数（`per_turn` 取值；`Some(0)` 不可构造）。
const PER_TURN: u32 = 6;
/// 场上说话人数（同一说话人共享一份分配 ⇒ 投影侧的 `Arc::ptr_eq` 成立）。
const SPEAKERS: usize = 8;
/// 日内小时数的取值表（取样用；避免在热路径里做浮点转换）。
const HOURS: [f64; 4] = [0.0, 6.0, 12.0, 18.0];
/// 阈值文件相对本 crate 根的路径（`rewrite/perf/thresholds.json`）。
const THRESHOLD_REL: &str = "../../perf/thresholds.json";
/// 阈值键名（`m3_log_tail_ms`；阈值文件的键面固定九项，见 `02-crate与目标文件.md:727`）。
const THRESHOLD_KEY: &str = "m3_log_tail_ms";

fn main() {
    let events = build_events(EVENTS);

    // 负载 A：`per_turn = None`——全量投影（不截断），是 M3 门禁的规范口径。
    let full_mean_ms = measure(&events, None);
    // 负载 B：`per_turn = Some(n)`——按回合截断的尾投影。
    let truncated_mean_ms = measure(&events, NonZeroU32::new(PER_TURN));

    // 阈值读出即校验：文件不存在 → 只输出实测值；读出即校验失败 → 报错退出。
    let threshold = match read_threshold() {
        Ok(None) => {
            eprintln!("log_tail bench: 阈值文件不存在（{THRESHOLD_REL}），仅输出实测 mean_ms");
            None
        }
        Ok(Some(threshold_ms)) => Some(threshold_ms),
        Err(why) => {
            eprintln!("log_tail bench: 阈值校验失败：{why}");
            std::process::exit(1);
        }
    };

    let mut out = String::with_capacity(256);
    let _ = writeln!(out, "narrative.log_tail.mean_ms={full_mean_ms:.4}");
    let _ = writeln!(
        out,
        "narrative.log_tail.truncated.mean_ms={truncated_mean_ms:.4}"
    );
    let _ = writeln!(out, "narrative.log_tail.events={EVENTS}");
    let _ = writeln!(out, "narrative.log_tail.per_turn={PER_TURN}");
    let _ = writeln!(out, "narrative.log_tail.samples={SAMPLES}");

    let mut passed = true;
    if let Some(threshold_ms) = threshold {
        let _ = writeln!(out, "narrative.log_tail.threshold_ms={threshold_ms:.4}");
        passed = full_mean_ms <= threshold_ms;
        let verdict = if passed { "PASS" } else { "FAIL" };
        let _ = writeln!(out, "narrative.log_tail.verdict={verdict}");
    }
    print!("{out}");

    if let Some(threshold_ms) = threshold
        && !passed
    {
        eprintln!(
            "log_tail bench: M3 门禁未过：narrative.log_tail.mean_ms={full_mean_ms:.4} \
             > thresholds.{THRESHOLD_KEY}={threshold_ms:.4}"
        );
        std::process::exit(1);
    }
}

/// 跑一轮计时，返回该组的平均耗时（毫秒）。
///
/// 统计口径：每条样本是一次 `project_log_tail` 调用的墙钟耗时；`mean` 是样本均值
/// （总耗时除以样本数）。耗时换算全程浮点运算，不做整数截断。
fn measure(events: &[Event], per_turn: Option<NonZeroU32>) -> f64 {
    for _ in 0..WARMUP {
        std::hint::black_box(project_log_tail(events, per_turn).len());
    }

    let mut total = Duration::ZERO;
    for _ in 0..SAMPLES {
        let start = Instant::now();
        let slots = project_log_tail(events, per_turn);
        let end = Instant::now();
        std::hint::black_box(slots.len());
        total += end - start;
    }

    let samples = f64::from(u32::try_from(SAMPLES).unwrap_or(1));
    total.as_secs_f64() * 1000.0 / samples
}

/// 构造 11 键闭合的素材事件行序列（`eid` / `kind` / `who` / `when` / `where` /
/// `text` / `cause_eid` / `successors` / `dependencies` / `is_major` / `death`）。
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
            who: vec![format!("actor{}", index % SPEAKERS)],
            when: When {
                turn,
                hour: Some(HOURS[index % HOURS.len()]),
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

/// 把 `usize` 计数转成 `i64`（不做 `as` 截断；越界时取饱和值，样本规模不可能越界）。
fn as_i64(value: usize) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

/// 读阈值文件里的 `m3_log_tail_ms`。
///
/// 返回 `Ok(None)` 表示阈值文件不存在（阈值目录尚未建立）；返回 `Err` 表示文件存在
/// 但读出即校验失败（缺键 / 类型不符 / 非有限 / 为负）——不取默认值、不落回内嵌常量。
fn read_threshold() -> Result<Option<f64>, String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(THRESHOLD_REL);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(format!("阈值文件读取失败（{path:?}）：{err}")),
    };

    let value: serde_json::Value =
        serde_json::from_str(&text).map_err(|err| format!("阈值文件不是合法 JSON：{err}"))?;
    let obj = value
        .as_object()
        .ok_or_else(|| "阈值文件根不是对象".to_string())?;
    let raw = obj
        .get(THRESHOLD_KEY)
        .ok_or_else(|| format!("阈值文件缺键 {THRESHOLD_KEY}"))?;
    let ms = raw
        .as_f64()
        .ok_or_else(|| format!("阈值键 {THRESHOLD_KEY} 的类型不是数值"))?;
    if !ms.is_finite() {
        return Err(format!("阈值键 {THRESHOLD_KEY} 的值非有限"));
    }
    if ms < 0.0 {
        return Err(format!("阈值键 {THRESHOLD_KEY} 的值为负"));
    }
    Ok(Some(ms))
}
