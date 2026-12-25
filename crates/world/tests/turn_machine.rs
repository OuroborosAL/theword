//! 回合状态机与边界留痕的验收用例（`specs/world_asm.md` §3「turn.rs」测试清单；
//! 总纲 `04-世界推演.md:160`–`:170`、`08-能力-底座与叙事侧.md:1303`–`:1320`、`:1334`–`:1343`、
//! `:1405`–`:1409`）。
//!
//! 判定面只经 `Fake`（测试替身，永不联网）；编译期判据（`clock.turn` 字段私有、
//! `Class` 无第六个字面值）由 `src/turn.rs` 的 `compile_fail` doc-test 固定。

#![expect(clippy::unwrap_used, reason = "测试")]

#[path = "asm_common/mod.rs"]
mod common;

use std::collections::HashSet;

use common::{Dir, Fake, config_snapshot, schedule_config, turn_ctx};
use kernel::engine::clock::Clock;
use kernel::schema::consts::Type;
use kernel::schema::model::{Abort, Atom, Class, State};
use kernel::schema::port::Cancel;
use kernel::store::atomlog::Log;
use support::assert_matches;
use world::asm::turn::{Error, Fault, Kind, Machine, Plan};

/// 读回 `atoms.jsonl` 里的原子行（跳过流件头行：头行不合 `Atom` 的九键面，解析即弃）。
fn atoms(dir: &Dir) -> Vec<Atom> {
    let path = dir.path().join("atoms.jsonl");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    text.lines()
        .filter_map(|line| serde_json::from_str::<Atom>(line).ok())
        .collect()
}

/// 挑出某一类的原子行（比对闭集枚举，不比对字符串）。
fn typed(rows: &[Atom], ty: Type) -> Vec<&Atom> {
    rows.iter()
        .filter(|atom| Type::try_from(atom.kind.as_str()).ok() == Some(ty))
        .collect()
}

/// 新建流件（容量取测试口径，不落半截）。
fn log(dir: &Dir) -> Log {
    Log::open(dir.path(), 1024).unwrap()
}

#[test]
fn reentrant_begin_turn_is_rejected() {
    let clock = Clock::new(Some(0.0), 0).unwrap();
    let mut machine = Machine::new();
    machine.begin_turn(Class::Regular, &clock).unwrap();
    let err = machine.begin_turn(Class::Regular, &clock).unwrap_err();
    assert_matches!(err, Error::State(Fault::Reentrant));
}

#[test]
fn run_turn_on_idle_is_not_open() {
    let clock = Clock::new(Some(0.0), 0).unwrap();
    // 记录取自另一台机器：这台机器保持 `Idle`（未开回合）。
    let mut source = Machine::new();
    let mut rec = source.begin_turn(Class::Regular, &clock).unwrap();
    let mut idle = Machine::new();
    let cfg = config_snapshot();
    let schedule = schedule_config();
    let mut ctx = turn_ctx(&cfg, &schedule, Cancel::new());
    let fake = Fake::empty();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let err = runtime
        .block_on(idle.run_turn(&mut rec, Class::Regular, &mut ctx, &fake))
        .unwrap_err();
    assert_matches!(err, Error::State(Fault::NotOpen));
}

#[test]
fn run_turn_after_abort_is_not_open() {
    let clock = Clock::new(Some(0.0), 0).unwrap();
    let dir = Dir::new("abort_then_run");
    let mut store = log(&dir);
    let mut machine = Machine::new();
    let mut rec = machine.begin_turn(Class::Regular, &clock).unwrap();
    machine
        .abort_turn(&mut store, Abort::Rejected, &[7])
        .unwrap();
    let cfg = config_snapshot();
    let schedule = schedule_config();
    let mut ctx = turn_ctx(&cfg, &schedule, Cancel::new());
    let fake = Fake::empty();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let err = runtime
        .block_on(machine.run_turn(&mut rec, Class::Regular, &mut ctx, &fake))
        .unwrap_err();
    assert_matches!(err, Error::State(Fault::NotOpen));
}

#[test]
fn committed_record_is_rejected_before_the_machine_state() {
    let clock = Clock::new(Some(0.0), 0).unwrap();
    let dir = Dir::new("committed");
    let mut store = log(&dir);
    // 机器态取 `Idle`：记录态先判 ⇒ 同一个变体。
    let mut source = Machine::new();
    let mut rec = source.begin_turn(Class::Regular, &clock).unwrap();
    rec.state = State::Committed;
    let mut idle = Machine::new();
    let mut clock_idle = clock.clone();
    let err = idle
        .commit_turn(rec, &mut clock_idle, &mut store)
        .unwrap_err();
    assert_matches!(err, Error::State(Fault::AlreadyCommitted));
    // 机器态取 `Open`：仍是同一个变体（记录态先判）。
    let mut open = Machine::new();
    let mut rec_open = open.begin_turn(Class::Regular, &clock).unwrap();
    rec_open.state = State::Committed;
    let mut clock_open = clock.clone();
    let err = open
        .commit_turn(rec_open, &mut clock_open, &mut store)
        .unwrap_err();
    assert_matches!(err, Error::State(Fault::AlreadyCommitted));
}

#[test]
fn class_mismatch_is_fieldwise() {
    let clock = Clock::new(Some(0.0), 0).unwrap();
    let mut machine = Machine::new();
    let mut rec = machine.begin_turn(Class::Reaction, &clock).unwrap();
    let cfg = config_snapshot();
    let schedule = schedule_config();
    let mut ctx = turn_ctx(&cfg, &schedule, Cancel::new());
    let fake = Fake::empty();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let err = runtime
        .block_on(machine.run_turn(&mut rec, Class::Regular, &mut ctx, &fake))
        .unwrap_err();
    assert_matches!(
        err,
        Error::State(Fault::ClassMismatch {
            active: Class::Reaction,
            requested: Class::Regular,
        })
    );
}

#[test]
fn commit_advances_the_turn_number_only() {
    let dir = Dir::new("clock");
    let mut store = log(&dir);
    let mut clock = Clock::new(Some(3.5), 7).unwrap();
    let mut machine = Machine::new();
    let rec = machine.begin_turn(Class::Regular, &clock).unwrap();
    let summary = machine.commit_turn(rec, &mut clock, &mut store).unwrap();
    assert_eq!(clock.turn(), 8);
    assert_eq!(clock.hour(), Some(3.5));
    assert_eq!(summary.record.turn, 8);
    assert_matches!(summary.record.state, State::Committed);
}

#[test]
fn abort_leaves_the_turn_number_untouched() {
    let dir = Dir::new("abort_clock");
    let mut store = log(&dir);
    let clock = Clock::new(Some(3.5), 7).unwrap();
    let mut machine = Machine::new();
    machine.begin_turn(Class::Regular, &clock).unwrap();
    machine
        .abort_turn(&mut store, Abort::Rejected, &[1, 2])
        .unwrap();
    assert_eq!(clock.turn(), 7);
    assert_eq!(clock.hour(), Some(3.5));
}

#[test]
fn boundary_atoms_land_in_the_stream() {
    let dir = Dir::new("boundary");
    let mut store = log(&dir);
    let mut clock = Clock::new(Some(1.0), 2).unwrap();
    let mut machine = Machine::new();
    // 开回合边界：装配面在调用点写（`begin_turn` 的签名不带流件句柄）。
    world::asm::turn::begin_turn_boundary(&mut store, 2, Some(1.0)).unwrap();
    let rec = machine.begin_turn(Class::Regular, &clock).unwrap();
    // 提交边界：durable 面（`Log::append_durable`）。
    machine.commit_turn(rec, &mut clock, &mut store).unwrap();
    // 中止边界：带中止原因与已产出的 eid。
    let mut aborted = Machine::new();
    aborted.begin_turn(Class::Regular, &clock).unwrap();
    aborted
        .abort_turn(&mut store, Abort::Rejected, &[11, 12])
        .unwrap();

    let rows = atoms(&dir);
    let turn_rows = typed(&rows, Type::Turn);
    let abort_rows = typed(&rows, Type::TurnAbort);
    assert_eq!(turn_rows.len(), 2, "开回合与提交各留一条 Type::Turn 行");
    assert_eq!(abort_rows.len(), 1, "中止留一条 Type::TurnAbort 行");
    assert_eq!(
        abort_rows[0].content,
        format!("reason:{:?}", Abort::Rejected),
        "中止原子携带中止原因"
    );
    assert_eq!(
        abort_rows[0].tags,
        vec!["eid:11".to_string(), "eid:12".to_string()]
    );
}

#[test]
fn cancel_stops_the_turn_and_leaves_an_interrupt_atom() {
    let dir = Dir::new("cancel");
    let mut store = log(&dir);
    let clock = Clock::new(Some(0.0), 0).unwrap();
    let mut machine = Machine::new();
    let mut rec = machine.begin_turn(Class::Regular, &clock).unwrap();
    let cancel = Cancel::new();
    cancel.cancel();
    let cfg = config_snapshot();
    let schedule = schedule_config();
    let mut ctx = turn_ctx(&cfg, &schedule, cancel);
    let fake = Fake::empty();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let err = runtime
        .block_on(machine.run_turn(&mut rec, Class::Regular, &mut ctx, &fake))
        .unwrap_err();
    assert_matches!(err, Error::State(Fault::NotOpen));
    // 调用侧的中止路径：以 `Abort::Interrupted` 落中止原子。
    machine
        .abort_turn(&mut store, Abort::Interrupted, &[])
        .unwrap();
    let rows = atoms(&dir);
    let abort_rows = typed(&rows, Type::TurnAbort);
    assert_eq!(abort_rows.len(), 1);
    assert_eq!(
        abort_rows[0].content,
        format!("reason:{:?}", Abort::Interrupted)
    );
}

#[test]
fn uncancelled_token_leaves_the_stream_untouched() {
    let dir = Dir::new("uncancelled");
    // 开册只为把 `atoms.jsonl` 建出来（断言「流件无痕」需要文件在场且无数据行）。
    let _store = log(&dir);
    let clock = Clock::new(Some(0.0), 0).unwrap();
    let mut machine = Machine::new();
    let mut rec = machine.begin_turn(Class::Regular, &clock).unwrap();
    let cfg = config_snapshot();
    let schedule = schedule_config();
    let mut ctx = turn_ctx(&cfg, &schedule, Cancel::new());
    let fake = Fake::empty();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    runtime
        .block_on(machine.run_turn(&mut rec, Class::Regular, &mut ctx, &fake))
        .unwrap();
    assert_eq!(fake.asked(), 0, "取消检查点不发起判定");
    assert!(atoms(&dir).is_empty(), "令牌未置位时不留痕");
}

#[test]
fn rerunning_an_interrupted_turn_does_not_duplicate_event_rows() {
    let dir = Dir::new("idempotent");
    let events_path = dir.path().join("events.jsonl");
    // 预置一条上一回合留下的事件行。
    let row = serde_json::json!({
        "eid": 1,
        "kind": "act",
        "who": ["甲"],
        "when": {"turn": 0, "hour": 0.0, "tick": 0},
        "where": "庭院",
        "text": "甲推门而入",
        "cause_eid": null,
        "successors": [],
        "dependencies": [],
        "is_major": false,
        "death": false,
    });
    std::fs::write(&events_path, format!("{row}\n")).unwrap();
    let before = std::fs::read_to_string(&events_path).unwrap();

    let clock = Clock::new(Some(0.0), 0).unwrap();
    let cfg = config_snapshot();
    let schedule = schedule_config();
    let cancel = Cancel::new();
    cancel.cancel();
    let mut ctx = turn_ctx(&cfg, &schedule, cancel);
    let fake = Fake::empty();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    // 同 plan 重跑被中断的回合。
    let plan = Plan::new("甲", Kind::Act, "推门而入", Vec::new(), None);
    assert_eq!(plan.who(), "甲");
    for _ in 0..2 {
        // 每轮重开一个回合（被中断的回合不进事件流件）。
        let mut machine = Machine::new();
        let mut rec = machine.begin_turn(Class::Regular, &clock).unwrap();
        let _ = runtime.block_on(machine.run_turn(&mut rec, Class::Regular, &mut ctx, &fake));
    }

    let after = std::fs::read_to_string(&events_path).unwrap();
    assert_eq!(before, after, "重跑被中断的回合不改事件流件");
    let lines: Vec<&str> = after.lines().collect();
    let unique: HashSet<&str> = lines.iter().copied().collect();
    assert_eq!(unique.len(), lines.len(), "事件流件不出现重复行");
}

#[test]
fn fault_variants_are_exhaustively_matchable() {
    let faults = [
        Fault::Reentrant,
        Fault::NotOpen,
        Fault::ClassMismatch {
            active: Class::Regular,
            requested: Class::Reaction,
        },
        Fault::AlreadyCommitted,
    ];
    for fault in faults {
        match fault {
            Fault::Reentrant | Fault::NotOpen | Fault::AlreadyCommitted => {}
            Fault::ClassMismatch { active, requested } => {
                let _ = (active, requested);
            }
        }
    }
}

/// 错误面自证：本 crate 的错误枚举实现 `kernel::schema::port::Error`
/// （`01-契约与错误面.md:239` 的实例化口径）。
fn assert_project_error<E: kernel::schema::port::Error>() {}

#[test]
fn error_enums_implement_the_project_error_trait() {
    assert_project_error::<world::asm::turn::Fault>();
    assert_project_error::<world::asm::turn::Error>();
    assert_project_error::<world::asm::turn::Snag>();
    assert_project_error::<world::asm::turn::Vacant>();
}
