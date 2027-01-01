//! 跨文件事务标记侧车（`atoms.txn`）与回退收敛的判据测试。
//!
//! **写边经 crate 根写口**：`atomlog::Log::append_edge` 与 crate 根 `Store::append_edge`
//! 同名，按规格 §3 `lib.rs` 的同名范围口径降为 `pub(crate)` —— 外部 crate 写边只经
//! crate 根聚合体（写口一），故本用例的边一律经聚合体写入。
//!
//! 全部在临时目录内做：不触网、不触真实 run 目录。

#![expect(
    clippy::unwrap_used,
    reason = "测试允许 unwrap；生产面由 workspace lints 拒绝"
)]

use std::path::{Path, PathBuf};

use kernel::schema::model::{Atom, Edge, When};
use kernel::store::Error;
use kernel::store::Store;
use kernel::store::atomlog::{Log, Row};
use kernel::store::checkpoint::{Checkpointer, Registry, Spec};
use support::assert_matches;

/// 被快照的聚合类型（本用例不存快照；`S` 只用来实例化 `Store<S>`；取单元类型免构造）。
type World = ();

/// 唯一临时目录（每次调用一个新目录）。
fn temp_dir(tag: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "kernel-store-txn-marker-{tag}-{}-{stamp}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// 快照器目录：须过 L1 四闸（相对、无 `..`、不越出当前工作目录）。
fn checkpoint_dir(tag: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    PathBuf::from(format!(
        "ks-txn-marker-chk-{tag}-{}-{stamp}",
        std::process::id()
    ))
}

/// 开聚合体：分区注册表只注册 `clock` 一个分区（本用例不存快照，注册面只为构造快照器）。
fn open_store(dir: &Path, checkpoint: PathBuf) -> Store<World> {
    let mut registry: Registry<World> = Registry::new();
    registry
        .register(Spec {
            name: "clock",
            to_state: Box::new(|_world: &World| Ok(serde_json::json!({ "clock": 0 }))),
            from_state: Box::new(|_world: &mut World, _value: serde_json::Value| Ok(())),
        })
        .unwrap();
    let checkpointer = Checkpointer::new(registry, checkpoint).unwrap();
    Store::new(dir, 64, checkpointer).unwrap()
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

/// 流件的数据行数（扣掉首行头行）。
fn data_rows(path: &Path) -> usize {
    let text = std::fs::read_to_string(path).unwrap();
    text.lines().count() - 1
}

#[test]
fn 写侧中断后重开_收敛到目标行数且无悬边() {
    let dir = temp_dir("interrupt");
    let chk = checkpoint_dir("interrupt");
    {
        let mut store = open_store(&dir, chk.clone());
        for i in 0..3 {
            store.append_atom(&atom(&format!("a{i}"))).unwrap();
        }
        store
            .append_edge(&Edge {
                src: 1,
                dst: 2,
                rel: "causes".to_string(),
                conf: 1.0,
            })
            .unwrap();
    }
    // 模拟写侧中断：事务标记已写，回退重写与回退标记原子都没发生。
    let txn = dir.join("atoms.txn");
    let mut text = serde_json::to_string(&Row {
        boundary: 1,
        target_rows: 2,
    })
    .unwrap();
    text.push('\n');
    std::fs::write(&txn, text).unwrap();

    // 重开 → 收敛：原子流件收敛到目标行数（存留行 + 回退标记原子），悬边被剔。
    let mut store = open_store(&dir, chk.clone());
    let rows: Vec<Atom> = store.atoms_mut().iter().map(|row| row.unwrap()).collect();
    assert_eq!(rows.len(), 2, "收敛后流件行数应等于 target_rows");
    assert_eq!(rows[0].aid, 1, "存留行是边界之内的行");
    assert_eq!(rows[1].aid, 2, "回退标记原子的 aid = 边界 + 1");
    assert_eq!(rows[1].content, "rollback_to_aid(1)");

    // 悬边已剔：边流件只剩头行（dst=2 越过边界）。
    assert_eq!(data_rows(&dir.join("edges.jsonl")), 0, "悬边未被剔除");

    // 侧车：一事务两行（起始标记 + 收敛标记）。
    let txn_text = std::fs::read_to_string(&txn).unwrap();
    assert_eq!(txn_text.lines().count(), 2, "收敛后侧车应成对");
}

#[test]
fn 回退报告的边界与目标行数_与流件实际行数一致() {
    let dir = temp_dir("report");
    let chk = checkpoint_dir("report");
    let mut store = open_store(&dir, chk.clone());
    for i in 0..3 {
        store.append_atom(&atom(&format!("a{i}"))).unwrap();
    }
    store
        .append_edge(&Edge {
            src: 1,
            dst: 2,
            rel: "causes".to_string(),
            conf: 1.0,
        })
        .unwrap();

    let report = store.atoms_mut().rollback_to_aid(1).unwrap();
    assert_eq!(report.boundary, 1);
    assert_eq!(report.restored, 1, "存留行只有边界之内那一条");
    let rows = data_rows(&dir.join("atoms.jsonl"));
    assert_eq!(
        u64::try_from(rows).unwrap(),
        report.target_rows,
        "报告的 target_rows 与流件实际行数一致"
    );
    // 回退后无悬边：边流件里没有引用边界之上原子的边。
    assert_eq!(data_rows(&dir.join("edges.jsonl")), 0);
}

#[test]
fn 回退后重开_流件与内存面自洽() {
    let dir = temp_dir("reopen");
    {
        let mut log = Log::open(&dir, 64).unwrap();
        for i in 0..3 {
            log.append(&atom(&format!("a{i}"))).unwrap();
        }
        log.rollback_to_aid(1).unwrap();
    }
    // 重开：重建出的内存面与落盘面逐条相等（回退标记原子在流件里）。
    let log = Log::open(&dir, 64).unwrap();
    let replayed = log.replay(0).unwrap();
    let rows: Vec<Atom> = log.iter().map(|row| row.unwrap()).collect();
    assert_eq!(replayed, rows, "重开后的内存面与流件面逐条相等");
    assert_eq!(rows.len(), 2);
}

#[test]
fn row_多喂一个键_反序列化失败() {
    let bad = r#"{"boundary":1,"target_rows":2,"extra":true}"#;
    assert!(
        serde_json::from_str::<Row>(bad).is_err(),
        "多喂一个键必须反序列化失败"
    );
    let good = r#"{"boundary":1,"target_rows":2}"#;
    let row: Row = serde_json::from_str(good).unwrap();
    assert_eq!(row.boundary, 1);
    assert_eq!(row.target_rows, 2);
}

#[test]
fn 回退边界非法_返回_schema_错误() {
    let dir = temp_dir("badboundary");
    let mut log = Log::open(&dir, 64).unwrap();
    log.append(&atom("a0")).unwrap();
    let err = log.rollback_to_aid(99).unwrap_err();
    assert_matches!(err, Error::Schema(_));
}
