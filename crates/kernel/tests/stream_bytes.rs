//! 流件落盘字节（§11.4.10 / §11.4.11）：落盘字节与冻结件逐字节相等、重开后编号单调。
//!
//! - `events.jsonl` 落盘字节与冻结件逐字节相等；重开后 `eid` 单调；
//! - 原子流件落盘字节与冻结件逐字节相等；`append_durable` 后重开行数不小于写入行数、
//!   `aid` 单调；
//! - 状态原子行（`type="state"`、`who`、`content`）与冻结件逐字节相等。
//!
//! 冻结件是**仓内字面量**（不联网取样）：键序、空白、数字与转义逐字节钉死；
//! 字节序单源仍是 L1 `kernel::schema::value::canonical_json`（本测试只比对结果字节）。
//!
//! 全部在临时目录内做：不触网、不触真实 run 目录。

#![expect(
    clippy::unwrap_used,
    reason = "测试允许 unwrap；生产面由 workspace lints 拒绝"
)]

use std::path::PathBuf;
use std::sync::Arc;

use kernel::schema::model::{Atom, Event, When};
use kernel::schema::value::canonical_json;

use kernel::store::atomlog::{Log as Atoms, Stream};
use kernel::store::eventlog::{Log as Events, Null, is_null_event};
use kernel::store::state::Store as State;

/// 事件数据行的冻结字节（canonical 序：键按码点升序、无空白、非 ASCII 原样）。
///
/// `eid` 是发号给出的（从 1 起），故冻结件把发到的号写死。
const FROZEN_EVENT_ROW_1: &str = concat!(
    r#"{"cause_eid":null,"death":false,"dependencies":[],"eid":1,"is_major":false,"#,
    r#""kind":"act","successors":[],"text":"e0","#,
    r#""when":{"hour":1.0,"tick":0,"turn":1},"where":"here","who":["阿明"]}"#
);

/// 事件数据行的冻结字节（第二条）。
const FROZEN_EVENT_ROW_2: &str = concat!(
    r#"{"cause_eid":null,"death":false,"dependencies":[],"eid":2,"is_major":false,"#,
    r#""kind":"act","successors":[],"text":"e1","#,
    r#""when":{"hour":1.0,"tick":0,"turn":1},"where":"here","who":["阿明"]}"#
);

/// 原子数据行的冻结字节（canonical 序同上；`type` 是 `kind` 的落盘名）。
const FROZEN_ATOM_ROW_1: &str = concat!(
    r#"{"aid":1,"content":"a0","evidence":[],"prev":null,"tags":[],"#,
    r#""type":"fact","when":{"hour":1.0,"tick":0,"turn":1},"where":"here","who":"tester"}"#
);

/// 原子数据行的冻结字节（第二条）。
const FROZEN_ATOM_ROW_2: &str = concat!(
    r#"{"aid":2,"content":"a1","evidence":[],"prev":null,"tags":[],"#,
    r#""type":"fact","when":{"hour":1.0,"tick":0,"turn":1},"where":"here","who":"tester"}"#
);

/// 唯一临时目录（每次调用一个新目录）。
fn temp_dir(tag: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "kernel-store-stream-bytes-{tag}-{}-{stamp}",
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

/// 取流件的数据行（原子流件有首行头行，事件流件没有）。
fn data_rows(path: &std::path::Path, skip_header: bool) -> Vec<String> {
    let text = std::fs::read_to_string(path).unwrap();
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    if skip_header {
        lines.remove(0);
    }
    lines
}

#[test]
fn 空事件判据_未发号即空事件() {
    // 空事件单例（规格 §3 `eventlog.rs` 的 `Null` / `is_null_event`）。
    assert_eq!(Null::EID, "NULL_EVENT");
    assert!(
        is_null_event(&event("e0")),
        "入参 eid 不参与发号（发号前的事件 eid 为 0）⇒ 是空事件"
    );
    let mut issued = event("e0");
    issued.eid = 1;
    assert!(!is_null_event(&issued), "已发号的事件不是空事件");
}

#[test]
fn 事件流件落盘字节与冻结件逐字节相等() {
    let dir = temp_dir("events-bytes");
    let mut log = Events::open(&dir).unwrap();
    assert_eq!(log.append(&event("e0")).unwrap(), 1);
    assert_eq!(log.append(&event("e1")).unwrap(), 2);

    // 事件流件无头行：整档字节即数据行字节。
    let expected = format!("{FROZEN_EVENT_ROW_1}\n{FROZEN_EVENT_ROW_2}\n");
    let actual = std::fs::read(dir.join("events.jsonl")).unwrap();
    assert_eq!(
        actual,
        expected.as_bytes(),
        "events.jsonl 落盘字节与冻结件逐字节相等"
    );
}

#[test]
fn 事件流件重开后编号单调() {
    let dir = temp_dir("events-reopen");
    {
        let mut log = Events::open(&dir).unwrap();
        log.append(&event("e0")).unwrap();
        log.append(&event("e1")).unwrap();
    }
    let mut log = Events::open(&dir).unwrap();
    assert_eq!(log.next_eid(), 3, "重开后的水位接在既有最大 eid 之后");
    assert_eq!(log.append(&event("e2")).unwrap(), 3, "重开后 eid 单调");
    assert_eq!(log.next_eid(), 4);
}

#[test]
fn 原子流件落盘字节与冻结件逐字节相等且重开后行数不减() {
    let dir = temp_dir("atoms-bytes");
    {
        let mut log = Atoms::open(&dir, 64).unwrap();
        log.append(&atom("a0")).unwrap();
        log.append_durable(&atom("a1")).unwrap();
    }
    // 原子流件首行是头行（含墙钟），冻结件比对的是数据行。
    let rows = data_rows(&dir.join("atoms.jsonl"), true);
    assert_eq!(rows.len(), 2, "durable 面写完的行数");
    assert_eq!(rows[0], FROZEN_ATOM_ROW_1);
    assert_eq!(rows[1], FROZEN_ATOM_ROW_2);

    // 重开：行数不小于写入行数，aid 单调。
    let log = Atoms::open(&dir, 64).unwrap();
    let reopened = data_rows(&dir.join("atoms.jsonl"), true);
    assert!(reopened.len() >= 2, "重开后行数不小于写入行数");
    assert_eq!(reopened, rows, "重开后行数与字节面不变");
    assert_eq!(log.next_aid(), 3, "重开后的 aid 单调");
}

#[test]
fn 状态原子行与冻结件逐字节相等() {
    let dir = temp_dir("state-bytes");
    let stream = Arc::new(Stream::open(&dir).unwrap());
    let mut store = State::open(&dir, stream).unwrap();
    store
        .write_entry("k1", &serde_json::json!(1), "tester")
        .unwrap();

    // 状态原子落在原子流件里（首行是头行）。
    let rows = data_rows(&dir.join("atoms.jsonl"), true);
    assert_eq!(rows.len(), 1, "状态原子一条");
    let row = rows[0].clone();

    // 逐字节：状态原子行本身就是 canonical 字节（重新序列化逐字节相等）。
    let value: serde_json::Value = serde_json::from_str(&row).unwrap();
    assert_eq!(
        canonical_json(&value).unwrap().as_bytes(),
        row.as_bytes(),
        "状态原子行是 canonical 字节"
    );

    // 冻结件：`type="state"`、`who`、`content` 三面钉死。
    assert_eq!(value["type"].as_str(), Some("state"));
    assert_eq!(value["who"].as_str(), Some("tester"));
    assert_eq!(
        value["content"].as_str(),
        Some("{\"k\":\"k1\",\"v\":1}"),
        "状态原子的 content 面是 canonical_json({{k,v}})"
    );
    assert_eq!(value["evidence"].as_array().map(Vec::len), Some(0));
    assert_eq!(value["tags"].as_array().map(Vec::len), Some(0));
}
