//! 结构化压测指标与涌现度报告（`audit/run_report.json`）。
//!
//! 职责：
//! - 逐回合记录分阶段耗时（规划 LLM、回合规则引擎、检查点、评估刷新、单回合总耗时）；
//! - 统计 LLM 规划成功/回退、VRAM 峰值（MiB）、降级计数与涌现度计数（事件/移动/交易/死亡/谣言/重大发现）；
//! - 退出时通过 `kernel::store::fsio::write_text` 原子写出 `schema_version: 1` 的 JSON 报告。

use std::path::{Path, PathBuf};

use kernel::schema::port::Ledger;
use serde::{Deserialize, Serialize};

/// 压测报告 schema 版本号。
pub const RUN_REPORT_SCHEMA_VERSION: u32 = 1;

/// 默认落盘相对路径（位于 `run_dir` 下）。
pub const RUN_REPORT_REL_PATH: &str = "audit/run_report.json";

/// LLM 请求观测流落盘相对路径（位于 `run_dir` 下）。
pub const LLM_METRICS_REL_PATH: &str = "audit/llm_metrics.jsonl";

/// 单回合分阶段耗时与关键信号样本。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TurnSample {
    /// 回合号。
    pub turn: i64,
    /// `planner::propose_action*` 耗时（毫秒）。
    pub propose_ms: f64,
    /// `world::asm::engine::run_round` 耗时（毫秒）。
    pub round_ms: f64,
    /// `world.save_checkpoint` 耗时（毫秒；跳过时为 0）。
    pub checkpoint_ms: f64,
    /// `pipeline::refresh_agent_eval` 耗时（毫秒；跳过时为 0）。
    pub eval_ms: f64,
    /// 单回合总墙钟耗时（毫秒）。
    pub total_ms: f64,
    /// 本回合规划是否命中真实 LLM 提案（`false` = 确定性回退）。
    pub llm_ok: bool,
    /// 本回合产出事件数。
    pub events: u64,
    /// 本回合是否发生跨格移动。
    pub moved: bool,
    /// 本回合是否成功执行经济交易。
    pub traded: bool,
    /// 本回合新增债务条数。
    #[serde(default)]
    pub debts_added: u64,
    /// 本回合新触发逾期债务条数。
    #[serde(default)]
    pub debts_overdue: u64,
    /// 本回合天气暴露超阈扣减次数。
    #[serde(default)]
    pub exposure_penalties: u64,
    /// 本回合新增死亡人数。
    pub deaths: u64,
    /// 本回合谣言转述次数。
    pub rumors: u64,
    /// 本回合一致性发现数（`Reflect` 步）。
    pub findings: u64,
}

/// 耗时分布摘要（毫秒）。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LatencySummary {
    /// 样本数。
    pub count: usize,
    /// 均值。
    pub mean_ms: f64,
    /// 中位数（p50）。
    pub p50_ms: f64,
    /// 95 分位（p95）。
    pub p95_ms: f64,
    /// 99 分位（p99）。
    pub p99_ms: f64,
    /// 最大值。
    pub max_ms: f64,
}

/// 涌现度累计计数。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmergenceCounters {
    /// 累计产出事件数。
    pub events: u64,
    /// 累计跨格移动次数。
    pub moves: u64,
    /// 累计成功交易次数。
    pub trades: u64,
    /// 累计新增债务条数。
    #[serde(default)]
    pub debts_added: u64,
    /// 累计新触发逾期债务条数。
    #[serde(default)]
    pub debts_overdue: u64,
    /// 累计天气暴露超阈扣减次数。
    #[serde(default)]
    pub exposure_penalties: u64,
    /// 累计新增死亡数。
    pub deaths: u64,
    /// 累计谣言转述次数。
    pub rumors: u64,
    /// 累计重大事件/一致性发现数。
    pub major_findings: u64,
}

/// LLM 传输层累计观测摘要（汇总自 `llm::transport::UsageEvent`）。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LlmMetricsSummary {
    /// 累计 LLM 请求数。
    pub requests: u64,
    /// 累计重试次数。
    pub retries: u64,
    /// 累计截断抢救成功次数。
    pub salvaged: u64,
    /// 累计流式复读熔断次数。
    pub rep_tripped: u64,
    /// 累计 prompt tokens（服务端回报）。
    pub prompt_tokens: u64,
    /// 累计 completion tokens（服务端回报）。
    pub completion_tokens: u64,
    /// 首 token 延迟（TTFT）分布（毫秒，仅流式回报）。
    pub ttft_ms: LatencySummary,
    /// 单请求总耗时分布（毫秒）。
    pub total_ms: LatencySummary,
}

/// 可落盘的运行报告载荷（`audit/run_report.json`）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RunReport {
    /// Schema 版本号（固定 [`RUN_REPORT_SCHEMA_VERSION`]）。
    pub schema_version: u32,
    /// 子命令标签（`chain` / `resume`）。
    pub command: String,
    /// 是否为严格降级模式。
    pub strict: bool,
    /// 实跑回合数。
    pub turns_completed: usize,
    /// 规划命中真实 LLM 次数。
    pub planner_llm_ok: u64,
    /// 规划回退确定性规则次数。
    pub planner_fallback: u64,
    /// 规划回退占比（`0.0..=1.0`）。
    pub planner_fallback_rate: f64,
    /// 进程级账本降级/丢弃总计数。
    pub degrade_total: u64,
    /// 显存采样峰值（MiB；无读数时为 `None`）。
    pub vram_peak_mib: Option<u64>,
    /// 守恒对账是否检测到不一致。
    pub conservation_error: bool,
    /// 规划阶段耗时分布。
    pub propose_latency: LatencySummary,
    /// 规则引擎阶段耗时分布。
    pub round_latency: LatencySummary,
    /// 检查点落盘阶段耗时分布。
    pub checkpoint_latency: LatencySummary,
    /// 评估刷新阶段耗时分布。
    pub eval_latency: LatencySummary,
    /// 单回合总耗时分布。
    pub total_latency: LatencySummary,
    /// 涌现度统计。
    pub emergence: EmergenceCounters,
    /// LLM 传输层观测汇总。
    #[serde(default)]
    pub llm: LlmMetricsSummary,
    /// 逐回合样本明细。
    pub turns: Vec<TurnSample>,
}

/// 运行期指标采集器（随 `chain` / `resume` 推进累积，收尾一次性原子落盘）。
#[derive(Clone, Debug)]
pub struct RunMetrics {
    command: String,
    strict: bool,
    samples: Vec<TurnSample>,
    planner_llm_ok: u64,
    planner_fallback: u64,
    degrade_total: u64,
    vram_peak_mib: Option<u64>,
    conservation_error: bool,
    emergence: EmergenceCounters,
    llm_requests: u64,
    llm_retries: u64,
    llm_salvaged: u64,
    llm_rep_tripped: u64,
    llm_prompt_tokens: u64,
    llm_completion_tokens: u64,
    llm_ttft_samples: Vec<f64>,
    llm_total_samples: Vec<f64>,
}

impl RunMetrics {
    /// 创建新的运行指标采集器。
    #[must_use]
    pub fn new(command: impl Into<String>, strict: bool) -> Self {
        Self {
            command: command.into(),
            strict,
            samples: Vec::new(),
            planner_llm_ok: 0,
            planner_fallback: 0,
            degrade_total: 0,
            vram_peak_mib: None,
            conservation_error: false,
            emergence: EmergenceCounters::default(),
            llm_requests: 0,
            llm_retries: 0,
            llm_salvaged: 0,
            llm_rep_tripped: 0,
            llm_prompt_tokens: 0,
            llm_completion_tokens: 0,
            llm_ttft_samples: Vec::new(),
            llm_total_samples: Vec::new(),
        }
    }

    /// 记录一批 LLM `UsageEvent` 观测样本。
    pub fn record_usage_events(&mut self, events: &[llm::transport::UsageEvent]) {
        for ev in events {
            self.llm_requests = self.llm_requests.saturating_add(1);
            self.llm_retries = self.llm_retries.saturating_add(u64::from(ev.retries));
            if ev.salvaged {
                self.llm_salvaged = self.llm_salvaged.saturating_add(1);
            }
            if ev.rep_tripped {
                self.llm_rep_tripped = self.llm_rep_tripped.saturating_add(1);
            }
            self.llm_prompt_tokens = self
                .llm_prompt_tokens
                .saturating_add(u64::from(ev.prompt_tokens));
            self.llm_completion_tokens = self
                .llm_completion_tokens
                .saturating_add(u64::from(ev.completion_tokens));
            if let Some(ttft) = ev.ttft_ms {
                self.llm_ttft_samples
                    .push(f64::from(u32::try_from(ttft).unwrap_or(u32::MAX)));
            }
            self.llm_total_samples
                .push(f64::from(u32::try_from(ev.total_ms).unwrap_or(u32::MAX)));
        }
    }

    /// 记录一次 VRAM 采样读数（仅保留峰值）。
    pub fn observe_vram_mib(&mut self, sample: Option<u64>) {
        if let Some(mib) = sample {
            self.vram_peak_mib = Some(self.vram_peak_mib.map_or(mib, |cur| cur.max(mib)));
        }
    }

    /// 累加降级/异常计数。
    pub fn record_degrade(&mut self, count: u64) {
        self.degrade_total = self.degrade_total.saturating_add(count);
    }

    /// 记录守恒对账结果。
    pub fn set_conservation_error(&mut self, has_error: bool) {
        self.conservation_error = has_error;
    }

    /// 记录一个完成回合的分阶段样本与涌现计数器。
    pub fn push_turn(&mut self, sample: TurnSample) {
        if sample.llm_ok {
            self.planner_llm_ok = self.planner_llm_ok.saturating_add(1);
        } else {
            self.planner_fallback = self.planner_fallback.saturating_add(1);
        }
        self.emergence.events = self.emergence.events.saturating_add(sample.events);
        if sample.moved {
            self.emergence.moves = self.emergence.moves.saturating_add(1);
        }
        if sample.traded {
            self.emergence.trades = self.emergence.trades.saturating_add(1);
        }
        self.emergence.debts_added = self
            .emergence
            .debts_added
            .saturating_add(sample.debts_added);
        self.emergence.debts_overdue = self
            .emergence
            .debts_overdue
            .saturating_add(sample.debts_overdue);
        self.emergence.exposure_penalties = self
            .emergence
            .exposure_penalties
            .saturating_add(sample.exposure_penalties);
        self.emergence.deaths = self.emergence.deaths.saturating_add(sample.deaths);
        self.emergence.rumors = self.emergence.rumors.saturating_add(sample.rumors);
        self.emergence.major_findings = self
            .emergence
            .major_findings
            .saturating_add(sample.findings);
        self.samples.push(sample);
    }

    /// 同步进程级 `Ledger` 计数总和（以账本真值为准取较大值，避免重复累加）。
    pub fn sync_ledger(&mut self, ledger: &Ledger) {
        let total: u64 = ledger
            .counts()
            .values()
            .copied()
            .fold(0u64, u64::saturating_add);
        if total > self.degrade_total {
            self.degrade_total = total;
        }
    }

    /// 生成可序列化报告快照。
    #[must_use]
    pub fn build_report(&self) -> RunReport {
        let propose: Vec<f64> = self.samples.iter().map(|s| s.propose_ms).collect();
        let round: Vec<f64> = self.samples.iter().map(|s| s.round_ms).collect();
        let ckpt: Vec<f64> = self.samples.iter().map(|s| s.checkpoint_ms).collect();
        let eval: Vec<f64> = self.samples.iter().map(|s| s.eval_ms).collect();
        let total: Vec<f64> = self.samples.iter().map(|s| s.total_ms).collect();
        let planner_total = self.planner_llm_ok.saturating_add(self.planner_fallback);
        let fallback_rate = if planner_total == 0 {
            0.0
        } else {
            f64::from(u32::try_from(self.planner_fallback).unwrap_or(u32::MAX))
                / f64::from(u32::try_from(planner_total).unwrap_or(u32::MAX))
        };
        RunReport {
            schema_version: RUN_REPORT_SCHEMA_VERSION,
            command: self.command.clone(),
            strict: self.strict,
            turns_completed: self.samples.len(),
            planner_llm_ok: self.planner_llm_ok,
            planner_fallback: self.planner_fallback,
            planner_fallback_rate: fallback_rate,
            degrade_total: self.degrade_total,
            vram_peak_mib: self.vram_peak_mib,
            conservation_error: self.conservation_error,
            propose_latency: summarize(&propose),
            round_latency: summarize(&round),
            checkpoint_latency: summarize(&ckpt),
            eval_latency: summarize(&eval),
            total_latency: summarize(&total),
            emergence: self.emergence.clone(),
            llm: LlmMetricsSummary {
                requests: self.llm_requests,
                retries: self.llm_retries,
                salvaged: self.llm_salvaged,
                rep_tripped: self.llm_rep_tripped,
                prompt_tokens: self.llm_prompt_tokens,
                completion_tokens: self.llm_completion_tokens,
                ttft_ms: summarize(&self.llm_ttft_samples),
                total_ms: summarize(&self.llm_total_samples),
            },
            turns: self.samples.clone(),
        }
    }

    /// 追加写出 LLM `UsageEvent` 至 `<run_dir>/audit/llm_metrics.jsonl`。
    ///
    /// # Errors
    ///
    /// 目录创建、序列化或追加写盘失败时返回简短错误说明。
    pub fn append_llm_metrics_jsonl(
        run_dir: &Path,
        turn: i64,
        events: &[llm::transport::UsageEvent],
    ) -> Result<(), String> {
        use std::io::Write as _;

        if events.is_empty() {
            return Ok(());
        }
        let path = run_dir.join(LLM_METRICS_REL_PATH);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|err| format!("create llm_metrics dir: {err}"))?;
        }
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .map_err(|err| format!("open llm_metrics.jsonl: {err}"))?;
        for ev in events {
            let line = serde_json::json!({
                "turn": turn,
                "usage_present": ev.usage_present,
                "prompt_tokens": ev.prompt_tokens,
                "completion_tokens": ev.completion_tokens,
                "saw_done": ev.saw_done,
                "incomplete": ev.incomplete,
                "ttft_ms": ev.ttft_ms,
                "total_ms": ev.total_ms,
                "retries": ev.retries,
                "salvaged": ev.salvaged,
                "rep_tripped": ev.rep_tripped,
            });
            let encoded = serde_json::to_string(&line)
                .map_err(|err| format!("serialize llm_metrics row: {err}"))?;
            writeln!(file, "{encoded}").map_err(|err| format!("write llm_metrics.jsonl: {err}"))?;
        }
        Ok(())
    }

    /// 返回当前已记录回合数。
    #[must_use]
    pub fn turns_completed(&self) -> usize {
        self.samples.len()
    }

    /// 原子写出 JSON 报告至指定路径（父目录不存在时自动创建）。
    ///
    /// # Errors
    ///
    /// 目录创建、序列化或原子写盘失败时返回简短错误说明。
    pub fn write_report_json(&self, path: &Path, ledger: &mut Ledger) -> Result<PathBuf, String> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)
                .map_err(|err| format!("create report dir ({}): {err}", parent.display()))?;
        }
        let report = self.build_report();
        let text = serde_json::to_string_pretty(&report)
            .map_err(|err| format!("serialize run_report: {err}"))?;
        kernel::store::fsio::write_text(path, &text, true, ledger)
            .map_err(|err| format!("write run_report ({}): {err}", path.display()))?;
        Ok(path.to_path_buf())
    }
}

/// 从 `world::Summary::settle_notes` 中提取本回合谣言数与新增死亡数。
#[must_use]
pub fn parse_settle_emergence(settle_notes: &str) -> (u64, u64) {
    let mut rumors = 0u64;
    let mut deaths = 0u64;
    for token in settle_notes.split_whitespace() {
        if let Some(raw) = token.strip_prefix("rumor=")
            && let Ok(n) = raw.parse::<u64>()
        {
            rumors = rumors.saturating_add(n);
        } else if token.ends_with(":dead") {
            deaths = deaths.saturating_add(1);
        }
    }
    (rumors, deaths)
}

/// 确定性近秩分位函数（输入切片必须已按升序排列；`p` 范围 `0.0..=100.0`）。
///
/// 空切片返回 `0.0`。
#[must_use]
pub fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let clamped = if p.is_finite() {
        p.clamp(0.0, 100.0)
    } else {
        0.0
    };
    if clamped <= 0.0 {
        return sorted[0];
    }
    if clamped >= 100.0 {
        return sorted[sorted.len() - 1];
    }
    let len_f = f64::from(u32::try_from(sorted.len()).unwrap_or(u32::MAX));
    let rank = (clamped / 100.0 * len_f).ceil();
    let idx = if rank <= 1.0 {
        0
    } else {
        let mut raw = 0usize;
        let target = rank.round();
        for i in 1..sorted.len() {
            if f64::from(u32::try_from(i + 1).unwrap_or(u32::MAX)) >= target {
                raw = i;
                break;
            }
            raw = i;
        }
        raw
    };
    sorted[idx.min(sorted.len() - 1)]
}

/// 计算一组耗时样本的均值 / p50 / p95 / p99 / max。
fn summarize(values: &[f64]) -> LatencySummary {
    if values.is_empty() {
        return LatencySummary::default();
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let sum: f64 = sorted.iter().copied().sum();
    let count = sorted.len();
    let mean_ms = sum / f64::from(u32::try_from(count).unwrap_or(u32::MAX));
    LatencySummary {
        count,
        mean_ms,
        p50_ms: percentile(&sorted, 50.0),
        p95_ms: percentile(&sorted, 95.0),
        p99_ms: percentile(&sorted, 99.0),
        max_ms: sorted[count - 1],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentile_is_deterministic_across_bounds() {
        assert_eq!(percentile(&[], 50.0), 0.0);
        let data = [10.0, 20.0, 30.0, 40.0, 50.0, 60.0, 70.0, 80.0, 90.0, 100.0];
        assert_eq!(percentile(&data, 0.0), 10.0);
        assert_eq!(percentile(&data, 50.0), 50.0);
        assert_eq!(percentile(&data, 95.0), 100.0);
        assert_eq!(percentile(&data, 99.0), 100.0);
        assert_eq!(percentile(&data, 100.0), 100.0);
    }

    #[test]
    fn parse_settle_emergence_counts_rumors_and_deaths() {
        let (rumors, deaths) =
            parse_settle_emergence("sky=晴 light=0.80 witnesses=2 rumor=3 甲:dead 乙:ok 丙:dead");
        assert_eq!(rumors, 3);
        assert_eq!(deaths, 2);
    }

    #[test]
    fn run_report_json_writes_atomically_with_schema_version() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("app-metrics-{}-{nanos}", std::process::id()));
        let report_path = dir.join(RUN_REPORT_REL_PATH);
        let mut metrics = RunMetrics::new("chain", true);
        metrics.observe_vram_mib(Some(4096));
        metrics.observe_vram_mib(Some(6144));
        metrics.observe_vram_mib(Some(5120));
        metrics.push_turn(TurnSample {
            turn: 1,
            propose_ms: 12.0,
            round_ms: 8.0,
            checkpoint_ms: 2.0,
            eval_ms: 1.0,
            total_ms: 23.0,
            llm_ok: true,
            events: 2,
            moved: true,
            traded: false,
            debts_added: 1,
            debts_overdue: 0,
            exposure_penalties: 2,
            deaths: 0,
            rumors: 1,
            findings: 1,
        });
        metrics.push_turn(TurnSample {
            turn: 2,
            propose_ms: 1.0,
            round_ms: 5.0,
            checkpoint_ms: 2.0,
            eval_ms: 1.0,
            total_ms: 9.0,
            llm_ok: false,
            events: 1,
            moved: false,
            traded: true,
            debts_added: 0,
            debts_overdue: 1,
            exposure_penalties: 0,
            deaths: 1,
            rumors: 0,
            findings: 0,
        });
        metrics.record_usage_events(&[llm::transport::UsageEvent {
            usage_present: true,
            prompt_tokens: 120,
            completion_tokens: 30,
            saw_done: true,
            incomplete: false,
            ttft_ms: Some(45),
            total_ms: 180,
            retries: 1,
            salvaged: true,
            rep_tripped: false,
        }]);
        let mut ledger = Ledger::new();
        let written = metrics.write_report_json(&report_path, &mut ledger);
        assert!(written.is_ok(), "write_report_json failed: {written:?}");
        let raw = std::fs::read_to_string(&report_path).unwrap_or_default();
        let parsed: Result<RunReport, _> = serde_json::from_str(&raw);
        assert!(parsed.is_ok(), "invalid JSON report: {parsed:?}");
        if let Ok(rep) = parsed {
            assert_eq!(rep.schema_version, RUN_REPORT_SCHEMA_VERSION);
            assert_eq!(rep.turns_completed, 2);
            assert_eq!(rep.vram_peak_mib, Some(6144));
            assert_eq!(rep.planner_llm_ok, 1);
            assert_eq!(rep.planner_fallback, 1);
            assert_eq!(rep.emergence.events, 3);
            assert_eq!(rep.emergence.moves, 1);
            assert_eq!(rep.emergence.trades, 1);
            assert_eq!(rep.emergence.debts_added, 1);
            assert_eq!(rep.emergence.debts_overdue, 1);
            assert_eq!(rep.emergence.exposure_penalties, 2);
            assert_eq!(rep.emergence.deaths, 1);
            assert_eq!(rep.emergence.rumors, 1);
            assert_eq!(rep.emergence.major_findings, 1);
            assert_eq!(rep.llm.requests, 1);
            assert_eq!(rep.llm.retries, 1);
            assert_eq!(rep.llm.salvaged, 1);
            assert_eq!(rep.llm.prompt_tokens, 120);
            assert_eq!(rep.llm.completion_tokens, 30);
            assert_eq!(rep.llm.ttft_ms.p50_ms, 45.0);
            assert_eq!(rep.llm.total_ms.p50_ms, 180.0);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
