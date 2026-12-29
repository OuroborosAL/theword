//! 事件流件无头行：首行即使是坏的 JSON 对象也必须按数据行处理，不得被当成头行吞掉。

#![expect(
    clippy::unwrap_used,
    reason = "测试允许 unwrap；生产面由 workspace lints 拒绝"
)]

use std::path::PathBuf;

use kernel::schema::model::{Event, When};
use kernel::store::Error;
use kernel::store::eventlog::Log;
use support::assert_matches;

fn temp_dir(tag: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "kernel-eventlog-first-row-{tag}-{}-{stamp}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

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

#[test]
fn first_data_row_is_not_skipped_as_header() {
    let dir = temp_dir("keep-first");
    let mut log = Log::open(&dir).unwrap();
    log.append(&event("first")).unwrap();
    log.append(&event("second")).unwrap();
    let rows: Vec<Event> = log.iter().map(|row| row.unwrap()).collect();
    assert_eq!(rows.len(), 2, "无头行时两条数据行都应读出");
    assert_eq!(rows[0].text, "first");
    assert_eq!(rows[1].text, "second");
}

#[test]
fn invalid_first_object_row_is_corrupt_not_header() {
    let dir = temp_dir("bad-first");
    let path = dir.join("events.jsonl");
    std::fs::write(&path, "{\"not\":\"an-event\"}\n").unwrap();
    let log = Log::open_readonly(&dir).unwrap_err();
    assert_matches!(log, Error::EventLogCorrupt { .. });

    let opened = Log::open(&dir);
    assert!(opened.is_err(), "坏的首行不得被当成头行而开册成功");
}
