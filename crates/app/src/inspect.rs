//! 只读运行态观测器（`inspect`）：汇总时间线、角色表、异常摘要与审计计数。
//!
//! 严格只读：不创建锁、不修改任何流件或状态文件。

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use serde::{Deserialize, Serialize};

/// 观测输出格式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum OutputFormat {
    /// 面向人类阅读的简洁文本报告。
    Text,
    /// 面向脚本/压测的结构化 JSON。
    Json,
}

/// 观测筛选条件。
#[derive(Clone, Debug, Default)]
pub struct InspectFilter {
    /// 仅显示 `turn >= from_turn` 的事件（`None` 表示不限）。
    pub from_turn: Option<i64>,
    /// 仅显示 `who` 包含该角色名的事件与该角色状态行（`None` 表示不限）。
    pub actor: Option<String>,
}

/// 时间线单条事件摘要。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TimelineEntry {
    /// 事件编号。
    pub eid: i64,
    /// 回合号。
    pub turn: i64,
    /// 事件类别。
    pub kind: String,
    /// 参与者。
    pub who: Vec<String>,
    /// 发生地点。
    pub r#where: String,
    /// 摘要文本。
    pub text: String,
}

/// 角色只读状态摘要。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ActorSummary {
    /// 角色名。
    pub name: String,
    /// 是否存活。
    pub alive: bool,
    /// 当前位置。
    pub location: String,
    /// 声誉值。
    pub reputation: Option<f64>,
    /// 所属阵营。
    pub faction: Option<String>,
    /// 债务条目数。
    pub debt_count: usize,
}

/// 完整只读观测报告。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InspectReport {
    /// 运行目录路径字符串。
    pub run_dir: String,
    /// 时代标签（若 `af_world` 存在）。
    pub era: String,
    /// 是否已生成 `material_pack.json`。
    pub has_material_pack: bool,
    /// 过滤后的事件总条数。
    pub event_count: usize,
    /// 原始 `events.jsonl` 总条数。
    pub total_events: usize,
    /// 坏行数量（来自 `events.jsonl` 宽松扫描）。
    pub corrupt_event_rows: u64,
    /// `audit/degrade.jsonl` 条数。
    pub degrade_rows: usize,
    /// `audit/cost.jsonl` 条数。
    pub cost_rows: usize,
    /// 角色状态汇总表。
    pub actors: Vec<ActorSummary>,
    /// 时间线明细。
    pub timeline: Vec<TimelineEntry>,
    /// 最近若干条异常/降级摘要。
    pub recent_degrades: Vec<String>,
}

/// 只读扫描并构建 `run_dir` 的观测报告。
///
/// # Errors
///
/// 当 `run_dir` 不存在或流件无法打开时返回简短错误说明。
pub fn inspect_run_dir(run_dir: &Path, filter: &InspectFilter) -> Result<InspectReport, String> {
    if !run_dir.is_dir() {
        return Err(format!("run_dir does not exist: {}", run_dir.display()));
    }

    let era = crate::pipeline::read_world_era(run_dir);
    let has_material_pack = run_dir.join("material_pack.json").is_file();

    let (timeline, total_events, corrupt_event_rows) = read_timeline(run_dir, filter)?;
    let actors = read_actors(run_dir, filter);
    let (degrade_rows, recent_degrades) = read_degrades(run_dir, 10);
    let cost_rows = count_jsonl_rows(&run_dir.join("audit").join("cost.jsonl"));

    Ok(InspectReport {
        run_dir: run_dir.display().to_string(),
        era,
        has_material_pack,
        event_count: timeline.len(),
        total_events,
        corrupt_event_rows,
        degrade_rows,
        cost_rows,
        actors,
        timeline,
        recent_degrades,
    })
}

/// 将观测报告渲染为文本或 JSON。
///
/// # Errors
///
/// JSON 序列化失败时返回错误说明。
pub fn format_report(report: &InspectReport, format: OutputFormat) -> Result<String, String> {
    match format {
        OutputFormat::Json => {
            serde_json::to_string_pretty(report).map_err(|err| format!("serialize inspect: {err}"))
        }
        OutputFormat::Text => Ok(render_text(report)),
    }
}

/// 渲染简洁人类可读报告。
fn render_text(report: &InspectReport) -> String {
    let mut out = String::new();
    let era = if report.era.is_empty() {
        "-"
    } else {
        report.era.as_str()
    };
    let _ = writeln!(out, "=== worldsim inspect: {} ===", report.run_dir);
    let _ = writeln!(
        out,
        "era={era}  material_pack={}  events={}/{}  corrupt_events={}  degrades={}  cost_rows={}",
        report.has_material_pack,
        report.event_count,
        report.total_events,
        report.corrupt_event_rows,
        report.degrade_rows,
        report.cost_rows,
    );
    let _ = writeln!(out, "\n[actors ({})]", report.actors.len());
    for actor in &report.actors {
        let rep = actor
            .reputation
            .map_or_else(|| "-".to_string(), |v| format!("{v:.2}"));
        let faction = actor.faction.as_deref().unwrap_or("-");
        let loc = if actor.location.is_empty() {
            "-"
        } else {
            actor.location.as_str()
        };
        let _ = writeln!(
            out,
            "  - {} | alive={} | loc={} | rep={} | faction={} | debts={}",
            actor.name, actor.alive, loc, rep, faction, actor.debt_count
        );
    }
    let _ = writeln!(out, "\n[timeline ({})]", report.timeline.len());
    for entry in &report.timeline {
        let who = if entry.who.is_empty() {
            "-".to_string()
        } else {
            entry.who.join(",")
        };
        let place = if entry.r#where.is_empty() {
            "-"
        } else {
            entry.r#where.as_str()
        };
        let _ = writeln!(
            out,
            "  T{} #{} [{}] {} @ {}: {}",
            entry.turn, entry.eid, entry.kind, who, place, entry.text
        );
    }
    if !report.recent_degrades.is_empty() {
        let _ = writeln!(
            out,
            "\n[recent degrades ({})]",
            report.recent_degrades.len()
        );
        for line in &report.recent_degrades {
            let _ = writeln!(out, "  ! {line}");
        }
    }
    out
}

/// 只读扫描 `events.jsonl`（尾部截断/坏行时不依赖严格的 `Log::open`，确保有效事件与坏行计数均真实可见）。
///
/// `events.jsonl` 在档但读失败 ⇒ `Err`，不得装成空时间线。
fn read_timeline(
    run_dir: &Path,
    filter: &InspectFilter,
) -> Result<(Vec<TimelineEntry>, usize, u64), String> {
    let path = run_dir.join("events.jsonl");
    if !path.exists() {
        return Ok((Vec::new(), 0, 0));
    }
    let diag_corrupt = kernel::store::diagnostics::scan_run_dir(run_dir)
        .ok()
        .and_then(|reports| {
            reports
                .into_iter()
                .find(|(name, _)| *name == "events")
                .map(|(_, rep)| rep.corrupt)
        });
    let bytes = std::fs::read(&path).map_err(|err| {
        format!(
            "events.jsonl exists but cannot be read ({}): {err}",
            path.display()
        )
    })?;
    let mut events = Vec::new();
    let mut local_corrupt = 0u64;
    let mut last_eid: Option<i64> = None;
    for raw_line in bytes.split(|b| *b == b'\n') {
        let line = raw_line.strip_suffix(b"\r").unwrap_or(raw_line);
        if line.is_empty() {
            continue;
        }
        let parsed_event = serde_json::from_slice::<kernel::schema::model::Event>(line)
            .ok()
            .filter(|ev| ev.validate().is_ok());
        match parsed_event {
            Some(ev) => {
                if let Some(prev) = last_eid
                    && ev.eid <= prev
                {
                    local_corrupt = local_corrupt.saturating_add(1);
                } else {
                    last_eid = Some(ev.eid);
                    events.push(ev);
                }
            }
            None => {
                local_corrupt = local_corrupt.saturating_add(1);
            }
        }
    }
    let total = events.len();
    let corrupt = diag_corrupt.unwrap_or(local_corrupt);
    let entries = events
        .into_iter()
        .filter(|ev| {
            if let Some(min_turn) = filter.from_turn
                && ev.when.turn < min_turn
            {
                return false;
            }
            if let Some(actor) = filter.actor.as_deref()
                && !ev.who.iter().any(|w| w == actor)
            {
                return false;
            }
            true
        })
        .map(|ev| TimelineEntry {
            eid: ev.eid,
            turn: ev.when.turn,
            kind: ev.kind,
            who: ev.who,
            r#where: ev.r#where,
            text: ev.text,
        })
        .collect();
    Ok((entries, total, corrupt))
}

/// 聚合角色状态摘要（优先读 `state.json`，辅以 `cards.yaml` / `material_pack.json`）。
fn read_actors(run_dir: &Path, filter: &InspectFilter) -> Vec<ActorSummary> {
    let mut actors: BTreeMap<String, ActorSummary> = BTreeMap::new();

    for name in crate::pipeline::load_actor_names(run_dir) {
        actors.entry(name.clone()).or_insert(ActorSummary {
            name,
            alive: true,
            location: String::new(),
            reputation: None,
            faction: None,
            debt_count: 0,
        });
    }

    let state_path = run_dir.join("state.json");
    if let Ok(raw) = std::fs::read_to_string(&state_path)
        && let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw)
        && let Some(entries) = val.get("entries").and_then(serde_json::Value::as_object)
    {
        for (key, entry) in entries {
            let Some(rest) = key.strip_prefix("agent/") else {
                continue;
            };
            let Some((name, field)) = rest.split_once('/') else {
                continue;
            };
            let value = entry.get("value").unwrap_or(&serde_json::Value::Null);
            let row = actors
                .entry(name.to_string())
                .or_insert_with(|| ActorSummary {
                    name: name.to_string(),
                    alive: true,
                    location: String::new(),
                    reputation: None,
                    faction: None,
                    debt_count: 0,
                });
            match field {
                "alive" => {
                    if let Some(b) = value.as_bool() {
                        row.alive = b;
                    }
                }
                "location" => {
                    if let Some(s) = value.as_str() {
                        row.location = s.to_string();
                    }
                }
                "reputation" => {
                    row.reputation = value.as_f64();
                }
                "faction" => {
                    row.faction = value
                        .as_str()
                        .filter(|s| !s.trim().is_empty())
                        .map(str::to_string);
                }
                "debts" => {
                    row.debt_count = value.as_array().map_or(0, Vec::len);
                }
                _ => {}
            }
        }
    }

    actors
        .into_values()
        .filter(|row| {
            filter
                .actor
                .as_deref()
                .is_none_or(|target| row.name == target)
        })
        .collect()
}

/// 读取 `audit/degrade.jsonl` 的总行数与最近 `limit` 条摘要。
///
/// 生产镜像是 `ns|kind|ctx|note` 管道行；仍接受旧 JSON 行，便于读历史目录。
fn read_degrades(run_dir: &Path, limit: usize) -> (usize, Vec<String>) {
    let path = run_dir.join("audit").join("degrade.jsonl");
    let Ok(raw) = std::fs::read_to_string(path) else {
        return (0, Vec::new());
    };
    let lines: Vec<&str> = raw.lines().filter(|l| !l.trim().is_empty()).collect();
    let total = lines.len();
    let recent = lines
        .iter()
        .rev()
        .take(limit)
        .rev()
        .map(|line| summarize_degrade_line(line))
        .collect();
    (total, recent)
}

fn summarize_degrade_line(line: &str) -> String {
    if let Ok(val) = serde_json::from_str::<serde_json::Value>(line) {
        let kind = val
            .get("kind")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("?");
        let note = val
            .get("note")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        return if note.is_empty() {
            kind.to_string()
        } else {
            format!("{kind}: {note}")
        };
    }
    let mut parts = line.splitn(4, '|');
    let _ns = parts.next();
    let kind = parts.next().unwrap_or("?");
    let _ctx = parts.next();
    let note = parts.next().unwrap_or("");
    if parts.next().is_none() && line.contains('|') {
        if note.is_empty() {
            kind.to_string()
        } else {
            format!("{kind}: {note}")
        }
    } else {
        line.to_string()
    }
}

/// 统计 JSONL 非空行数。
fn count_jsonl_rows(path: &Path) -> usize {
    std::fs::read_to_string(path)
        .map(|raw| raw.lines().filter(|l| !l.trim().is_empty()).count())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inspect_filters_by_turn_and_actor_in_text_and_json() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("app-inspect-{}-{nanos}", std::process::id()));
        let _ = std::fs::create_dir_all(dir.join("audit"));
        let _ = std::fs::write(dir.join("af_world.yaml"), "world_class:\n  era: 宋末\n");
        let _ = std::fs::write(dir.join("cards.yaml"), "- name: 甲\n- name: 乙\n");
        let events = concat!(
            r#"{"eid":1,"kind":"act","who":["甲"],"when":{"turn":1,"hour":8.0,"tick":0,"day":0},"where":"茶馆","text":"甲喝茶","cause_eid":null,"successors":[],"dependencies":[],"is_major":false,"death":false}"#,
            "\n",
            r#"{"eid":2,"kind":"speech","who":["乙"],"when":{"turn":2,"hour":11.0,"tick":0,"day":0},"where":"街口","text":"乙说话","cause_eid":1,"successors":[],"dependencies":[],"is_major":false,"death":false}"#,
            "\n"
        );
        let _ = std::fs::write(dir.join("events.jsonl"), events);
        let state = r#"{"entries":{"agent/甲/alive":{"value":true},"agent/甲/location":{"value":"茶馆"},"agent/甲/reputation":{"value":0.25},"agent/乙/alive":{"value":false},"agent/乙/location":{"value":"街口"},"agent/乙/faction":{"value":"漕帮"}}}"#;
        let _ = std::fs::write(dir.join("state.json"), state);
        let _ = std::fs::write(
            dir.join("audit").join("degrade.jsonl"),
            "world|judge_vote_failed|offline|offline\n",
        );

        let all = inspect_run_dir(&dir, &InspectFilter::default());
        assert!(all.is_ok(), "inspect failed: {all:?}");
        if let Ok(rep) = all {
            assert_eq!(rep.era, "宋末");
            assert_eq!(rep.total_events, 2);
            assert_eq!(rep.event_count, 2);
            assert_eq!(rep.degrade_rows, 1);
            assert_eq!(rep.actors.len(), 2);
            let txt = format_report(&rep, OutputFormat::Text).unwrap_or_default();
            assert!(txt.contains("宋末"));
            assert!(txt.contains("甲喝茶"));
            assert!(txt.contains("judge_vote_failed"));
        }

        let filtered = inspect_run_dir(
            &dir,
            &InspectFilter {
                from_turn: Some(2),
                actor: Some("乙".to_string()),
            },
        );
        assert!(filtered.is_ok());
        if let Ok(rep) = filtered {
            assert_eq!(rep.event_count, 1);
            assert_eq!(rep.timeline[0].eid, 2);
            assert_eq!(rep.actors.len(), 1);
            assert_eq!(rep.actors[0].name, "乙");
            assert!(!rep.actors[0].alive);
            let json = format_report(&rep, OutputFormat::Json).unwrap_or_default();
            assert!(json.contains("\"event_count\": 1"));
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn inspect_reads_pipe_delimited_degrade_mirror() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir =
            std::env::temp_dir().join(format!("app-inspect-pipe-{}-{nanos}", std::process::id()));
        let _ = std::fs::create_dir_all(dir.join("audit"));
        let _ = std::fs::write(
            dir.join("audit").join("degrade.jsonl"),
            "world|worldview_af_reject|assemble|af_world rejected\n",
        );
        let report = inspect_run_dir(&dir, &InspectFilter::default()).expect("inspect");
        assert_eq!(report.degrade_rows, 1);
        assert_eq!(
            report.recent_degrades,
            vec!["worldview_af_reject: af_world rejected".to_string()]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn inspect_fails_when_events_file_cannot_be_read() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir =
            std::env::temp_dir().join(format!("app-inspect-unread-{}-{nanos}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let events = dir.join("events.jsonl");
        let _ = std::fs::create_dir_all(&events);
        let result = inspect_run_dir(&dir, &InspectFilter::default());
        assert!(
            result.is_err(),
            "unreadable events.jsonl must fail closed: {result:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
