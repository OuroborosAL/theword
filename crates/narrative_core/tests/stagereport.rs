//! `stagereport` 的阶段记账用例（纯内存 + 一次落盘，零网络）。

#![expect(clippy::unwrap_used, reason = "测试")]

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use kernel_schema::port::{Ctx, Kind, Loud, Sink};
use narrative_core::stagereport::Counts;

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
        "narrative-core-stagereport-{tag}-{}-{stamp}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn count_后_summary_的计数逐字相符() {
    let mut counts = Counts::new();
    counts.count("unit-a", "cat-x", 2);
    counts.count("unit-a", "cat-y", 3);
    counts.count("unit-b", "cat-x", 1);

    let one = counts.summary(Some(&["unit-a"]));
    assert_eq!(one.total(), 5);
    assert_eq!(
        one.stages(),
        [("unit-a".to_string(), 5)].as_slice(),
        "阶段表只含指定阶段"
    );
    assert_eq!(
        one.categories(),
        [("cat-x".to_string(), 2), ("cat-y".to_string(), 3)].as_slice(),
        "类别表按名字升序"
    );

    let two = counts.summary(Some(&["unit-a", "unit-b"]));
    assert_eq!(two.total(), 6);
    assert_eq!(
        two.stages(),
        [("unit-a".to_string(), 5), ("unit-b".to_string(), 1)].as_slice()
    );
    assert_eq!(
        two.categories(),
        [("cat-x".to_string(), 3), ("cat-y".to_string(), 3)].as_slice(),
        "类别跨阶段合计"
    );

    let all = counts.summary(None);
    assert!(
        all.total() >= two.total(),
        "不过滤的总计不得小于过滤后的总计"
    );
}

#[test]
fn summary_按阶段过滤只保留指定阶段() {
    let mut counts = Counts::new();
    counts.count("filter-only", "cat-z", 7);
    counts.count("filter-other", "cat-z", 9);

    let report = counts.summary(Some(&["filter-only"]));

    assert_eq!(report.total(), 7);
    assert_eq!(
        report.stages(),
        [("filter-only".to_string(), 7)].as_slice(),
        "被过滤掉的阶段不得出现"
    );
    assert_eq!(report.categories(), [("cat-z".to_string(), 7)].as_slice());
}

#[test]
fn flush_落盘档可被_canonical_json_同一字节序读回() {
    let dir = temp_dir("flush");
    let path = dir.join("stage.json");
    let mut sink = Fake::default();
    let mut counts = Counts::new();
    counts.count("flush-stage", "flush-cat", 4);

    counts.flush(&path, &mut sink).unwrap();

    let bytes = std::fs::read(&path).unwrap();
    let parsed: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let expected = kernel_schema::value::canonical_json(&parsed).unwrap();
    assert_eq!(String::from_utf8(bytes).unwrap(), expected);
    let obj = parsed.as_object().unwrap();
    assert!(obj.contains_key("total"), "落盘档缺 total 键");
    assert!(obj.contains_key("stages"), "落盘档缺 stages 键");
    assert!(obj.contains_key("categories"), "落盘档缺 categories 键");
    assert!(obj.get("total").unwrap().as_u64().unwrap() >= 4);
    assert_eq!(sink.events, 0, "成功落盘不该有降级事件");
}

#[test]
fn 本件零_std_fs_写调用() {
    let src =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/stagereport.rs"))
            .unwrap();
    for banned in [
        "std::fs::write",
        "std::fs::rename",
        "std::fs::remove_file",
        "std::fs::create_dir",
    ] {
        assert!(
            !src.contains(banned),
            "stagereport.rs 出现禁用的写调用：{banned}"
        );
    }
}
