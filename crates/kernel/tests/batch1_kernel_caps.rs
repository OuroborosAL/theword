//! Batch 1 底座新能力集成测试：
//! 1. `engine::schedule::Queue` 绝对时刻 `(day, hour)` 与快照往返；
//! 2. `store::state::Store` 批量写事务（read-your-own-writes / commit / abort）与前缀查询；
//! 3. `store::checkpoint::Checkpointer::prune_keep` 滚动保留与保护；
//! 4. `store::eventlog::Log` 按回合区间 / 参与者查询；
//! 5. `schema::fsio::safe_dir_under` / `store::fsio::safe_dir_under` 显式根锚定目录闸。

#![expect(clippy::unwrap_used, reason = "测试")]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use kernel::engine::schedule::{Queue, QueueItem};
use kernel::schema::fsio::safe_dir_under;
use kernel::schema::model::{Event, When};
use kernel::store::atomlog::Stream;
use kernel::store::checkpoint::{Checkpointer, Registry, Spec};
use kernel::store::eventlog::Log as EventLog;
use kernel::store::state::Store as StateStore;
use serde_json::{Value, json};

fn unique_temp_dir(tag: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "kernel-batch1-{tag}-{}-{stamp}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn unique_cwd_dir(tag: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = PathBuf::from(format!("tmp-batch1-{tag}-{}-{stamp}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn sample_event(turn: i64, who: &[&str], text: &str) -> Event {
    Event {
        eid: 0,
        kind: "act".to_string(),
        who: who.iter().map(|s| (*s).to_string()).collect(),
        when: When {
            turn,
            hour: Some(8.0),
            tick: 0,
            day: Some(u32::try_from(turn.max(0)).unwrap_or(0)),
        },
        r#where: "hall".to_string(),
        text: text.to_string(),
        cause_eid: None,
        successors: Vec::new(),
        dependencies: Vec::new(),
        is_major: Some(false),
        death: Some(false),
    }
}

#[test]
fn schedule_queue_cross_midnight_and_snapshot_roundtrip() {
    let mut queue = Queue::new();
    assert!(queue.is_empty());

    // 跨午夜：day 0 23:00 -> day 1 00:30 -> day 2 12:00，外加重复 eid 幂等去重
    queue.schedule_at(1, 0.5, 102).unwrap();
    queue.schedule_at(0, 23.0, 101).unwrap();
    queue.schedule_at(2, 12.0, 103).unwrap();
    queue.schedule_at(0, 5.0, 101).unwrap();
    assert_eq!(queue.len(), 3);

    // 非法时间拒收
    assert!(queue.schedule_at(0, -1.0, 999).is_err());
    assert!(queue.schedule_at(0, f64::NAN, 999).is_err());
    assert!(queue.pop_due_at(0, f64::INFINITY).is_empty());

    // 快照序列化与恢复
    let snap: Vec<QueueItem> = queue.snapshot();
    assert_eq!(snap.len(), 3);
    let encoded = serde_json::to_string(&snap).unwrap();
    let decoded: Vec<QueueItem> = serde_json::from_str(&encoded).unwrap();
    let mut restored = Queue::new();
    restored.restore(&decoded).unwrap();
    assert_eq!(restored.len(), 3);

    // 恢复校验失败时原子保持原状
    let bad = vec![QueueItem {
        day: 0,
        hour: f64::NAN,
        eid: 777,
    }];
    assert!(restored.restore(&bad).is_err());
    assert_eq!(restored.len(), 3);

    // 跨午夜顺序弹出
    assert_eq!(restored.pop_due_at(0, 23.9), vec![101]);
    assert!(restored.pop_due_at(1, 0.0).is_empty());
    assert_eq!(restored.pop_due_at(1, 0.5), vec![102]);
    assert_eq!(restored.pop_due_at(2, 12.0), vec![103]);
    assert!(restored.is_empty());
}

#[test]
fn state_store_batch_commit_abort_and_prefix_queries() {
    let dir = unique_temp_dir("state-batch");
    let stream = Arc::new(Stream::open(&dir).unwrap());
    let mut store = StateStore::open(&dir, Arc::clone(&stream)).unwrap();

    // 初始写入一条基线键
    let base = store
        .write_entry("agent/alice/hp", &json!(10), "engine")
        .unwrap();
    assert_eq!(base.rev, 1);
    assert!(base.last_aid.is_some());
    let watermark_before = stream.watermark();
    let state_json_before = fs::read_to_string(dir.join("state.json")).unwrap();

    // 测试 abort_batch：批内可读到暂存值，abort 后零盘写、零原子追加
    store.begin_batch();
    store
        .write_entry("agent/alice/hp", &json!(99), "engine")
        .unwrap();
    store
        .write_entry("agent/alice/temp", &json!("ghost"), "engine")
        .unwrap();
    assert_eq!(store.read("agent/alice/hp").unwrap().value, json!(99));
    assert_eq!(store.read("agent/alice/hp").unwrap().rev, 2);
    assert_eq!(store.read("agent/alice/hp").unwrap().last_aid, None);
    assert_eq!(
        store.keys_with_prefix("agent/alice/"),
        vec!["agent/alice/hp", "agent/alice/temp"]
    );
    store.abort_batch();
    assert_eq!(store.read("agent/alice/hp").unwrap().value, json!(10));
    assert!(store.read("agent/alice/temp").is_none());
    assert_eq!(stream.watermark(), watermark_before);
    assert_eq!(
        fs::read_to_string(dir.join("state.json")).unwrap(),
        state_json_before
    );

    // 测试 commit_batch：10 条写入合并为一次 state.json 落盘，且全部原子链式落盘
    store.begin_batch();
    for i in 0..10 {
        store
            .write_entry(&format!("rel/alice/n{i}"), &json!(i), "engine")
            .unwrap();
    }
    // 提交前 state.json 尚未变化
    assert_eq!(
        fs::read_to_string(dir.join("state.json")).unwrap(),
        state_json_before
    );
    assert_eq!(stream.watermark(), watermark_before);

    let committed = store.commit_batch().unwrap();
    assert_eq!(committed, 10);
    assert_eq!(stream.watermark(), watermark_before + 10);
    assert_eq!(store.keys_with_prefix("rel/alice/").len(), 10);
    assert_eq!(store.entries_with_prefix("rel/alice/").len(), 10);
    // 所有提交条目都已回填真实 aid
    for i in 0..10 {
        let entry = store.read(&format!("rel/alice/n{i}")).unwrap();
        assert!(entry.last_aid.is_some());
    }
    // 空批次提交返回 0
    assert_eq!(store.commit_batch().unwrap(), 0);

    // 重开验证落盘一致性
    drop(store);
    let reopened = StateStore::open(&dir, stream).unwrap();
    assert_eq!(reopened.keys_with_prefix("rel/alice/").len(), 10);
    assert_eq!(reopened.read("rel/alice/n9").unwrap().value, json!(9));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn checkpoint_prune_keep_preserves_latest_and_non_checkpoint_files() {
    let dir = unique_cwd_dir("prune");
    let mut reg: Registry<i64> = Registry::new();
    reg.register(Spec {
        name: "clock",
        to_state: Box::new(|v: &i64| Ok(json!({ "turn": *v }))),
        from_state: Box::new(|v: &mut i64, val: Value| {
            *v = val.get("turn").and_then(Value::as_i64).unwrap_or(0);
            Ok(())
        }),
    })
    .unwrap();
    let mut cp = Checkpointer::new(reg, dir.clone()).unwrap();

    // 放入一个非检查点文件，确认不会被误删
    let keep_me = dir.join("notes.txt");
    fs::write(&keep_me, "do not delete").unwrap();

    // keep == 0 拒收
    assert!(cp.prune_keep(0).is_err());

    for round in 1..=5_i64 {
        cp.save(&round, round).unwrap();
    }
    let removed = cp.prune_keep(2).unwrap();
    assert_eq!(removed, 3);
    assert!(keep_me.exists());
    assert!(dir.join("meta.json").exists());
    assert!(!dir.join("checkpoint-1-1.json").exists());
    assert!(!dir.join("checkpoint-1-2.json").exists());
    assert!(!dir.join("checkpoint-1-3.json").exists());
    assert!(dir.join("checkpoint-1-4.json").exists());
    assert!(dir.join("checkpoint-1-5.json").exists());

    // 再次裁剪应删 0 份，且最新档仍可正常载入
    assert_eq!(cp.prune_keep(2).unwrap(), 0);
    let mut loaded = 0_i64;
    let report = cp.load_latest(&mut loaded, None).unwrap();
    assert_eq!(report.round_no, 5);
    assert_eq!(loaded, 5);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn eventlog_queries_by_turn_range_and_who() {
    let dir = unique_temp_dir("event-queries");
    let mut log = EventLog::open(&dir).unwrap();
    let e1 = log.append(&sample_event(1, &["alice"], "one")).unwrap();
    let e2 = log
        .append(&sample_event(2, &["bob", "alice"], "two"))
        .unwrap();
    let e3 = log.append(&sample_event(5, &["carol"], "three")).unwrap();

    let range = log.events_by_turn_range(1, 2);
    assert_eq!(
        range.iter().map(|e| e.eid).collect::<Vec<_>>(),
        vec![e1, e2]
    );
    assert!(log.events_by_turn_range(4, 3).is_empty());
    assert_eq!(
        log.events_by_turn_range(5, 5)
            .iter()
            .map(|e| e.eid)
            .collect::<Vec<_>>(),
        vec![e3]
    );

    let alice_events = log.events_by_who("alice");
    assert_eq!(
        alice_events.iter().map(|e| e.eid).collect::<Vec<_>>(),
        vec![e1, e2]
    );
    assert!(log.events_by_who("nobody").is_empty());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn safe_dir_under_anchors_to_explicit_root() {
    let root = unique_temp_dir("safe-root");
    let canonical_root = fs::canonicalize(&root).unwrap();

    // 不存在的相对子目录放行，并返回锚定在 canonical root 下的绝对路径
    let anchored = safe_dir_under(&root, Path::new("checkpoints/sub")).unwrap();
    assert!(anchored.starts_with(&canonical_root));
    assert!(anchored.ends_with(Path::new("checkpoints").join("sub")));

    // store 薄壳同行为
    let anchored_store = kernel::store::fsio::safe_dir_under(&root, Path::new("ckpts")).unwrap();
    assert!(anchored_store.starts_with(&canonical_root));

    // 越界 / 绝对路径 / 空路径一律拒收
    assert!(safe_dir_under(&root, Path::new("../escape")).is_err());
    assert!(safe_dir_under(&root, &root).is_err());
    assert!(safe_dir_under(&root, Path::new("")).is_err());

    // 文件作为 root 拒收
    let file_path = root.join("not_a_dir.txt");
    fs::write(&file_path, "hi").unwrap();
    assert!(safe_dir_under(&file_path, Path::new("sub")).is_err());

    let _ = fs::remove_dir_all(&root);
}
