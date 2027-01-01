//! 恢复读口径（§11.4.11）：坏行跳过并计数、严格口仍 fail-closed、诊断面与恢复读同口径。
//!
//! - 注入 1 行坏字节后 `scan_lenient()` 返回 (n-1 条, corrupt == 1, first_bad_byte_offset ==
//!   该行偏移)，且降级账恰一条 `store.corrupt_row`；
//! - 同文件 `iter()` 仍在首行坏处返回 `Err(Error::*Corrupt { .. })`（严格口 fail-closed）；
//! - 诊断面与恢复读口径一致：坏件只报告（`corrupt == 1`、`first_bad_byte_offset` 指到该行），
//!   文件字节不被改动（前后长度与 sha256 不变）。
//!
//! 全部在临时目录内做：不触网、不触真实 run 目录。

#![expect(
    clippy::unwrap_used,
    reason = "测试允许 unwrap；生产面由 workspace lints 拒绝"
)]

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use kernel::schema::model::{Atom, Event, When};
use kernel::schema::port::{Ctx, Kind, Loud, Sink};
use support::assert_matches;

use kernel::store::Error;
use kernel::store::atomlog::Log as Atoms;
use kernel::store::diagnostics;
use kernel::store::eventlog::Log as Events;

/// 唯一临时目录（每次调用一个新目录）。
fn temp_dir(tag: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "kernel-store-scan-lenient-{tag}-{}-{stamp}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// 记录降级记账的假 Sink（生产面注入的账本在测试里换成它）。
#[derive(Default)]
struct Recorder {
    /// 已记的 `(kind, note)` 明细。
    seen: Arc<Mutex<Vec<(Kind, String)>>>,
}

impl Sink for Recorder {
    fn degrade(&mut self, kind: Kind, _ctx: Ctx<'_>, note: &str) {
        self.seen.lock().unwrap().push((kind, note.to_string()));
    }

    fn drop_item(&mut self, kind: Kind, _ctx: Ctx<'_>, note: &str) {
        self.seen.lock().unwrap().push((kind, note.to_string()));
    }

    fn tick(&mut self, _kind: Kind, _n: u64) {}

    fn fail(&mut self, kind: Kind, _ctx: Ctx<'_>, note: &str) -> Loud {
        self.seen.lock().unwrap().push((kind, note.to_string()));
        Loud {
            kind,
            note: note.to_string(),
        }
    }
}

/// 造一个原子（`aid` 由发号给出，入参值不参与发号）。
fn atom(content: &str) -> Atom {
    Atom {
        aid: 0,
        kind: "fact".to_string(),
        who: "tester".to_string(),
        when: When {
            turn: 1,
            hour: Some(1.0),
            tick: 0,
            day: None,
        },
        r#where: "here".to_string(),
        content: content.to_string(),
        prev: None,
        evidence: Vec::new(),
        tags: Vec::new(),
    }
}

/// 造一个事件（`eid` 由发号给出，入参值不参与发号）。
fn event(text: &str) -> Event {
    Event {
        eid: 0,
        kind: "act".to_string(),
        who: vec!["阿明".to_string()],
        when: When {
            turn: 1,
            hour: Some(1.0),
            tick: 0,
            day: None,
        },
        r#where: "here".to_string(),
        text: text.to_string(),
        cause_eid: None,
        successors: Vec::new(),
        dependencies: Vec::new(),
        is_major: Some(false),
        death: Some(false),
    }
}

/// 往流件尾部注入一行坏字节（JSON 截断），返回该坏行的行首字节偏移。
fn inject_bad_row(path: &std::path::Path) -> usize {
    let before = std::fs::read(path).unwrap();
    let offset = before.len();
    let mut with_bad = before;
    with_bad.extend_from_slice(b"{\"aid\":3,\"broken\"\n");
    std::fs::write(path, &with_bad).unwrap();
    offset
}

#[test]
fn 原子流件注入坏行_恢复读跳过并计数且严格口仍失败() {
    let dir = temp_dir("atoms");
    let mut log = Atoms::open(&dir, 64).unwrap();
    log.append(&atom("a0")).unwrap();
    log.append(&atom("a1")).unwrap();

    let path = dir.join("atoms.jsonl");
    let bad_offset = inject_bad_row(&path);

    // 恢复读：坏行被跳过并计数，首个坏字节偏移指到该行。
    let (rows, report) = log.scan_lenient();
    assert_eq!(rows.len(), 2, "两条良好行仍被恢复读收下");
    assert_eq!(report.corrupt, 1, "坏行恰一处");
    assert_eq!(report.first_bad_byte_offset, Some(bad_offset));
    assert_eq!(report.scanned, 3, "扫描行数含坏行");

    // 严格口 fail-closed：仍在首行坏处返回 Err。
    let err = log
        .iter()
        .collect::<Result<Vec<Atom>, Error>>()
        .unwrap_err();
    assert_matches!(err, Error::AtomLogCorrupt { .. });
}

#[test]
fn 事件流件注入坏行_恢复读跳过并计数且降级账恰一条() {
    let dir = temp_dir("events");
    let seen: Arc<Mutex<Vec<(Kind, String)>>> = Arc::new(Mutex::new(Vec::new()));
    let sink: Box<dyn Sink> = Box::new(Recorder {
        seen: Arc::clone(&seen),
    });
    let mut log = Events::open_with_sink(&dir, sink).unwrap();
    log.append(&event("e0")).unwrap();
    log.append(&event("e1")).unwrap();

    let path = dir.join("events.jsonl");
    let bad_offset = inject_bad_row(&path);

    // 恢复读：坏行被跳过并计数，首个坏字节偏移指到该行。
    let (rows, report) = log.scan_lenient();
    assert_eq!(rows.len(), 2, "两条良好行仍被恢复读收下");
    assert_eq!(report.corrupt, 1, "坏行恰一处");
    assert_eq!(report.first_bad_byte_offset, Some(bad_offset));

    // 降级账：恰一条 `store_corrupt_row`。
    let entries = seen.lock().unwrap();
    assert_eq!(entries.len(), 1, "降级账恰一条");
    assert_eq!(entries[0].0, Kind::StoreCorruptRow);
    assert_eq!(entries[0].1, "store.corrupt_row");

    // 严格口 fail-closed：仍在首行坏处返回 Err。
    let err = log
        .iter()
        .collect::<Result<Vec<Event>, Error>>()
        .unwrap_err();
    assert_matches!(err, Error::EventLogCorrupt { .. });
}

#[test]
fn 事件流件回放闸置位时写入被拒_且撤闸后可恢复() {
    let dir = temp_dir("readonly");
    let mut log = Events::open(&dir).unwrap();
    log.append(&event("e0")).unwrap();

    // 回放闸：置位期间 append 一律被拒（`Error::EventLogReadonly` 可恢复）。
    log.set_readonly(true);
    let err = log.append(&event("e1")).unwrap_err();
    assert_matches!(err, Error::EventLogReadonly);
    assert_eq!(
        std::fs::read_to_string(dir.join("events.jsonl"))
            .unwrap()
            .lines()
            .count(),
        1,
        "被拒的写入零改动（流件行数不变）"
    );

    // 撤闸后继续写：可恢复。
    log.set_readonly(false);
    assert_eq!(log.append(&event("e1")).unwrap(), 2);
}

#[test]
fn 诊断面与恢复读口径一致_坏件只报告且文件字节不被改动() {
    let dir = temp_dir("diagnostics");
    let mut log = Events::open(&dir).unwrap();
    log.append(&event("e0")).unwrap();

    let path = dir.join("events.jsonl");
    let bad_offset = inject_bad_row(&path);
    let corrupted = std::fs::read(&path).unwrap();
    let digest_before = kernel::schema::model::Digest::of_bytes(&corrupted);

    // 诊断面：只报告，不删除、不改写。
    let reports = diagnostics::scan_run_dir(&dir).unwrap();
    let report = reports
        .iter()
        .find_map(|(name, report)| {
            if *name == "events" {
                Some(*report)
            } else {
                None
            }
        })
        .unwrap();
    assert_eq!(report.corrupt, 1, "诊断面与恢复读同口径");
    assert_eq!(report.first_bad_byte_offset, Some(bad_offset));

    // 恢复读：与诊断面同口径，且不改文件字节。
    let (rows, report) = log.scan_lenient();
    assert_eq!(rows.len(), 1);
    assert_eq!(report.corrupt, 1);
    assert_eq!(report.first_bad_byte_offset, Some(bad_offset));

    let after = std::fs::read(&path).unwrap();
    assert_eq!(after.len(), corrupted.len(), "文件长度未被改动");
    assert_eq!(
        kernel::schema::model::Digest::of_bytes(&after),
        digest_before,
        "文件内容未被改动"
    );
}

#[test]
fn 诊断面_缺失或非目录_run_dir_失败_空目录缺流件仍成功() {
    let missing = std::env::temp_dir().join(format!(
        "kernel-store-scan-missing-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    assert!(!missing.exists());
    let err = diagnostics::scan_run_dir(&missing).unwrap_err();
    assert_matches!(err, diagnostics::Error::Io { .. });

    let dir = temp_dir("not-a-dir");
    let file = dir.join("not-a-run-dir");
    std::fs::write(&file, b"x").unwrap();
    let err = diagnostics::scan_run_dir(&file).unwrap_err();
    assert_matches!(err, diagnostics::Error::Io { .. });

    let empty = temp_dir("empty-run-dir");
    let reports = diagnostics::scan_run_dir(&empty).unwrap();
    assert!(
        reports.is_empty(),
        "existing empty run_dir may omit missing streams"
    );
}

#[test]
fn truncate_through_eid_and_aid_drops_later_rows() {
    let dir = temp_dir("truncate-cut");
    let mut events = Events::open(&dir).unwrap();
    events.append(&event("one")).unwrap();
    events.append(&event("two")).unwrap();
    events.append(&event("three")).unwrap();
    events.truncate_through_eid(1).unwrap();
    assert_eq!(events.next_eid(), 2);
    drop(events);
    let reopened = Events::open(&dir).unwrap();
    let (rows, report) = reopened.scan_lenient();
    assert_eq!(report.corrupt, 0);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].eid, 1);
    assert_eq!(rows[0].text, "one");

    let mut atoms = Atoms::open(&dir, 64).unwrap();
    atoms.append(&atom("a1")).unwrap();
    atoms.append(&atom("a2")).unwrap();
    atoms.append(&atom("a3")).unwrap();
    atoms.truncate_through_aid(1).unwrap();
    assert_eq!(atoms.next_aid(), 2);
    drop(atoms);
    let atoms = Atoms::open(&dir, 64).unwrap();
    let (kept, atom_report) = atoms.scan_lenient();
    assert_eq!(atom_report.corrupt, 0);
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].aid, 1);
}

#[test]
fn 诊断面_事件流首行坏行计入损坏() {
    let dir = temp_dir("events-first-bad");
    let path = dir.join("events.jsonl");
    std::fs::write(&path, b"{\"not\":\"an-event\"}\n").unwrap();
    let reports = diagnostics::scan_run_dir(&dir).unwrap();
    let report = reports
        .iter()
        .find_map(|(name, report)| {
            if *name == "events" {
                Some(*report)
            } else {
                None
            }
        })
        .expect("events report");
    assert_eq!(report.scanned, 1);
    assert_eq!(report.corrupt, 1);
    assert_eq!(report.first_bad_byte_offset, Some(0));
}
