//! `jsonio` 的落盘门面与坏档隔离用例（零网络、零外部服务）。

#![expect(clippy::unwrap_used, reason = "测试")]

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use kernel_schema::fsio;
use kernel_schema::port::{Ctx, Kind, Loud, Sink};
use narrative_core::jsonio::{atomic_dump_json, atomic_dump_text, isolate_corrupt};
use support::assert_matches;

/// 空账本：只记事件条数（成功路径不该有降级事件）。
#[derive(Default)]
struct Fake {
    events: usize,
}

impl Sink for Fake {
    fn degrade(&mut self, _kind: Kind, _ctx: Ctx<'_>, _note: &str) {
        self.events += 1;
    }

    fn drop_item(&mut self, _kind: Kind, _ctx: Ctx<'_>, _note: &str) {
        self.events += 1;
    }

    fn tick(&mut self, _kind: Kind, _n: u64) {
        self.events += 1;
    }

    fn fail(&mut self, kind: Kind, _ctx: Ctx<'_>, note: &str) -> Loud {
        Loud {
            kind,
            note: note.to_string(),
        }
    }
}

/// 唯一临时目录（按进程号 + 纳秒戳区分）。
fn temp_dir(tag: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "narrative-core-jsonio-{tag}-{}-{stamp}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn 落盘档的字节序与_canonical_json_逐字节相等() {
    let dir = temp_dir("json");
    let path = dir.join("report.json");
    let value = serde_json::json!({"b": 2, "a": [1, 3], "c": {"y": null, "z": true}});
    let mut sink = Fake::default();

    atomic_dump_json(&path, &value, &mut sink).unwrap();

    let bytes = std::fs::read(&path).unwrap();
    let expected = kernel_schema::value::canonical_json(&value).unwrap();
    assert_eq!(String::from_utf8(bytes).unwrap(), expected);
    assert_eq!(sink.events, 0, "成功落盘不该有降级事件");
}

#[test]
fn 文本落盘逐字节相等() {
    let dir = temp_dir("text");
    let path = dir.join("note.txt");
    let text = "第一行\n第二行\n";
    let mut sink = Fake::default();

    atomic_dump_text(&path, text, &mut sink).unwrap();

    assert_eq!(std::fs::read(&path).unwrap(), text.as_bytes());
    assert_eq!(sink.events, 0, "成功落盘不该有降级事件");
}

#[test]
fn 坏档隔离后原路径不再是坏档且新路径后缀是_corrupt_纳秒戳() {
    let dir = temp_dir("corrupt");
    let path = dir.join("bad.json");
    std::fs::write(&path, "半截").unwrap();

    let new_path = isolate_corrupt(&path).unwrap();

    assert!(!path.exists(), "原路径上的坏档应当已被改名隔离");
    assert!(new_path.exists(), "隔离后的新路径必须存在");
    assert_eq!(std::fs::read(&new_path).unwrap(), "半截".as_bytes());
    let name = new_path.file_name().unwrap().to_string_lossy().into_owned();
    let (prefix, ns) = name.rsplit_once(".corrupt.").unwrap_or_default();
    assert_eq!(prefix, "bad.json", "新名应保留原档名：{name}");
    assert!(
        !ns.is_empty() && ns.bytes().all(|b| b.is_ascii_digit()),
        "纳秒戳段不是数字：{name}"
    );
}

#[test]
fn 落盘失败走_l1_的_io_失败面() {
    let dir = temp_dir("err");
    let path = dir.join("missing-dir").join("report.json");
    let mut sink = Fake::default();

    let err = atomic_dump_json(&path, &serde_json::json!({"a": 1}), &mut sink).unwrap_err();

    assert_matches!(err, fsio::Error::Io { .. });
}
