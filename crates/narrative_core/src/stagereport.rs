//! 阶段记账：进程内计数、读出面与落盘门面。
//!
//! 零词表：`stage` / `category` 取**自由字符串**（记账是计数面，不是判定面），本件
//! **不维护**任何「阶段名 / 类别名」清单（§2.5 闭集唯一，`02-crate与目标文件.md:21`）。
//!
//! 错误面：只出现 L1 的 `kernel_schema::fsio::Error`；`count` / `summary` 是纯内存面，
//! 无失败面；本模块**不新立错误枚举**。

use std::collections::BTreeMap;
use std::path::Path;

use kernel_schema::fsio;
use kernel_schema::port::Sink;

/// 阶段记账的一行：一次记账的三元（阶段 / 类别 / 条数）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    /// 阶段名（自由字符串）。
    stage: String,
    /// 类别名（自由字符串）。
    category: String,
    /// 本行的条数。
    n: u32,
}

impl Event {
    /// 阶段名。
    #[must_use]
    pub fn stage(&self) -> &str {
        &self.stage
    }

    /// 类别名。
    #[must_use]
    pub fn category(&self) -> &str {
        &self.category
    }

    /// 本行的条数。
    #[must_use]
    pub fn n(&self) -> u32 {
        self.n
    }
}

/// 阶段记账的读出面：总数 + 阶段聚合 + 类别聚合。
///
/// 排序口径：阶段表与类别表都按名字升序（`BTreeMap` 迭代序），同一份计数读出的字节序
/// 逐次一致（可对拍）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    /// 总条数（过滤后的合计）。
    total: u64,
    /// 阶段 → 条数（按名字升序）。
    stages: Vec<(String, u64)>,
    /// 类别 → 条数（按名字升序）。
    categories: Vec<(String, u64)>,
}

impl Report {
    /// 总条数。
    #[must_use]
    pub fn total(&self) -> u64 {
        self.total
    }

    /// 阶段 → 条数（按名字升序）。
    #[must_use]
    pub fn stages(&self) -> &[(String, u64)] {
        &self.stages
    }

    /// 类别 → 条数（按名字升序）。
    #[must_use]
    pub fn categories(&self) -> &[(String, u64)] {
        &self.categories
    }
}

/// 阶段计数的持有者：阶段 → 类别 → 条数。
#[derive(Clone, Debug, Default)]
pub struct Counts {
    /// 阶段 → （类别 → 条数）。
    rows: BTreeMap<String, BTreeMap<String, u64>>,
}

impl Counts {
    /// 新建一份空计数。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 记一条阶段事件（进程内计数；零 I/O）。
    ///
    /// 参照实现 `storygen/stagereport.py:32`：同 `(stage, category)` 的计数**累加**
    /// （不是覆盖），记完不落盘（落盘是 [`Counts::flush`] 的职责）。
    ///
    /// `n == 0` 时不记（照参照实现的 `n <= 0` 早退；本件的 `n` 是 `u32`，故只有零这一档）。
    pub fn count(&mut self, stage: &str, category: &str, n: u32) {
        if n == 0 {
            return;
        }
        let categories = self.rows.entry(stage.to_string()).or_default();
        let slot = categories.entry(category.to_string()).or_insert(0);
        *slot = slot.saturating_add(u64::from(n));
    }

    /// 读出面：按阶段聚合的计数视图。
    ///
    /// `stages` 为 `Some` 时**只保留**列出的阶段（照参照实现 `storygen/stagereport.py:102`
    /// 的阶段过滤），`None` 时保留全部阶段。总条数、阶段表、类别表都只统计过滤后的行。
    ///
    /// 纯内存面，无失败面。
    #[must_use]
    pub fn summary(&self, stages: Option<&[&str]>) -> Report {
        let mut total = 0u64;
        let mut stage_rows: Vec<(String, u64)> = Vec::new();
        let mut category_rows: BTreeMap<String, u64> = BTreeMap::new();
        for (stage, categories) in &self.rows {
            if let Some(keep) = stages
                && !keep.contains(&stage.as_str())
            {
                continue;
            }
            let mut stage_total = 0u64;
            for (category, n) in categories {
                stage_total = stage_total.saturating_add(*n);
                let slot = category_rows.entry(category.clone()).or_insert(0);
                *slot = slot.saturating_add(*n);
            }
            total = total.saturating_add(stage_total);
            stage_rows.push((stage.clone(), stage_total));
        }
        Report {
            total,
            stages: stage_rows,
            categories: category_rows.into_iter().collect(),
        }
    }

    /// 把当前计数落到 `<path>`（写面一律经 `crate::jsonio::atomic_dump_json`）。
    ///
    /// 落盘档的形状是三个键：`total`（总条数）/ `stages`（阶段 → 条数）/ `categories`
    /// （类别 → 条数）；字节序由 L1 的 `canonical_json` 定（canonical 字节序单源）。
    ///
    /// 落盘是**快照覆写**语义（`atomic_dump_json` 是原子覆写），与参照实现
    /// `storygen/stagereport.py:40` 的「追加 + 清空」不同——清空会让第二次 `flush` 丢掉已
    /// 落盘的历史，故本件**不清空**计数（计数只增不减，`flush` 可重复调用）。跨进程聚合不
    /// 属本件职责（参照实现的 `summary(path=..)` 跨进程读账本面在本件没有对应签名）。
    pub fn flush(&self, path: &Path, sink: &mut dyn Sink) -> Result<(), fsio::Error> {
        let report = self.summary(None);
        let value = report_value(&report);
        crate::jsonio::atomic_dump_json(path, &value, sink)
    }
}

/// 读出面的落盘形状：`total` / `stages` / `categories` 三个键。
fn report_value(report: &Report) -> serde_json::Value {
    let mut stages = serde_json::Map::new();
    for (name, n) in &report.stages {
        stages.insert(name.clone(), serde_json::Value::from(*n));
    }
    let mut categories = serde_json::Map::new();
    for (name, n) in &report.categories {
        categories.insert(name.clone(), serde_json::Value::from(*n));
    }
    let mut root = serde_json::Map::new();
    root.insert("total".to_string(), serde_json::Value::from(report.total));
    root.insert("stages".to_string(), serde_json::Value::Object(stages));
    root.insert(
        "categories".to_string(),
        serde_json::Value::Object(categories),
    );
    serde_json::Value::Object(root)
}
