//! 本 crate 五个集成测试目标共用的夹具：临时运行目录的唯一命名口径。
//!
//! 可见性口径：本文件以私有模块 `mod common` 被各测试文件引入，其支撑面只在本测试 crate
//! 内可达，故一律取 `pub(crate)`（`unreachable_pub` 的建议写法）。

#![expect(clippy::unwrap_used, reason = "测试")]

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

/// 唯一临时目录：`std::env::temp_dir()` 下 `<tag>-<pid>-<nanos>`，建好即返。
///
/// 纳秒戳取系统时钟；时钟早于 `UNIX_EPOCH` 时退化为 `0`（不 panic）——此时唯一性仍由
/// 进程号保证，同一目标内的多次调用由 `tag` 区分。
pub(crate) fn temp_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|span| span.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("app-{tag}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}
