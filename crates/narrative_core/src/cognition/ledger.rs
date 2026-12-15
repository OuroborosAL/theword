//! `narrative_core::cognition::ledger` —— 判定台账：追加与读。
//!
//! 台账类型名落 `Ledger`（spec §1.6 D3：`02-crate与目标文件.md:548` 的 §5.4 登记行是本
//! crate 的文件级权威）；decon 侧的 `Ledger`（`09-能力-小说与解构链.md:761`）是同名异物，
//! 与本类型不是同一个类型。
//!
//! 只暴露 `probabilities()` 一张表：第二份计数不对外（spec:265）。

use crate::cognition::probability::{Pool, Row, Table};

/// 判定台账：样本行的追加与读；计数表与追加路径同源。
///
/// 依据 spec:251-259（`pub struct Ledger { rows: Vec<Row>, table: Table }`）。
#[derive(Clone, Debug, Default)]
pub struct Ledger {
    /// 追加的样本行（读写面的顺序即追加顺序）。
    rows: Vec<Row>,
    /// 与追加路径同源的计数表。
    table: Table,
}

impl Ledger {
    /// 追加一条样本行，并把该行计入计数表。
    ///
    /// 依据 spec:261（「追加一条后 `probabilities()` 立即反映」）：
    /// 行先进 `rows`，同一行随即进 `table`，两份数据不在别处再算一遍。
    pub fn record(&mut self, row: Row) {
        self.table.record(&row);
        self.rows.push(row);
    }

    /// 行为轨迹入账（`Pool::Behavior`：情境 + 行动）。
    ///
    /// 依据 spec:262；对照参照实现 `storygen/cognition/ledger.py:83-108` 的
    /// `record_behavior`（本件只保留行为概率表消费的五个字段，判定串留空）。
    pub fn record_behavior(&mut self, agent: &str, situation: &str, action: &str) {
        self.record(Row {
            pool: Pool::Behavior,
            agent: agent.to_owned(),
            situation: situation.to_owned(),
            action: action.to_owned(),
            verdict: String::new(),
        });
    }

    /// 判定串入账（`Pool::Verdict`：纯判定串）。
    ///
    /// 依据 spec:263；对照参照实现 `storygen/cognition/ledger.py:96-104` 的判定池记录面。
    pub fn record_verdict(&mut self, verdict: &str) {
        self.record(Row {
            pool: Pool::Verdict,
            agent: String::new(),
            situation: String::new(),
            action: String::new(),
            verdict: verdict.to_owned(),
        });
    }

    /// 读出面：已追加的样本行（借出切片，不复制）。
    ///
    /// 依据 spec:264（`pub fn rows(&self) -> &[Row]`）。
    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    /// 概率查询表：与追加路径同源（只暴露表，不暴露第二份计数）。
    ///
    /// 依据 spec:265（「只暴露表，不暴露第二份计数」）与 `08-能力-底座与叙事侧.md:1967`
    /// 的逐字签名 `pub fn probabilities(&self) -> &Table;`。
    pub fn probabilities(&self) -> &Table {
        &self.table
    }
}
