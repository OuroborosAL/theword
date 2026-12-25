//! 零拷贝借出解析的判据测试：借出的 `&str` 字段指针落在输入缓冲区间内。
//!
//! 全部在临时目录内做：不触网、不触真实 run 目录。

#![expect(
    clippy::unwrap_used,
    reason = "测试允许 unwrap；生产面由 workspace lints 拒绝"
)]

use std::path::PathBuf;

use kernel::schema::model::{Atom, When};
use kernel::store::atomlog::{Log, Stored};

/// 唯一临时目录（每次调用一个新目录）。
fn temp_dir(tag: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "kernel-store-zero-copy-{tag}-{}-{stamp}",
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
fn 借出的字符串字段_落在输入缓冲区间内() {
    let dir = temp_dir("borrow");
    let mut log = Log::open(&dir, 64).unwrap();
    log.append(&atom("夜里回廊")).unwrap();

    // 取流件里那条真实原子（首行是头行，数据行在第二行）。
    let bytes = std::fs::read(dir.join("atoms.jsonl")).unwrap();
    let lines: Vec<&[u8]> = bytes
        .split(|byte| *byte == b'\n')
        .filter(|line| !line.is_empty())
        .collect();
    assert!(lines.len() >= 2, "流件应有头行 + 数据行");
    let stored_atom: Atom = serde_json::from_slice(lines[1]).unwrap();

    // 输入缓冲：把流件里那条原子的两个字段组装成一条借出形状的行。
    let mut buf: Vec<u8> = Vec::new();
    buf.extend_from_slice(b"{\"ty\":");
    buf.extend_from_slice(serde_json::to_string(&stored_atom.kind).unwrap().as_bytes());
    buf.extend_from_slice(b",\"text\":");
    buf.extend_from_slice(
        serde_json::to_string(&stored_atom.content)
            .unwrap()
            .as_bytes(),
    );
    buf.extend_from_slice(b"}");

    let stored: Stored<'_> = serde_json::from_slice(&buf).unwrap();
    assert_eq!(stored.ty, stored_atom.kind);
    assert_eq!(stored.text, stored_atom.content);

    // 借出的指针必须落在输入缓冲的区间内（不是另一次分配的副本）。
    let lo = buf.as_ptr();
    let hi = lo.wrapping_add(buf.len());
    assert!(
        stored.ty.as_ptr() >= lo && stored.ty.as_ptr() < hi,
        "ty 未落在输入缓冲区间内"
    );
    assert!(
        stored.text.as_ptr() >= lo && stored.text.as_ptr() < hi,
        "text 未落在输入缓冲区间内"
    );
}
