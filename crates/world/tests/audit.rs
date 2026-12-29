//! `world::mech::audit` 的测试：成本行七键 / 两回合增量关系 / 守恒对账 / 回滚留痕。
//!
//! 全部零网络：降级账经测试内的假端口记，不引 `llm_client`、不出站。

#![expect(
    clippy::expect_used,
    reason = "测试：本文件只用 expect 取断言值，不含 unwrap"
)]

#[path = "mech_common/mod.rs"]
mod common;

use std::collections::BTreeMap;
use std::path::Path;

use kernel::schema::consts::{Axis, Domain, Model};
use kernel::schema::model::{Event, When};
use kernel::schema::port::{Ctx as PortCtx, Kind, Ledger, Loud, Sink};
use kernel::store::eventlog::Log;
use support::assert_matches;
use world::mech::audit::{Action, Audit, COST_KEYS, Counters};
use world::mech::{Error, Reconcile};

/// 假降级出口：计数并转发给 L1 账本（不联网、不引 `llm_client`）。
struct Fake {
    /// 转发目标（L1 账本本体）。
    ledger: Ledger,
    /// 降级笔数。
    degrades: u64,
}

impl Fake {
    /// 新假出口。
    fn new() -> Fake {
        Fake {
            ledger: Ledger::new(),
            degrades: 0,
        }
    }
}

impl Sink for Fake {
    fn degrade(&mut self, kind: Kind, ctx: PortCtx<'_>, note: &str) {
        self.degrades += 1;
        self.ledger.degrade(kind, ctx, note);
    }

    fn drop_item(&mut self, kind: Kind, ctx: PortCtx<'_>, note: &str) {
        self.ledger.drop_item(kind, ctx, note);
    }

    fn tick(&mut self, kind: Kind, n: u64) {
        self.ledger.tick(kind, n);
    }

    fn fail(&mut self, kind: Kind, ctx: PortCtx<'_>, note: &str) -> Loud {
        self.ledger.fail(kind, ctx, note)
    }
}

/// 造一条交割账事件（事件文本是十键账行的 JSON）。
fn ledger_event(
    turn: i64,
    cat: &str,
    good: &str,
    qty: i64,
    src_acct: &str,
    dst_acct: &str,
) -> Event {
    let text = serde_json::json!({
        "cat": cat,
        "mode": "harvest",
        "src": "甲",
        "dst": "乙",
        "good": good,
        "qty": qty,
        "src_acct": src_acct,
        "dst_acct": dst_acct,
        "evidence_aid": 1,
        "why": ""
    })
    .to_string();
    Event {
        eid: 0,
        kind: Axis::Ledger.as_str().to_string(),
        who: vec!["账房".to_string()],
        when: When {
            turn,
            hour: Some(8.0),
            tick: 0,
            day: None,
        },
        r#where: String::new(),
        text,
        cause_eid: None,
        successors: Vec::new(),
        dependencies: Vec::new(),
        is_major: Some(false),
        death: Some(false),
    }
}

/// 两回合的累计计数面。
fn counters(calls: u64, chars: u64, ok: u64, failed: u64, budget: u64) -> Counters {
    Counters {
        calls_by_task: BTreeMap::from([("judge".to_string(), calls)]),
        chars_by_task: BTreeMap::from([("judge".to_string(), chars)]),
        judge_ok: ok,
        judge_failed: failed,
        budget_spent: budget,
    }
}

/// 成本行七键 + 两回合增量关系。
#[test]
fn cost_rows_are_seven_keys_and_incremental() {
    let tmp = common::Tmp::new("audit-cost").expect("建临时目录");
    let mut fake = Fake::new();
    fake.degrade(
        Kind::JudgeVoteFailed,
        PortCtx {
            kind: Model::JudgeClassify,
            domain: Domain::Storygen,
            run_dir: None,
        },
        "测试降级",
    );
    let mut audit = Audit::with_ledger(tmp.path(), &fake.ledger);

    let first = counters(2, 100, 2, 0, 2);
    let second = counters(5, 260, 5, 1, 5);
    let row1 = audit.cost_row(1, &first).expect("落第一回合成本行");
    let row2 = audit.cost_row(2, &second).expect("落第二回合成本行");

    assert_eq!(row1.degrade_n, 1, "降级笔数取自账本的降级命名空间");
    assert_eq!(row1.calls_by_task.get("judge"), Some(&2));
    assert_eq!(row2.calls_by_task.get("judge"), Some(&3), "第二行只落增量");
    assert_eq!(row2.chars_by_task.get("judge"), Some(&160));
    assert_eq!(row2.judge_ok, 3);
    assert_eq!(row2.judge_failed, 1);
    assert_eq!(row2.budget_spent, 3);
    assert_ne!(
        row2.calls_by_task, second.calls_by_task,
        "第二行不是累计面的重复计数"
    );

    let text =
        std::fs::read_to_string(tmp.path().join("audit").join("cost.jsonl")).expect("读成本账");
    let lines: Vec<&str> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    assert_eq!(lines.len(), 2, "每回合一行");
    for line in lines {
        let value: serde_json::Value = serde_json::from_str(line).expect("解成本行");
        let object = value.as_object().expect("成本行是对象");
        assert_eq!(object.len(), 7, "成本行恰七键");
        for key in COST_KEYS {
            assert!(object.contains_key(key), "成本行缺键：{key}");
        }
    }
}

/// 守恒平 ⇒ `Ok`；守恒不平 ⇒ `Err(Audit { why: NotConserved })`。
#[test]
fn conservation_reports_not_conserved() {
    let balanced = common::Tmp::new("audit-balance").expect("建临时目录");
    {
        let mut log = Log::open(balanced.path()).expect("开事件流");
        let produce = ledger_event(1, "produce", "粮", 2, "", "仓");
        let vanish = ledger_event(2, "destroy", "粮", 2, "仓", "");
        log.append(&produce).expect("写产生口账行");
        log.append(&vanish).expect("写消失口账行");
    }
    let audit = Audit::new(balanced.path());
    assert!(
        audit.check_conservation(0, 2).is_ok(),
        "产生 2 消耗 2 ⇒ 守恒平"
    );

    let broken = common::Tmp::new("audit-broken").expect("建临时目录");
    {
        let mut log = Log::open(broken.path()).expect("开事件流");
        // 转移口缺来源端点 ⇒ 账户净流多出一笔，产生面没有对应 ⇒ 不平。
        let transfer = ledger_event(1, "transfer", "粮", 2, "", "仓");
        log.append(&transfer).expect("写转移口账行");
    }
    let audit = Audit::new(broken.path());
    assert_matches!(
        audit.check_conservation(0, 2),
        Err(Error::Audit {
            why: Reconcile::NotConserved
        })
    );
}

/// 缺 `events.jsonl` 时守恒对账 fail-closed，不得当成空账成功。
#[test]
fn conservation_missing_events_is_rejected() {
    let tmp = common::Tmp::new("audit-missing-events").expect("建临时目录");
    let audit = Audit::new(tmp.path());
    assert_matches!(
        audit.check_conservation(0, 1),
        Err(Error::Audit {
            why: Reconcile::BadRow { field }
        }) if field == "events.jsonl"
    );
}

/// 守恒不平的错误面只由审计模块产出（经济侧 / 一致性侧零命中）。
#[test]
fn conservation_error_face_is_unique() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for name in ["src/mech/economy.rs", "src/mech/consistency.rs"] {
        let path = root.join(name);
        if !path.exists() {
            continue;
        }
        let text = std::fs::read_to_string(&path).expect("读源文件");
        assert!(
            !text.contains("NotConserved"),
            "{name} 不得产出守恒不平的错误面"
        );
    }
    let audit = std::fs::read_to_string(root.join("src/mech/audit.rs")).expect("读审计源文件");
    assert!(
        audit.contains("NotConserved"),
        "守恒不平的错误面在审计模块产出"
    );
}

/// 回滚 kind 表外 ⇒ `Err(UnknownRollbackKind)`；回滚未留痕 ⇒ `Err(SilentRollback)`。
#[test]
fn rollback_kind_gate_and_silent_rollback() {
    let tmp = common::Tmp::new("audit-rollback").expect("建临时目录");
    let mut audit = Audit::new(tmp.path());

    assert_matches!(
        audit.rollback_entry(1, "世界", "not_a_kind", "表外 kind"),
        Err(Error::Audit {
            why: Reconcile::UnknownRollbackKind { kind }
        }) if kind == "not_a_kind"
    );

    let row = audit
        .rollback_entry(1, "世界", "fork", "回滚缘由")
        .expect("落回滚留痕行");
    assert_eq!(row.round, 1);
    assert_eq!(row.target, "世界");
    assert_eq!(row.kind, "fork");

    let booked = vec![Action {
        target: "世界".to_string(),
        kind: "fork".to_string(),
    }];
    assert!(audit.check_rollback(1, &booked).is_ok(), "已留痕的动作放行");

    let silent = vec![Action {
        target: "井底".to_string(),
        kind: "fork".to_string(),
    }];
    assert_matches!(
        audit.check_rollback(1, &silent),
        Err(Error::Audit {
            why: Reconcile::SilentRollback
        })
    );
}
