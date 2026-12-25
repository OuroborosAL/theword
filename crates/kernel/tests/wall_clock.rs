//! 墙钟读点的用例：`now_iso8601()` 是合法 ISO-8601 秒级串，且本 crate `src/` 下的墙钟
//! 读点恰在 `fsio.rs` 一处。
//!
//! 口径：本用例手写 ISO-8601 的末三段（时:分:秒）解析与 UTC 日历换算——禁
//! `chrono` / `time` / `regex`（per-crate 第三方依赖只有 `serde` / `serde_json` / `thiserror`）。

#![expect(clippy::unwrap_used, reason = "测试")]

use std::fs;
use std::path::Path;

use kernel::store::fsio::now_iso8601;

#[test]
fn now_iso8601_是_合法_秒级_串() {
    let s = now_iso8601();
    assert_eq!(s.len(), 20, "秒级串形如 2026-10-25T09:12:33Z：{s}");
    assert!(s.ends_with('Z'), "UTC 后缀缺失：{s}");
    assert!(!s.contains('.'), "秒级串不带小数秒：{s}");
    assert!(!s.contains('+'), "UTC 串不带时区偏移：{s}");

    let (date, time) = s.split_once('T').unwrap();
    let dp: Vec<&str> = date.split('-').collect();
    assert_eq!(dp.len(), 3, "日期段应是 年-月-日：{s}");
    assert_eq!(dp[0].len(), 4, "年段四位：{s}");
    assert_eq!(dp[1].len(), 2, "月段两位：{s}");
    assert_eq!(dp[2].len(), 2, "日段两位：{s}");
    let year: i64 = dp[0].parse().unwrap();
    let month: i64 = dp[1].parse().unwrap();
    let day: i64 = dp[2].parse().unwrap();

    // 末三段：时:分:秒（手写解析，禁 chrono / time / regex）。
    let tp: Vec<&str> = time.trim_end_matches('Z').split(':').collect();
    assert_eq!(tp.len(), 3, "时间段应是 时:分:秒：{s}");
    for field in &tp {
        assert_eq!(field.len(), 2, "时/分/秒各两位：{s}");
    }
    let hour: i64 = tp[0].parse().unwrap();
    let minute: i64 = tp[1].parse().unwrap();
    let second: i64 = tp[2].parse().unwrap();

    assert!((1..=12).contains(&month), "月份越界：{s}");
    assert!((1..=31).contains(&day), "日越界：{s}");
    assert!((0..=23).contains(&hour), "时越界：{s}");
    assert!((0..=59).contains(&minute), "分越界：{s}");
    assert!((0..=59).contains(&second), "秒越界：{s}");

    let epoch = days_from_civil(year, month, day) * 86_400 + hour * 3_600 + minute * 60 + second;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let now = i64::try_from(now).unwrap();
    assert!(
        (epoch - now).abs() <= 2,
        "解析出的时刻应与当前墙钟一致（容差 2 秒）：解析 {epoch}，当前 {now}"
    );
}

#[test]
fn 墙钟读点_只在本模块() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/store");
    let mut hits: Vec<String> = Vec::new();
    collect_clock_files(&src, &src, &mut hits);
    hits.sort();
    assert_eq!(
        hits,
        vec!["fsio.rs".to_string()],
        "store 子模组墙钟读点必须收敛在 src/store/fsio.rs 一处"
    );
}

/// 递归收集 `src/` 下含墙钟读点的文件（相对路径）。
fn collect_clock_files(root: &Path, dir: &Path, hits: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_clock_files(root, &path, hits);
            continue;
        }
        if path.extension().and_then(|ext| ext.to_str()) != Some("rs") {
            continue;
        }
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        if text.contains("SystemTime::now") || text.contains("Instant::now") {
            let rel = path.strip_prefix(root).unwrap_or(&path);
            hits.push(rel.to_string_lossy().replace('\\', "/"));
        }
    }
}

/// 民用日历 → Unix 日序（Howard Hinnant 的 `days_from_civil` 口径，手写）。
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}
