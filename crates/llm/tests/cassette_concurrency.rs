//! Cassette 压测：100 条连续录制→落盘→加载→回放零偏差 + 多线程并发录制索引单调唯一。

#![expect(clippy::unwrap_used, reason = "集成测试")]

use std::collections::BTreeSet;
use std::sync::Arc;
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use llm::{Cassette, CassetteError, CassetteMode, hash_request};

fn temp_path(tag: &str) -> std::path::PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!(
        "theword-cassette-conc-{tag}-{}-{nanos}.jsonl",
        std::process::id()
    ))
}

#[test]
fn hundred_sequential_entries_roundtrip_zero_deviation() {
    let path = temp_path("seq100");
    let recorder = Cassette::new(CassetteMode::Record);

    let mut plan = Vec::with_capacity(100);
    for i in 0..100_u64 {
        let req_hash = hash_request(&format!("turn-{i}:prompt"));
        let outcome = if i % 7 == 0 {
            Err(format!("err-{i}: 503 busy"))
        } else {
            Ok(format!("{{\"turn\":{i},\"ok\":true}}"))
        };
        let assigned = recorder.record(&req_hash, outcome.clone()).unwrap();
        assert_eq!(assigned, i);
        plan.push((req_hash, outcome));
    }

    recorder.save_jsonl(&path).unwrap();
    let loaded = Cassette::load_jsonl(&path);
    let _ = std::fs::remove_file(&path);
    let player = loaded.unwrap();

    assert_eq!(player.len(), 100);
    for (i, (req_hash, expected)) in plan.iter().enumerate() {
        let replayed = player.replay(req_hash).unwrap();
        assert_eq!(&replayed, expected, "mismatch at index {i}");
    }
    assert_eq!(player.cursor(), 100);
    assert!(matches!(
        player.replay("extra"),
        Err(CassetteError::Exhausted { index: 100, .. })
    ));
}

#[test]
fn concurrent_records_assign_unique_monotonic_indices() {
    let recorder = Arc::new(Cassette::new(CassetteMode::Record));
    let threads = 8_usize;
    let per_thread = 25_usize;
    let expected_total = threads * per_thread;

    let mut handles = Vec::with_capacity(threads);
    for t in 0..threads {
        let rec = Arc::clone(&recorder);
        handles.push(thread::spawn(move || {
            let mut local_indices = Vec::with_capacity(per_thread);
            for i in 0..per_thread {
                let h = hash_request(&format!("thread-{t}-item-{i}"));
                let idx = rec.record_reply(h, format!("reply-{t}-{i}")).unwrap();
                local_indices.push(idx);
            }
            local_indices
        }));
    }

    let mut all_indices = BTreeSet::new();
    for handle in handles {
        let local = handle.join().unwrap();
        for pair in local.windows(2) {
            assert!(
                pair[0] < pair[1],
                "per-thread indices must be strictly monotonic"
            );
        }
        for idx in local {
            assert!(all_indices.insert(idx), "duplicate index {idx}");
        }
    }

    assert_eq!(all_indices.len(), expected_total);
    let total_u64 = u64::try_from(expected_total).unwrap();
    let expected_set: BTreeSet<u64> = (0..total_u64).collect();
    assert_eq!(all_indices, expected_set);

    let entries = recorder.entries();
    assert_eq!(entries.len(), expected_total);
    for (pos, entry) in entries.iter().enumerate() {
        assert_eq!(entry.index, u64::try_from(pos).unwrap());
    }
}
