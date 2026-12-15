//! `config` 的装载用例（临时目录写一份最小配置件，零网络、零 env）。

#![expect(clippy::unwrap_used, reason = "测试")]

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use narrative_core::config::{Error, KB_CHAR_BUDGET, load_from_file};
use support::assert_matches;

/// 唯一临时目录（按进程号 + 纳秒戳区分）。
fn temp_dir(tag: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "narrative-core-config-{tag}-{}-{stamp}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// 在临时目录写一份配置件，返回路径。
fn write_config(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, body).unwrap();
    path
}

#[test]
fn 成功路径逐字段相等() {
    let dir = temp_dir("ok");
    let path = write_config(
        &dir,
        "narrative.json",
        r#"{"aux_enabled": true, "aux_api_base": "https://api.example.invalid/v1"}"#,
    );

    let cfg = load_from_file(&path).unwrap();

    // 逐字段相等（`Config` 按规格 `specs/narrative_core.md:111` 只派生
    // `Clone, Debug, Serialize, Deserialize`，故不比较整体值）。
    assert!(cfg.aux_enabled);
    assert_eq!(cfg.aux_api_base, "https://api.example.invalid/v1");
}

#[test]
fn 未知键走_unknown_key() {
    let dir = temp_dir("unknown");
    let path = write_config(
        &dir,
        "narrative.json",
        r#"{"aux_enabled": false, "aux_api_base": "", "mystery": 1}"#,
    );

    let err = load_from_file(&path).unwrap_err();

    assert_matches!(err, Error::UnknownKey { key, .. } if key == "mystery");
}

#[test]
fn 坏配置件走_bad_json() {
    let dir = temp_dir("bad");
    let path = write_config(&dir, "narrative.json", "{\"aux_enabled\": tru\n");

    let err = load_from_file(&path).unwrap_err();

    assert_matches!(err, Error::BadJson { line, .. } if line >= 1);
}

#[test]
fn 缺键走_missing_key() {
    let dir = temp_dir("missing");
    let path = write_config(&dir, "narrative.json", r#"{"aux_enabled": true}"#);

    let err = load_from_file(&path).unwrap_err();

    assert_matches!(err, Error::MissingKey { key, .. } if key == "aux_api_base");
}

#[test]
fn 缺档走_io() {
    let dir = temp_dir("io");
    let path = dir.join("不存在.json");

    let err = load_from_file(&path).unwrap_err();

    assert_matches!(err, Error::Io { .. });
}

#[test]
fn 类型面不符走_bad_json_且行号为_0() {
    let dir = temp_dir("type");
    let path = write_config(
        &dir,
        "narrative.json",
        r#"{"aux_enabled": "yes", "aux_api_base": ""}"#,
    );

    let err = load_from_file(&path).unwrap_err();

    assert_matches!(err, Error::BadJson { line: 0, .. });
}

#[test]
fn 知识压缩预算常量的取值与唯一性() {
    // 取值与参照实现 `storygen/sim/knowledge.py:28` 的 `KB_CHAR_BUDGET` 一致
    // （`specs/narrative_core.md:112`）；全仓只有这一处定义。
    assert_eq!(KB_CHAR_BUDGET, 2000);
}
