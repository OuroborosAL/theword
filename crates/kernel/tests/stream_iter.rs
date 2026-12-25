//! 流件严格读的判据测试：逐条产出原子、坏行返回 `Err` 且 `byte_offset` 指回原位置。
//!
//! 全部在临时目录内做：不触网、不触真实 run 目录。

#![expect(
    clippy::unwrap_used,
    reason = "测试允许 unwrap；生产面由 workspace lints 拒绝"
)]

use std::io::Write;
use std::path::PathBuf;

use kernel::schema::model::{Atom, When};
use kernel::store::atomlog::Log;
use kernel::store::{Error, Why};
use support::assert_matches;

/// 唯一临时目录（每次调用一个新目录）。
fn temp_dir(tag: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "kernel-store-stream-iter-{tag}-{}-{stamp}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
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

#[test]
fn 逐条产出原子() {
    let dir = temp_dir("rows");
    let mut log = Log::open(&dir, 64).unwrap();
    for i in 0..3 {
        log.append(&atom(&format!("a{i}"))).unwrap();
    }
    let rows: Vec<Atom> = log.iter().map(|row| row.unwrap()).collect();
    assert_eq!(rows.len(), 3, "逐条产出三条原子");
    for (index, row) in rows.iter().enumerate() {
        let aid = i64::try_from(index + 1).unwrap();
        assert_eq!(row.aid, aid, "aid 升序");
        assert_eq!(row.content, format!("a{index}"));
    }
}

#[test]
fn 坏行返回_err_且_byte_offset_指回原位置() {
    let dir = temp_dir("badrow");
    let mut log = Log::open(&dir, 64).unwrap();
    for i in 0..3 {
        log.append(&atom(&format!("a{i}"))).unwrap();
    }
    let path = dir.join("atoms.jsonl");
    let before = std::fs::metadata(&path).unwrap().len();

    // 注入一行坏字节（JSON 坏）。
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(&path)
        .unwrap();
    file.write_all(b"{ this is not json\n").unwrap();
    file.flush().unwrap();
    drop(file);

    let mut good = 0usize;
    let mut failure: Option<Error> = None;
    for row in log.iter() {
        match row {
            Ok(_) => good += 1,
            Err(err) => {
                failure = Some(err);
                break;
            }
        }
    }
    assert_eq!(good, 3, "坏行之前的三条应逐条产出");
    let err = failure.unwrap();
    let expected = usize::try_from(before).unwrap();
    assert_matches!(
        err,
        // `path` 不在本用例的判据内（跨 crate 的 `#[non_exhaustive]` 闭集，故用 `..`）。
        Error::AtomLogCorrupt { byte_offset, line, why, .. }
            if byte_offset == expected && line == 5 && why == Why::NotJson
    );
}

#[test]
fn 严格口_fail_closed_恢复读跳过坏行并计数() {
    let dir = temp_dir("lenient");
    let mut log = Log::open(&dir, 64).unwrap();
    for i in 0..3 {
        log.append(&atom(&format!("a{i}"))).unwrap();
    }
    let path = dir.join("atoms.jsonl");
    let before = std::fs::metadata(&path).unwrap().len();
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(&path)
        .unwrap();
    file.write_all(b"{ this is not json\n").unwrap();
    file.flush().unwrap();
    drop(file);

    // 恢复读：坏行被跳过并计数，首个坏字节偏移指回该行行首。
    let (rows, report) = log.scan_lenient();
    assert_eq!(rows.len(), 3, "恢复读跳过坏行");
    assert_eq!(report.corrupt, 1, "坏行恰一处");
    assert_eq!(report.scanned, 4, "数据行数含坏行");
    assert_eq!(
        report.first_bad_byte_offset,
        Some(usize::try_from(before).unwrap()),
        "首个坏字节偏移指回该行行首"
    );
    // 严格口不变：仍在首行坏处返回 `Err`。
    let mut failure = None;
    for row in log.iter() {
        if let Err(err) = row {
            failure = Some(err);
            break;
        }
    }
    assert!(failure.is_some(), "严格口必须 fail-closed");
}
