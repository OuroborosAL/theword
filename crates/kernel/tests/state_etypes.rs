//! 状态面四值闭集、越界形状、`rev` 递增与状态面落盘面的判据测试。
//!
//! 全部在临时目录内做：不触网、不触真实 run 目录。

#![expect(
    clippy::unwrap_used,
    reason = "测试允许 unwrap；生产面由 workspace lints 拒绝"
)]

use std::path::{Path, PathBuf};
use std::sync::Arc;

use kernel::schema::model::Atom;
use kernel::store::Error;
use kernel::store::atomlog::{Log, Stream};
use kernel::store::state::Store;
use serde_json::{Value, json};
use support::assert_matches;

/// 唯一临时目录（每次调用一个新目录）。
fn temp_dir(tag: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "kernel-store-state-{tag}-{}-{stamp}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// 开一个状态仓：共享流件句柄经 `atomlog::Stream` 取得（本用例只经 `state::Store` 写口写）。
fn open_store(dir: &Path) -> Store {
    let stream = Arc::new(Stream::open(dir).unwrap());
    Store::open(dir, stream).unwrap()
}

#[test]
fn 四值闭集各一例_etype_与形状相符() {
    let dir = temp_dir("etypes");
    let mut store = open_store(&dir);

    let scalar = store.write_entry("标量", &json!(7), "tester").unwrap();
    assert_eq!(scalar.etype, "scalar");
    assert_eq!(scalar.rev, 1);
    assert!(scalar.last_aid.is_some());

    let list = store
        .write_entry("列表", &json!([1, "二", true]), "tester")
        .unwrap();
    assert_eq!(list.etype, "list");
    assert_eq!(list.rev, 1);

    let boolean = store.write_entry("布尔", &json!(true), "tester").unwrap();
    assert_eq!(boolean.etype, "bool");

    let map = store
        .write_entry("映射", &json!({ "k": 1 }), "tester")
        .unwrap();
    assert_eq!(map.etype, "map");

    // 读面回读的条目与回执一致。
    let read = store.read("标量").unwrap();
    assert_eq!(read.etype, "scalar");
    assert_eq!(read.rev, 1);
}

#[test]
fn 越界形状_返回_schema_错误且零改动() {
    let dir = temp_dir("badshape");
    let mut store = open_store(&dir);

    // `null` 不在四值闭集内（scalar / list / bool / map）→ 契约校验失败面。
    let err = store
        .write_entry("空值", &Value::Null, "tester")
        .unwrap_err();
    assert_matches!(err, Error::Schema(_));

    // 失败点之前的改动不落：状态面没有这个键。
    assert!(store.read("空值").is_none());
}

#[test]
fn 同键二次写入_rev_递增() {
    let dir = temp_dir("rev");
    let mut store = open_store(&dir);

    let first = store.write_entry("同一键", &json!(1), "tester").unwrap();
    let second = store.write_entry("同一键", &json!(2), "tester").unwrap();

    assert_eq!(first.rev, 1);
    assert_eq!(second.rev, 2);
    assert_ne!(first.last_aid, second.last_aid);
    assert_eq!(store.read("同一键").unwrap().rev, 2);
}

#[test]
fn 缺键读回_none() {
    let dir = temp_dir("missing");
    let store = open_store(&dir);
    assert!(store.read("不存在").is_none());
}

#[test]
fn state_json_落盘面与内存面逐键相等() {
    let dir = temp_dir("face");
    let mut store = open_store(&dir);
    store.write_entry("甲", &json!(1), "tester").unwrap();
    store.write_entry("乙", &json!([1, 2]), "tester").unwrap();

    let text = std::fs::read_to_string(dir.join("state.json")).unwrap();
    let on_disk: Value = serde_json::from_str(&text).unwrap();
    let entries = on_disk.get("entries").unwrap().as_object().unwrap();
    let memory = store.state().entries.clone();

    assert_eq!(entries.len(), memory.len());
    for (key, entry) in &memory {
        let disk = entries.get(key).unwrap();
        assert_eq!(disk.get("rev"), Some(&json!(entry.rev)));
        assert_eq!(disk.get("etype"), Some(&json!(entry.etype)));
        assert_eq!(disk.get("last_aid"), Some(&json!(entry.last_aid)));
        assert_eq!(disk.get("value"), Some(&entry.value));
    }
}

#[test]
fn 重开后第二条状态原子_prev_指向重开前最后一条状态原子() {
    let dir = temp_dir("reopen");

    // 第一次开仓（经 `atomlog::Log` 开册，账户与发号水位按流件回填）：写两条状态原子
    // （aid 1、2），第二条的 prev 指向第一条。
    let first_aid;
    let second_aid;
    {
        let log = Log::open(&dir, 64).unwrap();
        let mut store = Store::open(&dir, log.stream()).unwrap();
        first_aid = store
            .write_entry("甲", &json!(1), "tester")
            .unwrap()
            .last_aid
            .unwrap();
        second_aid = store
            .write_entry("乙", &json!(2), "tester")
            .unwrap()
            .last_aid
            .unwrap();
    }
    let rows = state_atoms(&dir);
    assert_eq!(rows.len(), 2, "两条状态原子");
    assert_eq!(rows[0].aid, first_aid);
    assert_eq!(rows[0].prev, None, "首条状态原子是链起点");
    assert_eq!(rows[1].aid, second_aid);
    assert_eq!(rows[1].prev, Some(first_aid), "第二条指向第一条");

    // 重开（同一条恢复路径：`Log::open` 回填账户与水位 → `Store::open` 回填 `last_aid`）：
    // 状态原子的 prev 链必须续上，不得断成 `None`。
    let log = Log::open(&dir, 64).unwrap();
    let mut reopened = Store::open(&dir, log.stream()).unwrap();
    let third = reopened.write_entry("丙", &json!(3), "tester").unwrap();
    let rows = state_atoms(&dir);
    assert_eq!(rows.len(), 3, "第三条状态原子已落盘");
    let third_row = rows.last().unwrap();
    assert_eq!(
        third_row.aid,
        third.last_aid.unwrap(),
        "第三条状态原子已落盘"
    );
    assert_eq!(
        third_row.prev,
        Some(second_aid),
        "重开后的首条状态原子 prev 指向重开前最后一条状态原子（链不断）"
    );
}

/// 从 `atoms.jsonl` 里取出全部 `type="state"` 原子（流件序）。
fn state_atoms(dir: &Path) -> Vec<Atom> {
    let text = std::fs::read_to_string(dir.join("atoms.jsonl")).unwrap();
    text.lines()
        .filter_map(|line| serde_json::from_str::<Atom>(line).ok())
        .filter(|atom| atom.kind == "state")
        .collect()
}

#[test]
fn who_只进状态原子不进_entry() {
    let dir = temp_dir("who");
    let mut store = open_store(&dir);
    let entry = store.write_entry("键", &json!(1), "写入者").unwrap();

    // `Entry` 的四键面封闭：`who` 不进 `Entry`。
    let value = serde_json::to_value(&entry).unwrap();
    let obj = value.as_object().unwrap();
    assert_eq!(obj.len(), 4);
    assert!(!obj.contains_key("who"));

    // `who` 进状态原子的 `who` 字段（落盘面另见 tests/stream_bytes.rs 的逐字节对照）。
    let atoms = std::fs::read_to_string(dir.join("atoms.jsonl")).unwrap();
    assert!(
        atoms.contains("\"who\":\"写入者\""),
        "状态原子缺 who：{atoms}"
    );
    assert!(
        atoms.contains("\"type\":\"state\""),
        "状态原子缺 type=state：{atoms}"
    );
}

/// 写入 `entries["clock"]` 后，快照顶层钟与 `Store::clock` 必须跟上活回合。
#[test]
fn 写入活钟条目后快照回合不再停在零() {
    let dir = temp_dir("clock-write");
    let mut store = open_store(&dir);
    assert_eq!(store.state().turn, 0);

    store
        .write_entry(
            "clock",
            &json!({ "turn": 4, "hour": 9.5, "day": 2, "tick": 0 }),
            "engine",
        )
        .unwrap();

    assert_eq!(store.state().turn, 4);
    assert_eq!(store.state().hour, Some(9.5));
    assert_eq!(store.clock(), (4, Some(9.5), 0));

    let stream = Arc::new(Stream::open(&dir).unwrap());
    let reopened = Store::open(&dir, stream).unwrap();
    assert_eq!(reopened.state().turn, 4);
    assert_eq!(reopened.clock(), (4, Some(9.5), 0));
}

/// 磁盘上仍是冻结 `turn = 0`、但 `entries["clock"]` 已是活钟时，开仓后内存面跟活钟。
#[test]
fn 开仓时冻结快照按活钟条目对齐() {
    let dir = temp_dir("clock-stale-disk");
    {
        let mut store = open_store(&dir);
        store
            .write_entry(
                "clock",
                &json!({ "turn": 3, "hour": null, "day": 1, "tick": 0 }),
                "engine",
            )
            .unwrap();
    }

    let path = dir.join("state.json");
    let mut on_disk: Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    on_disk["turn"] = json!(0);
    on_disk["hour"] = Value::Null;
    std::fs::write(&path, serde_json::to_string(&on_disk).unwrap()).unwrap();

    let store = open_store(&dir);
    assert_eq!(
        store.state().turn,
        3,
        "开仓必须用 entries[\"clock\"] 覆盖冻结的快照回合"
    );
    assert_eq!(store.clock().0, 3);
}
