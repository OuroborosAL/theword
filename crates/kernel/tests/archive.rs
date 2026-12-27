//! 归档分片与跨归档边界回退的判据测试。
//!
//! 全部在临时目录内做：不触网、不触真实 run 目录。

#![expect(
    clippy::unwrap_used,
    reason = "测试允许 unwrap；生产面由 workspace lints 拒绝"
)]

use std::path::PathBuf;

use kernel::schema::model::{Atom, When};
use kernel::store::Error;
use kernel::store::atomlog::Log;
use support::assert_matches;

/// 唯一临时目录（每次调用一个新目录）。
fn temp_dir(tag: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "kernel-store-archive-{tag}-{}-{stamp}",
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
fn 归档后回放的元素序列_与未归档路径逐元素相等() {
    let dir_plain = temp_dir("plain");
    let dir_archived = temp_dir("archived");
    let mut plain = Log::open(&dir_plain, 64).unwrap();
    // 内存上限 4 → 归档阈值 = 4 × 3/4 = 3。
    let mut archived = Log::open(&dir_archived, 4).unwrap();
    for i in 0..5 {
        plain.append(&atom(&format!("a{i}"))).unwrap();
        archived.append(&atom(&format!("a{i}"))).unwrap();
    }

    let digest = archived.archive_old_atoms(2).unwrap();
    assert_eq!(digest.archived, 2, "超出阈值的旧原子被归档");
    assert_eq!(digest.kept_in_memory, 3, "留存量不低于归档阈值");
    assert_eq!(
        archived.replay(0).unwrap().len(),
        5,
        "回放把归档分片按序并回（归档后仍能按序读）"
    );

    // 归档后恢复：分片并回内存面，序列与未归档路径逐元素相等。
    archived.restore_archive().unwrap();
    let plain_rows = plain.replay(0).unwrap();
    let restored = archived.replay(0).unwrap();
    assert_eq!(plain_rows.len(), restored.len(), "回放条数相等");
    for (left, right) in plain_rows.iter().zip(restored.iter()) {
        assert_eq!(left.aid, right.aid, "回放的 aid 序列相等");
        assert_eq!(left, right, "回放的元素逐条相等");
    }
}

#[test]
fn 跨归档边界回退_返回_archive_crossed() {
    let dir = temp_dir("cross");
    let mut log = Log::open(&dir, 4).unwrap();
    for i in 0..5 {
        log.append(&atom(&format!("a{i}"))).unwrap();
    }
    log.archive_old_atoms(2).unwrap();
    // 边界落在已归档的旧原子上（aid 1、2 已进分片）→ 跨归档边界。
    let err = log.rollback_to_aid(1).unwrap_err();
    assert_matches!(err, Error::ArchiveCrossed);
}

/// 造一个引用若干 aid 的原子（`prev` + `evidence`）。
fn citing(content: &str, prev: Option<i64>, evidence: Vec<i64>) -> Atom {
    let mut row = atom(content);
    row.prev = prev;
    row.evidence = evidence;
    row
}

#[test]
fn 归档后_append_引用离账的_aid_返回_err() {
    let dir = temp_dir("dangling");
    let mut log = Log::open(&dir, 4).unwrap();
    for i in 0..5 {
        log.append(&atom(&format!("a{i}"))).unwrap();
    }
    // 水位 6；归档 2 条（aid 1、2 进分片）→ 内存账只剩 aid 3..=5。
    log.archive_old_atoms(2).unwrap();

    // 未在账且不落在已归档区间：纯悬边 → Err(Error::Schema)。
    let err = log
        .append(&citing("悬边", Some(999), Vec::new()))
        .unwrap_err();
    assert_matches!(err, Error::Schema(_));

    // 未在账的 evidence 同闸（不止 prev 一门）。
    let err = log.append(&citing("悬证据", None, vec![999])).unwrap_err();
    assert_matches!(err, Error::Schema(_));

    // 引用已归档的 aid（1、2 不在内存账）→ Err(Error::ArchiveCrossed)，不静默落盘。
    let err = log
        .append(&citing("断链", Some(1), Vec::new()))
        .unwrap_err();
    assert_matches!(err, Error::ArchiveCrossed);
    let err = log.append(&citing("断链证据", None, vec![1])).unwrap_err();
    assert_matches!(err, Error::ArchiveCrossed);

    // 三次拒收都零改动：水位与内存账条数不变。
    assert_eq!(log.next_aid(), 6, "拒收不推进发号水位");
    assert!(log.replay(0).unwrap().iter().all(|row| row.aid < 6));

    // 在账的引用仍可写（存留行 aid 3..=5）。
    assert!(log.append(&citing("合法引用", Some(5), vec![3, 4])).is_ok());
}

#[test]
fn 归档后重开_内存面与落盘面自洽() {
    let dir = temp_dir("reopen");
    {
        let mut log = Log::open(&dir, 4).unwrap();
        for i in 0..5 {
            log.append(&atom(&format!("a{i}"))).unwrap();
        }
        log.archive_old_atoms(2).unwrap();
    }
    // 重开：主件已压实（只剩存留行），旧行在归档分片里。
    let mut log = Log::open(&dir, 4).unwrap();
    let rows: Vec<Atom> = log.iter().map(|row| row.unwrap()).collect();
    assert_eq!(rows.len(), 3, "重开后流件只剩存留行");
    assert_eq!(rows[0].aid, 3, "存留行是最新的那几条");
    // 回放把归档分片按序并回（归档后仍能按序读）。
    assert_eq!(log.replay(0).unwrap().len(), 5, "回放含归档分片里的旧行");
    // 恢复：分片并回内存面并移除分片，且主流件已重写可重开不丢数据。
    log.restore_archive().unwrap();
    assert_eq!(log.replay(0).unwrap().len(), 5);
    assert!(!dir.join("atoms.archive.jsonl").exists());
    assert!(!dir.join("edges.archive.jsonl").exists());
    drop(log);

    // 回归判据：restore_archive 之后重开册，全部旧原子与水位必须完好落盘。
    let reopened = Log::open(&dir, 4).unwrap();
    let reopened_rows: Vec<Atom> = reopened.iter().map(|row| row.unwrap()).collect();
    assert_eq!(reopened_rows.len(), 5, "restore_archive 后重开不得丢原子");
    assert_eq!(reopened_rows[0].aid, 1);
    assert_eq!(reopened_rows[4].aid, 5);
    assert_eq!(reopened.next_aid(), 6, "重开后水位必须续在最大 aid + 1");
}
