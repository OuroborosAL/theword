//! `crate::mech::audit` —— 对账 / 回滚留痕 / 成本台账。
//!
//! 纪律：
//!
//! - **守恒口径唯一**：守恒不平只由 [`Audit::check_conservation`] 产出
//!   `Error::Audit { why: Reconcile::NotConserved }`；经济侧不持第二口径。
//! - **只落增量，不重记**：计数点唯一在缓存调用位；本模块落的是**累计面之差**——
//!   [`Audit::cost_row`] 把本次传入的累计计数与上一次落账时的累计计数相减，只写增量。
//! - **只增不改**：三本账（成本 / 回滚）只追加，不改写既有行。
//! - **账行字段不合形** ⇒ `Reconcile::BadRow { field }`；**回滚 kind 表外** ⇒
//!   `Reconcile::UnknownRollbackKind { kind }`；**回滚未留痕** ⇒ `Reconcile::SilentRollback`。
//!
//! ## 落盘面
//!
//! 三本账都落在运行目录下：`<run_dir>/audit/cost.jsonl`（成本行，七键）与
//! `<run_dir>/audit/rollback.jsonl`（回滚留痕行，四键）。字节序只经 L1 的
//! `kernel::schema::value::canonical_json`（单源）；账是纯数据行，**不写流件头行**
//! （头行制是 `kernel_store` 流件的口径，审计账不在其内）。
//!
//! 规格 §3「audit.rs」的签名块把 `cost_row` 写成带 `&mut self` 的方法，而
//! `check_conservation` / `rollback_entry` 写成自由函数；三者都需要运行目录（成本行落
//! `run_dir/audit/cost.jsonl`、守恒读 `run_dir/events.jsonl`、回滚行落
//! `run_dir/audit/rollback.jsonl`），而本 crate **不持全局态**（禁 `static mut` / 裸
//! `static`）。故本件把三者统一落成 [`Audit`] 的方法，运行目录由构造期注入。
//!
//! ## 守恒的独立第二口径
//!
//! 守恒重算只读**原始事件流**（`kernel::store::eventlog`），不读内存态、不调用经济侧的
//! 任何函数：账行键面（十键）是 `crate::mech::economy` 交割行键面的**有意镜像**
//! （参照实现 `worldsim/audit.py:44` 的同口径），故本件按镜像键面自行解析账行文本
//! （经济侧的 `Row` 不实现 `Deserialize`，无法直接反序列化）。账行的**三分类词面**取自
//! 经济侧的单源 `crate::mech::economy::Cat`（账行是经济侧写的，两侧不该各持一份分类字面）。

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};

use kernel::schema::consts::Axis;
use kernel::schema::port::{Ledger, Ns};
use kernel::schema::value::canonical_json;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// 交割账行的解析单源来自 `crate::mech::economy`。
use crate::mech::economy::{Cat, parse_ledger_row};
use crate::mech::{Error, Reconcile};

// —— 闭集 ——

// 回滚 kind 闭集（五值）。
//
// 词面逐字取参照实现 `worldsim/audit.py:44` 的 `ROLLBACK_KINDS`
// （`ckpt_restore` / `event_truncate` / `director_override` / `degrade_suppress` / `fork`）。
//
// 注意：这是**回滚** kind，不是降级 kind（降级 kind 取 `kernel::schema::port::Kind`）。
kernel::wire_closed_set!(Kind {
    CkptRestore => "ckpt_restore",
    EventTruncate => "event_truncate",
    DirectorOverride => "director_override",
    DegradeSuppress => "degrade_suppress",
    Fork => "fork",
});

// —— 键面常量 ——

/// 审计账目录名（落在运行目录下）。
const AUDIT_DIR: &str = "audit";

/// 成本账档名。
const COST_FILE: &str = "cost.jsonl";

/// 回滚账档名。
const ROLLBACK_FILE: &str = "rollback.jsonl";

/// 事件流件档名（`kernel::store::eventlog` 的落盘件名；L2 未导出该字面）。
const EVENTS_FILE: &str = "events.jsonl";

/// 成本行的七键面（落盘行的键面；逐字取 `04-世界推演.md:268`）。
pub const COST_KEYS: [&str; 7] = [
    "round",
    "calls_by_task",
    "chars_by_task",
    "degrade_n",
    "judge_ok",
    "judge_failed",
    "budget_spent",
];

/// 成本台账文件路径（单源）。
pub fn cost_file_path(run_dir: &Path) -> PathBuf {
    run_dir.join(AUDIT_DIR).join(COST_FILE)
}

/// 降级台账文件路径（单源）。
pub fn degrade_file_path(run_dir: &Path) -> PathBuf {
    run_dir.join(AUDIT_DIR).join("degrade.jsonl")
}

/// 把审计 JSONL 恢复到给定字节面：`None` 表示当时文件不存在（删除现文件）；`Some` 则原子写回。
///
/// 回滚 / 中止截断 `cost.jsonl` 与 `degrade.jsonl` 走本口；失败即 `Err`，不留半截文件。
pub fn restore_audit_bytes(path: &Path, bytes: Option<&[u8]>) -> Result<(), Error> {
    match bytes {
        None => {
            if path.exists() {
                fs::remove_file(path).map_err(|_| bad_row("audit"))?;
            }
            Ok(())
        }
        Some(payload) => {
            if let Some(dir) = path.parent() {
                fs::create_dir_all(dir).map_err(|_| bad_row("audit"))?;
            }
            let text = std::str::from_utf8(payload).map_err(|_| bad_row("audit"))?;
            let mut sink = Ledger::new();
            kernel::store::fsio::write_text(path, text, true, &mut sink)
                .map_err(|_| bad_row("audit"))
        }
    }
}

/// 读取审计文件字节；缺件返回 `None`。
pub fn read_audit_bytes(path: &Path) -> Option<Vec<u8>> {
    fs::read(path).ok()
}

/// 读取既有 `cost.jsonl` 各增量行，还原累计计数面与降级总笔数（无行或缺失 ⇒ `None`）。
pub(crate) fn load_cumulative_cost(run_dir: &Path) -> Option<(Counters, u64)> {
    let text = fs::read_to_string(cost_file_path(run_dir)).ok()?;
    let mut counters = Counters::default();
    let mut degrade_total = 0_u64;
    let mut saw_any = false;
    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let Ok(Value::Object(map)) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        saw_any = true;
        if let Some(sub) = map.get("calls_by_task").and_then(Value::as_object) {
            for (k, v) in sub {
                let slot = counters.calls_by_task.entry(k.clone()).or_insert(0);
                *slot = slot.saturating_add(v.as_u64().unwrap_or(0));
            }
        }
        if let Some(sub) = map.get("chars_by_task").and_then(Value::as_object) {
            for (k, v) in sub {
                let slot = counters.chars_by_task.entry(k.clone()).or_insert(0);
                *slot = slot.saturating_add(v.as_u64().unwrap_or(0));
            }
        }
        degrade_total =
            degrade_total.saturating_add(map.get("degrade_n").and_then(Value::as_u64).unwrap_or(0));
        counters.judge_ok = counters
            .judge_ok
            .saturating_add(map.get("judge_ok").and_then(Value::as_u64).unwrap_or(0));
        counters.judge_failed = counters
            .judge_failed
            .saturating_add(map.get("judge_failed").and_then(Value::as_u64).unwrap_or(0));
        counters.budget_spent = counters
            .budget_spent
            .saturating_add(map.get("budget_spent").and_then(Value::as_u64).unwrap_or(0));
    }
    saw_any.then_some((counters, degrade_total))
}

/// 生成一条七键增量成本行的 JSON 值（单源复用 `cost_value`）。
pub(crate) fn cost_delta_value(
    round: u64,
    base: &Counters,
    current: &Counters,
    degrade_delta: u64,
) -> Value {
    let calls_by_task = saturating_delta_map(&base.calls_by_task, &current.calls_by_task);
    let chars_by_task = saturating_delta_map(&base.chars_by_task, &current.chars_by_task);
    let row = Cost {
        round,
        calls_by_task,
        chars_by_task,
        degrade_n: degrade_delta,
        judge_ok: current.judge_ok.saturating_sub(base.judge_ok),
        judge_failed: current.judge_failed.saturating_sub(base.judge_failed),
        budget_spent: current.budget_spent.saturating_sub(base.budget_spent),
    };
    cost_value(&row)
}

fn saturating_delta_map(
    base: &BTreeMap<String, u64>,
    current: &BTreeMap<String, u64>,
) -> BTreeMap<String, u64> {
    let mut out = BTreeMap::new();
    for (k, &after) in current {
        let before = base.get(k).copied().unwrap_or(0);
        let delta = after.saturating_sub(before);
        if delta > 0 {
            out.insert(k.clone(), delta);
        }
    }
    out
}

/// 回滚留痕行的四键面。
const ROLLBACK_KEYS: [&str; 4] = ["round", "target", "kind", "reason"];

// —— 类型面 ——

/// 计数面：五键（前两项是「任务 → 计数」映射，后三项是标量计数）。
///
/// 计数点唯一在缓存调用位；本类型承载的是**累计面**，回合增量由
/// [`Audit::cost_row`] 拿累计面之差算出（只落增量，不重记）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Counters {
    /// 各任务的出站次数（键为任务名）。
    pub calls_by_task: BTreeMap<String, u64>,
    /// 各任务的出站字符数（键为任务名）。
    pub chars_by_task: BTreeMap<String, u64>,
    /// 判定成功票数。
    pub judge_ok: u64,
    /// 判定失败票数。
    pub judge_failed: u64,
    /// 预算消耗数。
    pub budget_spent: u64,
}

/// 成本行：七键（`round` / `calls_by_task` / `chars_by_task` / `degrade_n` /
/// `judge_ok` / `judge_failed` / `budget_spent`）。
///
/// 落 `<run_dir>/audit/cost.jsonl`，每回合一行；行内容是**增量**（见 [`Audit::cost_row`]）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cost {
    /// 回合号。
    pub round: u64,
    /// 各任务的出站次数增量。
    pub calls_by_task: BTreeMap<String, u64>,
    /// 各任务的出站字符数增量。
    pub chars_by_task: BTreeMap<String, u64>,
    /// 降级笔数增量。
    pub degrade_n: u64,
    /// 判定成功票数增量。
    pub judge_ok: u64,
    /// 判定失败票数增量。
    pub judge_failed: u64,
    /// 预算消耗增量。
    pub budget_spent: u64,
}

/// 回滚留痕行：四键（`round` / `target` / `kind` / `reason`）。
///
/// 落 `<run_dir>/audit/rollback.jsonl`；`kind` 必在 [`Kind`] 闭集内。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Row {
    /// 回合号。
    pub round: u64,
    /// 回滚目标。
    pub target: String,
    /// 回滚 kind（[`Kind`] 闭集的落盘串）。
    pub kind: String,
    /// 回滚缘由（回滚者「谁」并入本键 —— 参照实现 `worldsim/audit.py:53` 的记档②）。
    pub reason: String,
}

/// 回滚动作（留痕核对的一格）。
///
/// 「回滚可以，无账不行」：每个动作都必须在回滚账里有一条同 `(round, kind, target)` 的
/// 行（参照实现 `worldsim/audit.py:264` 的 `assert_no_silent_rollback`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Action {
    /// 回滚目标。
    pub target: String,
    /// 回滚 kind（[`Kind`] 闭集的落盘串）。
    pub kind: String,
}

/// 审计台账：成本台账 + 回滚留痕 + 守恒对账的持有体。
///
/// 字段私有：运行目录与降级计数面只经构造期注入（本 crate 不持全局态）。
#[derive(Debug)]
pub struct Audit<'a> {
    /// 运行目录（账与事件流件的共同根）。
    run_dir: PathBuf,
    /// 降级账本（只读；`degrade_n` 的来源；缺 ⇒ `degrade_n` 恒 0）。
    ///
    /// 本 crate **不持第二本账**：这里只借调用方那本 `kernel::schema::port::Ledger` 的
    /// 只读视图（`crate::mech::degrade` 的本地名即该类型）。
    ledger: Option<&'a Ledger>,
    /// 上一回合的累计计数面（增量基线）。
    base: Option<Counters>,
    /// 上一回合的降级累计笔数（增量基线）。
    degrade_base: u64,
}

// —— 方法面 ——

impl<'a> Audit<'a> {
    /// 开台账：运行目录由调用方给定；无降级账本（`degrade_n` 恒 0）。
    pub fn new(run_dir: &Path) -> Audit<'a> {
        Audit {
            run_dir: run_dir.to_path_buf(),
            ledger: None,
            base: None,
            degrade_base: 0,
        }
    }

    /// 开台账并挂上降级账本的只读视图（`degrade_n` 的来源）。
    pub fn with_ledger(run_dir: &Path, ledger: &'a Ledger) -> Audit<'a> {
        Audit {
            run_dir: run_dir.to_path_buf(),
            ledger: Some(ledger),
            base: None,
            degrade_base: 0,
        }
    }

    /// 运行目录。
    pub fn run_dir(&self) -> &Path {
        &self.run_dir
    }

    /// 成本行：落一行增量到 `<run_dir>/audit/cost.jsonl`。
    ///
    /// 本方法落的是**增量**：传入的累计计数面与上一次落账时的累计面之差（只落增量，
    /// 不重记 —— `04-世界推演.md:268`）。计数回退（累计面小于基线）⇒
    /// `Err(Error::Audit { why: Reconcile::BadRow { .. } })`。
    pub fn cost_row(&mut self, round: u64, c: &Counters) -> Result<Cost, Error> {
        let base = self.base.clone().unwrap_or_default();
        let calls_by_task = delta_map(&base.calls_by_task, &c.calls_by_task, "calls_by_task")?;
        let chars_by_task = delta_map(&base.chars_by_task, &c.chars_by_task, "chars_by_task")?;
        let judge_ok = delta_scalar(base.judge_ok, c.judge_ok, "judge_ok")?;
        let judge_failed = delta_scalar(base.judge_failed, c.judge_failed, "judge_failed")?;
        let budget_spent = delta_scalar(base.budget_spent, c.budget_spent, "budget_spent")?;
        let degrade_total = self.degrade_total();
        let degrade_n = degrade_total.saturating_sub(self.degrade_base);
        let row = Cost {
            round,
            calls_by_task,
            chars_by_task,
            degrade_n,
            judge_ok,
            judge_failed,
            budget_spent,
        };
        self.append(COST_FILE, &cost_value(&row))?;
        self.base = Some(c.clone());
        self.degrade_base = degrade_total;
        Ok(row)
    }

    /// 守恒对账：重算窗口 `(lo_round, hi_round]` 内的交割账行是否守恒。
    ///
    /// 窗口是**半开窗**（`lo_round < turn <= hi_round`，参照实现 `worldsim/audit.py:194`
    /// 的同式）。口径：对每个货品，Σ产生 − Σ消失 必须等于 Σ账户净流；不等即
    /// `Err(Error::Audit { why: Reconcile::NotConserved })`。
    ///
    /// 本方法是**守恒不平的唯一错误面**（`02-crate与目标文件.md:170`）；经济侧不持第二
    /// 口径。账行字段不合形 ⇒ `Err(.. Reconcile::BadRow { .. })`。
    pub fn check_conservation(&self, lo_round: u64, hi_round: u64) -> Result<(), Error> {
        self.check_conservation_inner(lo_round, hi_round, false)
    }

    /// 闭区间守恒对账：重算 `[lo_round, hi_round]` 内的交割账行（含 `turn == 0` 建档期入账与首回合结算）。
    pub fn check_conservation_inclusive(&self, lo_round: u64, hi_round: u64) -> Result<(), Error> {
        self.check_conservation_inner(lo_round, hi_round, true)
    }

    fn check_conservation_inner(
        &self,
        lo_round: u64,
        hi_round: u64,
        inclusive_lo: bool,
    ) -> Result<(), Error> {
        if !self.run_dir.join(EVENTS_FILE).exists() {
            return Err(bad_row(EVENTS_FILE));
        }
        let log = kernel::store::eventlog::Log::open_readonly(&self.run_dir)
            .map_err(|_| bad_row(EVENTS_FILE))?;
        let mut produced: BTreeMap<String, i64> = BTreeMap::new();
        let mut flowed: BTreeMap<String, i64> = BTreeMap::new();
        for row in log.iter() {
            let event = row.map_err(|_| bad_row(EVENTS_FILE))?;
            if event.kind != Axis::Ledger.as_str() {
                continue;
            }
            let Some(turn) = u64::try_from(event.when.turn).ok() else {
                continue;
            };
            let below = if inclusive_lo {
                turn < lo_round
            } else {
                turn <= lo_round
            };
            if below || turn > hi_round {
                continue;
            }
            let entry = parse_ledger(&event.text)?;
            match entry.category {
                Cat::Produce => {
                    bump(&mut produced, &entry.good, entry.qty);
                    if !entry.dst_acct.is_empty() {
                        bump(&mut flowed, &entry.good, entry.qty);
                    }
                }
                Cat::Destroy => {
                    bump(&mut produced, &entry.good, -entry.qty);
                    if !entry.src_acct.is_empty() {
                        bump(&mut flowed, &entry.good, -entry.qty);
                    }
                }
                Cat::Transfer => {
                    if !entry.src_acct.is_empty() {
                        bump(&mut flowed, &entry.good, -entry.qty);
                    }
                    if !entry.dst_acct.is_empty() {
                        bump(&mut flowed, &entry.good, entry.qty);
                    }
                }
            }
        }
        let mut goods: BTreeSet<&String> = produced.keys().collect();
        goods.extend(flowed.keys());
        for good in goods {
            let lhs = produced.get(good).copied().unwrap_or(0);
            let rhs = flowed.get(good).copied().unwrap_or(0);
            if lhs != rhs {
                return Err(Error::Audit {
                    why: Reconcile::NotConserved,
                });
            }
        }
        Ok(())
    }

    /// 回滚留痕：落一行到 `<run_dir>/audit/rollback.jsonl`。
    ///
    /// `kind` 必在 [`Kind`] 闭集内，表外 ⇒
    /// `Err(Error::Audit { why: Reconcile::UnknownRollbackKind { kind } })`。
    pub fn rollback_entry(
        &mut self,
        round: u64,
        target: &str,
        kind: &str,
        reason: &str,
    ) -> Result<Row, Error> {
        let kind_value = Kind::try_from(kind).map_err(|_| unknown_kind(kind))?;
        let row = Row {
            round,
            target: target.to_string(),
            kind: kind_value.as_str().to_string(),
            reason: reason.to_string(),
        };
        self.append(ROLLBACK_FILE, &rollback_value(&row))?;
        Ok(row)
    }

    /// 回滚留痕核对：每个动作都必须有同 `(round, kind, target)` 的账行。
    ///
    /// 缺行 ⇒ `Err(Error::Audit { why: Reconcile::SilentRollback })`
    /// （「回滚可以，无账不行」，参照实现 `worldsim/audit.py:264`）；`kind` 表外 ⇒
    /// `Err(.. Reconcile::UnknownRollbackKind { .. })`。
    pub fn check_rollback(&self, round: u64, actions: &[Action]) -> Result<(), Error> {
        let booked = self.read_rollback()?;
        for action in actions {
            let kind_value =
                Kind::try_from(action.kind.as_str()).map_err(|_| unknown_kind(&action.kind))?;
            let found = booked.iter().any(|row| {
                row.round == round && row.kind == kind_value.as_str() && row.target == action.target
            });
            if !found {
                return Err(Error::Audit {
                    why: Reconcile::SilentRollback,
                });
            }
        }
        Ok(())
    }

    /// 审计账目录（`<run_dir>/audit`）。
    fn audit_dir(&self) -> PathBuf {
        self.run_dir.join(AUDIT_DIR)
    }

    /// 追加一行（canonical 字节序；只增不改）。
    fn append(&self, file_name: &'static str, value: &Value) -> Result<(), Error> {
        let dir = self.audit_dir();
        fs::create_dir_all(&dir).map_err(|_| bad_row(file_name))?;
        let path = dir.join(file_name);
        let text = canonical_json(value).map_err(|_| bad_row(file_name))?;
        let mut file = OpenOptions::new()
            .append(true)
            .create(true)
            .open(&path)
            .map_err(|_| bad_row(file_name))?;
        file.write_all(text.as_bytes())
            .map_err(|_| bad_row(file_name))?;
        file.write_all(b"\n").map_err(|_| bad_row(file_name))?;
        file.flush().map_err(|_| bad_row(file_name))?;
        Ok(())
    }

    /// 读回滚账的行（缺件 ⇒ 空账）。
    fn read_rollback(&self) -> Result<Vec<Row>, Error> {
        let path = self.audit_dir().join(ROLLBACK_FILE);
        let Ok(text) = fs::read_to_string(&path) else {
            return Ok(Vec::new());
        };
        let mut out: Vec<Row> = Vec::new();
        for line in text.lines() {
            if line.trim().is_empty() {
                continue;
            }
            let value: Value = serde_json::from_str(line).map_err(|_| bad_row(ROLLBACK_FILE))?;
            let Some(object) = value.as_object() else {
                return Err(bad_row(ROLLBACK_FILE));
            };
            for key in ROLLBACK_KEYS {
                if !object.contains_key(key) {
                    return Err(bad_row(key));
                }
            }
            let Some(round) = object.get("round").and_then(|v| v.as_u64()) else {
                return Err(bad_row("round"));
            };
            let Some(target) = object.get("target").and_then(|v| v.as_str()) else {
                return Err(bad_row("target"));
            };
            let Some(kind) = object.get("kind").and_then(|v| v.as_str()) else {
                return Err(bad_row("kind"));
            };
            if Kind::try_from(kind).is_err() {
                return Err(bad_row("kind"));
            }
            let Some(reason) = object.get("reason").and_then(|v| v.as_str()) else {
                return Err(bad_row("reason"));
            };
            out.push(Row {
                round,
                target: target.to_string(),
                kind: kind.to_string(),
                reason: reason.to_string(),
            });
        }
        Ok(out)
    }

    /// 降级笔数累计（降级命名空间的计数和）。
    fn degrade_total(&self) -> u64 {
        let Some(ledger) = self.ledger else {
            return 0;
        };
        ledger.counts().iter().fold(0u64, |acc, ((ns, _), count)| {
            if *ns == Ns::Degrade.as_str() {
                acc.saturating_add(*count)
            } else {
                acc
            }
        })
    }
}

// —— 内部实现 ——

/// 交割账行（守恒重算的一格）。
struct Entry {
    /// 三分类（词面取经济侧单源 `crate::mech::economy::Cat`）。
    category: Cat,
    /// 货品。
    good: String,
    /// 数量（正整数）。
    qty: i64,
    /// 来源账户（空串 = 无端点）。
    src_acct: String,
    /// 去向账户（空串 = 无端点）。
    dst_acct: String,
}

/// 解析一条交割账行文本（委托经济侧单源 `parse_ledger_row`）。
fn parse_ledger(text: &str) -> Result<Entry, Error> {
    let row = parse_ledger_row(text).map_err(bad_row)?;
    Ok(Entry {
        category: row.cat,
        good: row.good,
        qty: row.qty,
        src_acct: row.src_acct,
        dst_acct: row.dst_acct,
    })
}

/// 累加一格（饱和加，防溢出）。
fn bump(map: &mut BTreeMap<String, i64>, good: &str, delta: i64) {
    let slot = map.entry(good.to_string()).or_insert(0);
    *slot = slot.saturating_add(delta);
}

/// 映射面的增量（只落增量，不重记）。
fn delta_map(
    base: &BTreeMap<String, u64>,
    current: &BTreeMap<String, u64>,
    field: &'static str,
) -> Result<BTreeMap<String, u64>, Error> {
    let mut keys: BTreeSet<&String> = base.keys().collect();
    keys.extend(current.keys());
    let mut out: BTreeMap<String, u64> = BTreeMap::new();
    for key in keys {
        let before = base.get(key).copied().unwrap_or(0);
        let after = current.get(key).copied().unwrap_or(0);
        if after < before {
            return Err(bad_row(field));
        }
        let delta = after - before;
        if delta > 0 {
            out.insert(key.clone(), delta);
        }
    }
    Ok(out)
}

/// 标量面的增量。
fn delta_scalar(before: u64, after: u64, field: &'static str) -> Result<u64, Error> {
    if after < before {
        return Err(bad_row(field));
    }
    Ok(after - before)
}

/// 成本行的落盘值（七键）。
fn cost_value(row: &Cost) -> Value {
    let mut calls = Map::new();
    for (task, count) in &row.calls_by_task {
        calls.insert(task.clone(), Value::from(*count));
    }
    let mut chars = Map::new();
    for (task, count) in &row.chars_by_task {
        chars.insert(task.clone(), Value::from(*count));
    }
    let mut out = Map::new();
    out.insert("round".to_string(), Value::from(row.round));
    out.insert("calls_by_task".to_string(), Value::Object(calls));
    out.insert("chars_by_task".to_string(), Value::Object(chars));
    out.insert("degrade_n".to_string(), Value::from(row.degrade_n));
    out.insert("judge_ok".to_string(), Value::from(row.judge_ok));
    out.insert("judge_failed".to_string(), Value::from(row.judge_failed));
    out.insert("budget_spent".to_string(), Value::from(row.budget_spent));
    Value::Object(out)
}

/// 回滚行的落盘值（四键）。
fn rollback_value(row: &Row) -> Value {
    let mut out = Map::new();
    out.insert("round".to_string(), Value::from(row.round));
    out.insert("target".to_string(), Value::from(row.target.clone()));
    out.insert("kind".to_string(), Value::from(row.kind.clone()));
    out.insert("reason".to_string(), Value::from(row.reason.clone()));
    Value::Object(out)
}

/// 账行不合形（`field` 取静态键名）。
fn bad_row(field: &'static str) -> Error {
    Error::Audit {
        why: Reconcile::BadRow { field },
    }
}

/// 回滚 kind 表外。
fn unknown_kind(kind: &str) -> Error {
    Error::Audit {
        why: Reconcile::UnknownRollbackKind {
            kind: kind.to_string(),
        },
    }
}
