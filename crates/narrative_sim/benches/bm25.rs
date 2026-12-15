//! BM25 预建索引的性能门 bench：10k 文档建索引 + 单查询两条基准。
//!
//! 阈值唯一数据源：`rewrite/perf/thresholds.json` 的 `bm25_build_10k_ms` /
//! `bm25_query_ms` 两键（`02-crate与目标文件.md:727` 登记行）。本文件**不写第二份阈值
//! 字面、不内嵌默认值**：文件不存在时只输出实测值（阈值目录尚未建立），文件存在但读出即
//! 校验失败（缺键 / 类型不符 / 非有限 / 为负）时**报错退出**（退出码 1），不 panic、不落回
//! 任何内嵌常量——与 `crates/narrative_core/benches/log_tail.rs` 同口径。
//!
//! 依赖纪律：workspace 依赖清单里没有 criterion（禁自加版本号、禁第三方 bench 框架），
//! 故用 `harness = false` 的自定义 `main` 计时（`Cargo.toml` 的 `[[bench]]` 段）。
//!
//! 零网络零 LLM：`Index::build` / `Index::search` 是纯计算，语料在本文件内就地构造。
//!
//! 墙钟读点：`Instant::now()` 只出现在本文件（`benches/` 之下），`src/` 内不读墙钟。

#![forbid(unsafe_code)]

use std::fmt::Write as _;
use std::path::Path;
use std::time::{Duration, Instant};

use kernel_schema::model::Id;
use narrative_sim::memscore::Index;

/// 建索引的文档规模（门禁口径：10k 文档）。
const DOCS: usize = 10_000;
/// 建索引的计时样本数（每次样本重建一次索引）。
const BUILD_SAMPLES: usize = 5;
/// 单查询的计时样本数。
const QUERY_SAMPLES: usize = 200;
/// 预热轮数（不计入样本）。
const WARMUP: usize = 3;
/// 每篇文档的 token 组成里 CJK 段长度（造词规模）。
const CJK_SPAN: usize = 12;
/// 每篇文档的拉丁词个数。
const LATIN_WORDS: usize = 6;
/// 阈值文件相对本 crate 根的路径（`rewrite/perf/thresholds.json`）。
const THRESHOLD_REL: &str = "../../perf/thresholds.json";
/// 阈值键：10k 文档建索引（毫秒）。
const KEY_BUILD: &str = "bm25_build_10k_ms";
/// 阈值键：单查询（毫秒）。
const KEY_QUERY: &str = "bm25_query_ms";
/// 单查询用的查询串。
///
/// 取一个**稀有词**查询（`term42` 只出现在约 600 篇文档里）：门禁测的是「索引建好之后
/// 一次查询的墙钟」，候选集有界才测得稳。全命中的病态查询由 `postings` 的候选集放大到
/// 全库，此时耗时由逐候选文档的切词主导（`Index` 的字段面按 §11.11.2 只有
/// `df` / `avgdl` / `postings` / `docs` 四项，没有逐文档词频表可复用），不属于本门禁口径。
const QUERY: &str = "term42";

fn main() {
    let docs = build_corpus(DOCS);
    let pairs: Vec<(Id, &str)> = docs
        .iter()
        .enumerate()
        .map(|(index, text)| (id_of(index), text.as_str()))
        .collect();

    let build_ms = measure_build(&pairs);
    let (query_ms, hits) = measure_query(&pairs);

    let thresholds = match read_thresholds() {
        Ok(found) => found,
        Err(why) => {
            eprintln!("bm25 bench: 阈值校验失败：{why}");
            std::process::exit(1);
        }
    };

    let mut out = String::with_capacity(256);
    let _ = writeln!(out, "narrative.bm25.build_10k_ms={build_ms:.4}");
    let _ = writeln!(out, "narrative.bm25.query_ms={query_ms:.4}");
    let _ = writeln!(out, "narrative.bm25.docs={DOCS}");
    let _ = writeln!(out, "narrative.bm25.build_samples={BUILD_SAMPLES}");
    let _ = writeln!(out, "narrative.bm25.query_samples={QUERY_SAMPLES}");
    let _ = writeln!(out, "narrative.bm25.hits={hits}");
    print!("{out}");

    let Some((build_limit, query_limit)) = thresholds else {
        eprintln!("bm25 bench: 阈值文件不存在（{THRESHOLD_REL}），仅输出实测毫秒数");
        return;
    };

    let mut failed = false;
    if build_ms > build_limit {
        eprintln!(
            "bm25 bench: {KEY_BUILD} 未过：{build_ms:.4} > thresholds.{KEY_BUILD}={build_limit:.4}"
        );
        failed = true;
    }
    if query_ms > query_limit {
        eprintln!(
            "bm25 bench: {KEY_QUERY} 未过：{query_ms:.4} > thresholds.{KEY_QUERY}={query_limit:.4}"
        );
        failed = true;
    }
    if failed {
        std::process::exit(1);
    }
}

/// 10k 文档建索引的平均耗时（毫秒）。
fn measure_build(pairs: &[(Id, &str)]) -> f64 {
    for _ in 0..WARMUP {
        std::hint::black_box(Index::build(pairs).avgdl());
    }
    let mut total = Duration::ZERO;
    for _ in 0..BUILD_SAMPLES {
        let start = Instant::now();
        let index = Index::build(pairs);
        let elapsed = start.elapsed();
        std::hint::black_box(index.avgdl());
        total += elapsed;
    }
    mean_ms(total, BUILD_SAMPLES)
}

/// 单查询的平均耗时（毫秒）与最后一次的命中数。
fn measure_query(pairs: &[(Id, &str)]) -> (f64, usize) {
    let index = Index::build(pairs);
    for _ in 0..WARMUP {
        std::hint::black_box(index.search(QUERY, 8).len());
    }
    let mut total = Duration::ZERO;
    let mut hits = 0_usize;
    for _ in 0..QUERY_SAMPLES {
        let start = Instant::now();
        let found = index.search(QUERY, 8);
        let elapsed = start.elapsed();
        std::hint::black_box(found.len());
        hits = found.len();
        total += elapsed;
    }
    (mean_ms(total, QUERY_SAMPLES), hits)
}

/// 均值（毫秒）：总耗时 / 样本数，全程浮点，不做整数截断。
fn mean_ms(total: Duration, samples: usize) -> f64 {
    let divisor = f64::from(u32::try_from(samples).unwrap_or(1));
    total.as_secs_f64() * 1000.0 / divisor
}

/// 造语料：每篇文档 = 一段 CJK + 若干拉丁词 + 回序号。
fn build_corpus(count: usize) -> Vec<String> {
    let mut docs = Vec::with_capacity(count);
    for index in 0..count {
        let mut text = String::with_capacity(CJK_SPAN * 3 + LATIN_WORDS * 8 + 16);
        // CJK 段：固定字表按序号错位，保证二元组有重叠也有区分。
        let chars: Vec<char> = "甲乙丙丁戊己庚辛壬癸子丑寅卯辰巳午未".chars().collect();
        for offset in 0..CJK_SPAN {
            let pick = (index + offset) % chars.len();
            // `chars.len()` 是 18，取模结果必在界内；`get` 失败时跳过一个字，不 panic。
            if let Some(c) = chars.get(pick) {
                text.push(*c);
            }
        }
        for word in 0..LATIN_WORDS {
            let _ = write!(text, " term{}", (index + word) % 97);
        }
        let _ = write!(text, " 第{}回合", index % 500);
        docs.push(text);
    }
    docs
}

/// 第 `index` 篇文档的 id（与 `Edge` 同一 id 空间）。
fn id_of(index: usize) -> Id {
    Id::new(i64::try_from(index).unwrap_or(i64::MAX))
}

/// 读两个阈值键。`Ok(None)` = 阈值文件不存在；`Err` = 读出即校验失败。
fn read_thresholds() -> Result<Option<(f64, f64)>, String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(THRESHOLD_REL);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(format!("阈值文件读取失败（{path:?}）：{err}")),
    };
    let value: serde_json::Value =
        serde_json::from_str(&text).map_err(|err| format!("阈值文件不是合法 JSON：{err}"))?;
    let object = value
        .as_object()
        .ok_or_else(|| "阈值文件根不是对象".to_string())?;
    let build = read_key(object, KEY_BUILD)?;
    let query = read_key(object, KEY_QUERY)?;
    Ok(Some((build, query)))
}

/// 读单个键并做「非负、有限」校验。
fn read_key(object: &serde_json::Map<String, serde_json::Value>, key: &str) -> Result<f64, String> {
    let raw = object
        .get(key)
        .ok_or_else(|| format!("阈值文件缺键 {key}"))?;
    let value = raw
        .as_f64()
        .ok_or_else(|| format!("阈值键 {key} 的类型不是数值"))?;
    if !value.is_finite() {
        return Err(format!("阈值键 {key} 的值非有限"));
    }
    if value < 0.0 {
        return Err(format!("阈值键 {key} 的值为负"));
    }
    Ok(value)
}
