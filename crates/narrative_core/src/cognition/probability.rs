//! `narrative_core::cognition::probability` —— 行动概率查询表。
//!
//! 零词表：本件不维护任何「行动名 / 判定串」清单，行动与判定串都是自由字符串。
//! 无失败面：`n == 0` 是「无匹配或数据不足」的正常返回，不是错误（spec:244）。

use std::collections::{BTreeMap, VecDeque};

use kernel_schema::tuning::{NARRATIVE_CORE_PROBABILITY_DECIMALS, TAIL_CAP, TOP_N};

// 尾缓存容量（参照实现 `_rows_cached(last_n=20000)` 的口径，依据 spec:218 +
// `storygen/cognition/ledger.py:203-224`）与结果条数上限（按行动计数排序后取前 5，
// 本件只 `use`，不另写字面。

/// 样本池闭集：行为轨迹池与判定串池两档，`match` 穷尽。
///
/// 依据 spec:205、spec:231（两变体闭集；全仓唯一定义点在本模块）。
///
/// 闭集声明方式：按规格公开面**手写** `enum`（规格只给两个变体，没有 `ALL` / `WIRE` /
/// `as_str` 词面），不用 `kernel_schema::wire_closed_set!` 展开——该宏会额外产出
/// `ALL` / `WIRE` / `as_str` / `TryFrom<&str>` 四个公开项，超出规格公开面
/// （`02-crate与目标文件.md:15` 不许发明规格没有的公开接口；
/// `_plan/narrative_core-plan.json` notes 第 5 条同一裁决）。
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Pool {
    /// 行为轨迹池：情境 + 行动（参照实现的 `kind=behavior` 池）。
    Behavior,
    /// 判定串池：纯判定字符串（参照实现的旧 `verdict` 池）。
    Verdict,
}

/// 一条样本行：行为轨迹行或判定串行。
///
/// 依据 spec:221-230（字段面与参照实现的记录面一致：`kind` / `agent` / `sit` / `act` / `v`）。
///
/// 可见性：`pub`（spec:222），并由 `ledger` 的读出面 `&[Row]` 借出——故本模块对外可达，
/// 消费方以 `narrative_core::cognition::probability::Row` 命名它（不额外加进
/// `cognition` 的 8 名 `pub use` 白名单，spec:302）。
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Row {
    /// 所属样本池。
    pub pool: Pool,
    /// 角色名（行为轨迹行填；判定串行为空）。
    pub agent: String,
    /// 情境摘要（行为轨迹行填；判定串行为空）。
    pub situation: String,
    /// 行动（行为轨迹行填；判定串行为空）。
    pub action: String,
    /// 判定串（判定池行填；行为轨迹行为空）。
    pub verdict: String,
}

/// 增量计数与尾缓存：查询表的两段数据。
#[derive(Clone, Debug, Default)]
pub struct Stats {
    /// 增量计数：`(池, 行动或判定串)` → 次数。
    counts: BTreeMap<(Pool, String), u32>,
    /// 尾缓存：最近的样本行，供关键词 / 防御 / 情境 / 角色过滤使用。
    tail: VecDeque<Row>,
}

/// 行动概率查询表：增量计数与尾缓存的等价物。
///
/// 依据 spec:203（`pub struct Table { /* 增量计数与尾缓存的等价物 */ }`）。
///
/// 写面只有 `Table::record`（`pub(crate)`，由台账侧的追加路径调用，spec:261）；
/// 查询面是自由函数 [`query_action_probability`] / [`tally`]。
#[derive(Clone, Debug, Default)]
pub struct Table {
    /// 两段数据（增量计数 + 尾缓存）。
    stats: Stats,
}

/// 单个行动的概率百分比（保留一位小数）。
///
/// 依据 spec:206（`pub struct Pct { pub action: String, pub pct: f64 }`）。
#[derive(Clone, PartialEq, Debug)]
pub struct Pct {
    /// 行动名（判定池里是判定串）。
    pub action: String,
    /// 百分比，保留一位小数。
    pub pct: f64,
}

/// 行动概率查询结果。
///
/// 依据 spec:207-211（`pub struct Query { pub n, pub pool, pub actions }`）。
#[derive(Clone, PartialEq, Debug)]
pub struct Query {
    /// 样本量：参与统计的样本行数；`0` 表示无匹配或数据不足（正常返回，不是错误）。
    pub n: usize,
    /// 实际消费的样本池。
    pub pool: Pool,
    /// 行动分布：按计数降序、同数按名称升序，最多五条。
    pub actions: Vec<Pct>,
}

impl Table {
    /// 记一条样本行：增量计数 + 尾缓存。
    ///
    /// 写面只在台账侧（`crate::cognition::ledger::Ledger::record`）调用，查询面只读
    /// （spec:265「只暴露表，不暴露第二份计数」）。
    pub(crate) fn record(&mut self, row: &Row) {
        if let Some(key) = key_of(row, row.pool) {
            let counter = self.stats.counts.entry((row.pool, key)).or_insert(0);
            *counter = counter.saturating_add(1);
        }
        self.stats.tail.push_back(row.clone());
        while self.stats.tail.len() > TAIL_CAP {
            self.stats.tail.pop_front();
        }
    }
}

/// 计数键：行为池取行动，判定池取判定串；空串不计数（参照实现跳过无行动 / 无判定的行）。
fn key_of(row: &Row, pool: Pool) -> Option<String> {
    let key = match pool {
        Pool::Behavior => &row.action,
        Pool::Verdict => &row.verdict,
    };
    if key.is_empty() {
        None
    } else {
        Some(key.clone())
    }
}

/// 百分比保留一位小数（`u32 → f64` 用 `f64::from`，不做 `as` 转换）。
fn pct_of(count: u32, total: u32) -> f64 {
    let raw = 100.0 * f64::from(count) / f64::from(total);
    (raw * NARRATIVE_CORE_PROBABILITY_DECIMALS).round() / NARRATIVE_CORE_PROBABILITY_DECIMALS
}

/// 汇总计数：按计数降序、同数按名称升序，取前 [`TOP_N`] 条。
///
/// `total` 只为百分比分母（`u32` → `f64` 用 `f64::from`）；`n` 是参与统计的样本行数，
/// 逐行累加成 `usize`，不做跨宽度的数值转换。
fn summarize(entries: Vec<(String, u32)>, total: u32, n: usize, pool: Pool) -> Query {
    if total == 0 || n == 0 {
        return Query {
            n: 0,
            pool,
            actions: Vec::new(),
        };
    }
    let mut ranked = entries;
    ranked.sort_by(|left, right| right.1.cmp(&left.1).then_with(|| left.0.cmp(&right.0)));
    let actions = ranked
        .into_iter()
        .take(TOP_N)
        .map(|(action, count)| Pct {
            action,
            pct: pct_of(count, total),
        })
        .collect();
    Query { n, pool, actions }
}

/// 增量计数的聚合：不扫尾缓存，不受尾缓存截断影响。
fn aggregate(stats: &Stats, pool: Pool) -> Query {
    let mut total: u32 = 0;
    let mut n: usize = 0;
    let mut entries: Vec<(String, u32)> = Vec::new();
    for ((entry_pool, name), count) in &stats.counts {
        if *entry_pool != pool || name.is_empty() {
            continue;
        }
        total = total.saturating_add(*count);
        n = n.saturating_add(usize::try_from(*count).unwrap_or(usize::MAX));
        entries.push((name.clone(), *count));
    }
    summarize(entries, total, n, pool)
}

/// 单行命中：情境或行动任一字段包含该串（参照实现的 `sit + act` 检索面）。
fn hit(row: &Row, needle: &str) -> bool {
    row.situation.contains(needle) || row.action.contains(needle)
}

/// 行为池过滤：逐维度收窄，某维度过滤后为空则回退到该维度过滤前的样本集。
fn filter_behavior<'a>(
    rows: &[&'a Row],
    keywords: &[&str],
    defenses: &[&str],
    situation_type: &str,
    agent: &str,
) -> Vec<&'a Row> {
    let mut pool: Vec<&'a Row> = rows.to_vec();
    if !agent.is_empty() {
        let mine: Vec<&'a Row> = pool
            .iter()
            .copied()
            .filter(|row| row.agent == agent)
            .collect();
        if !mine.is_empty() {
            pool = mine;
        }
    }
    if !situation_type.is_empty() {
        let matched: Vec<&'a Row> = pool
            .iter()
            .copied()
            .filter(|row| hit(row, situation_type))
            .collect();
        if !matched.is_empty() {
            pool = matched;
        }
    }
    if !keywords.is_empty() {
        let matched: Vec<&'a Row> = pool
            .iter()
            .copied()
            .filter(|row| keywords.iter().any(|keyword| hit(row, keyword)))
            .collect();
        if !matched.is_empty() {
            pool = matched;
        }
    }
    if !defenses.is_empty() {
        let matched: Vec<&'a Row> = pool
            .iter()
            .copied()
            .filter(|row| defenses.iter().any(|defense| hit(row, defense)))
            .collect();
        if !matched.is_empty() {
            pool = matched;
        }
    }
    pool
}

/// 统计一个样本池：按行动计数排序后取前五条，百分比保留一位小数。
///
/// 依据 spec:243（统计职责归本件；对照参照实现 `storygen/cognition/ledger.py:284-296`）。
///
/// 计数键随池而定：行为池计行动，判定池计判定串（参照实现的 `_tally` 计 `act`，
/// 判定池路径计 `v`）；计数键为空的样本行不参与统计。
pub fn tally(pool: &[Row], pool_name: Pool) -> Query {
    tally_iter(pool.iter(), pool_name)
}

/// 借出的样本行上的同一统计（查询面扫尾缓存时用，避免为传参克隆样本行）。
fn tally_iter<'a>(rows: impl Iterator<Item = &'a Row>, pool_name: Pool) -> Query {
    let mut counts: BTreeMap<String, u32> = BTreeMap::new();
    let mut total: u32 = 0;
    let mut n: usize = 0;
    for row in rows {
        let Some(key) = key_of(row, pool_name) else {
            continue;
        };
        let counter = counts.entry(key).or_insert(0);
        *counter = counter.saturating_add(1);
        total = total.saturating_add(1);
        n = n.saturating_add(1);
    }
    let entries = counts.into_iter().collect::<Vec<_>>();
    summarize(entries, total, n, pool_name)
}

/// 查询行动概率分布。
///
/// 语义（依据 spec:242，对照参照实现 `storygen/cognition/ledger.py:221-283`）：优先消费行为池
/// （情境 + 行动），无行为样本时回退判定串池（纯判定串）；无匹配或数据不足返回
/// `Query { n: 0, .. }`（`n == 0` 是正常返回，不是错误）。
///
/// 无任何过滤维度时走增量计数的聚合（不受尾缓存截断影响）；有过滤维度时扫尾缓存
/// （参照实现同样用尾缓存做过滤）。
pub fn query_action_probability(
    table: &Table,
    need_keywords: &[&str],
    defenses: &[&str],
    situation_type: &str,
    agent: &str,
) -> Query {
    let keywords: Vec<&str> = need_keywords
        .iter()
        .copied()
        .filter(|keyword| !keyword.trim().is_empty())
        .collect();
    let defense_terms: Vec<&str> = defenses
        .iter()
        .copied()
        .filter(|defense| !defense.trim().is_empty())
        .collect();
    let situation_type = situation_type.trim();
    let agent = agent.trim();
    let unfiltered = keywords.is_empty()
        && defense_terms.is_empty()
        && situation_type.is_empty()
        && agent.is_empty();

    let behavior: Vec<&Row> = table
        .stats
        .tail
        .iter()
        .filter(|row| row.pool == Pool::Behavior && !row.action.is_empty())
        .collect();

    if !behavior.is_empty() {
        if unfiltered {
            return aggregate(&table.stats, Pool::Behavior);
        }
        let filtered = filter_behavior(&behavior, &keywords, &defense_terms, situation_type, agent);
        return tally_iter(filtered.into_iter(), Pool::Behavior);
    }

    let verdict: Vec<&Row> = table
        .stats
        .tail
        .iter()
        .filter(|row| row.pool == Pool::Verdict && !row.verdict.is_empty())
        .collect();
    if verdict.is_empty() {
        return Query {
            n: 0,
            pool: Pool::Behavior,
            actions: Vec::new(),
        };
    }
    let mut relevant = verdict;
    if !situation_type.is_empty() {
        let matched: Vec<&Row> = relevant
            .iter()
            .copied()
            .filter(|row| row.situation.contains(situation_type))
            .collect();
        if !matched.is_empty() {
            relevant = matched;
        }
    }
    tally_iter(relevant.into_iter(), Pool::Verdict)
}
