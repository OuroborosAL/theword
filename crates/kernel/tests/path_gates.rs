//! 四闸薄壳的用例：五类拒收各有用例，且拒收面走 crate 根 `Error::Schema`（路径拒收面），
//! 不走 `Error::Fs`（IO 失败面）。
//!
//! 闸的作用域是「当前工作目录下的相对片段」（L1 `kernel::schema::fsio` 的实现口径），
//! 故本用例的夹具建在**当前工作目录**下（`cargo test` 的工作目录是包根）。
//!
//! 「realpath 越界」「目录含入外」「档路径等于目录本体」三例需要目录链接：优先用符号链接，
//! Windows 上无符号链接权限时退到目录联接点（junction，无需特权）；「目录含入外」这一例
//! 依赖 L1 的符号链接判定（junction 的 reparse tag 不是 symlink），故在无符号链接权限的
//! 机器上该例会被跳过（用例内打印说明，不静默通过）。

#![expect(clippy::unwrap_used, reason = "测试")]

use std::fs;
use std::path::{Path, PathBuf};

use kernel::store::fsio::{contained, safe_dir, safe_name, safe_path};
use support::assert_matches;

/// 当前工作目录下的唯一夹具目录（相对路径；闸的作用域是工作目录之下的相对片段）。
fn work_dir(tag: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = PathBuf::from(format!(
        "tmp-path-gates-{tag}-{}-{stamp}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// 工作目录之外的目录（realpath 越界与目录含入外的「外」）。
fn outside_dir(tag: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "kernel-store-path-gates-outside-{tag}-{}-{stamp}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// 建目录链接（符号链接优先，Windows 上退到目录联接点）。建不成返回 `None`。
fn make_link(target: &Path, link: &Path) -> Option<PathBuf> {
    if make_symlink_dir(target, link).is_some() {
        return Some(link.to_path_buf());
    }
    make_junction(target, link)
}

/// 建目录符号链接（Windows 上需开发者模式或管理员权限）。
#[cfg(unix)]
fn make_symlink_dir(target: &Path, link: &Path) -> Option<PathBuf> {
    std::os::unix::fs::symlink(target, link)
        .ok()
        .map(|()| link.to_path_buf())
}

#[cfg(windows)]
fn make_symlink_dir(target: &Path, link: &Path) -> Option<PathBuf> {
    std::os::windows::fs::symlink_dir(target, link)
        .ok()
        .map(|()| link.to_path_buf())
}

/// 建目录联接点（junction）：Windows 上无需特权，但 L1 的符号链接判定不认它。
#[cfg(unix)]
fn make_junction(_target: &Path, _link: &Path) -> Option<PathBuf> {
    None
}

#[cfg(windows)]
fn make_junction(target: &Path, link: &Path) -> Option<PathBuf> {
    let abs_target = fs::canonicalize(target).ok()?;
    let parent = link.parent()?;
    let file_name = link.file_name()?;
    let abs_link = fs::canonicalize(parent).ok()?.join(file_name);
    let status = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(abs_link.as_os_str())
        .arg(abs_target.as_os_str())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .ok()?;
    if status.success() {
        Some(link.to_path_buf())
    } else {
        None
    }
}

#[test]
fn 含上级目录段的路径被拒() {
    let dir = work_dir("dotdot");
    let err = safe_path(Path::new("../outside.json")).unwrap_err();
    assert_matches!(err, kernel::store::Error::Schema(_));
    let err = safe_path(&dir.join("..").join("outside.json")).unwrap_err();
    assert_matches!(err, kernel::store::Error::Schema(_));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn 档名_越_闭集_被拒() {
    let err = safe_name("sub/file.json").unwrap_err();
    assert_matches!(err, kernel::store::Error::Schema(_));
    let err = safe_name("..").unwrap_err();
    assert_matches!(err, kernel::store::Error::Schema(_));
    let err = safe_name("").unwrap_err();
    assert_matches!(err, kernel::store::Error::Schema(_));
    assert_eq!(safe_name("ok.json").unwrap(), "ok.json");
}

#[test]
fn realpath_越界_被拒() {
    let dir = work_dir("escape");
    let outside = outside_dir("escape");
    let link = dir.join("link");
    if make_link(&outside, &link).is_none() {
        eprintln!("跳过 realpath 越界一例：当前平台既不能建符号链接也不能建目录联接点");
        let _ = fs::remove_dir_all(&dir);
        return;
    }
    let err = safe_path(&link.join("pack.json")).unwrap_err();
    assert_matches!(err, kernel::store::Error::Schema(_));
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::remove_dir_all(&outside);
}

#[test]
fn 目录_含入外_被拒() {
    let dir = work_dir("inside");
    let outside = outside_dir("inside");
    let inner = dir.join("inner");
    fs::create_dir_all(&inner).unwrap();
    // 这一例依赖 L1 的**符号链接**判定（junction 的 reparse tag 不是 symlink）。
    if make_symlink_dir(&outside, &inner.join("escape")).is_none() {
        eprintln!("跳过目录含入外一例：当前平台无符号链接权限（L1 只认符号链接，不认联接点）");
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&outside);
        return;
    }
    let err = safe_dir(&inner).unwrap_err();
    assert_matches!(err, kernel::store::Error::Schema(_));
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::remove_dir_all(&outside);
}

#[test]
fn 档路径_等于_目录本体_被拒() {
    let dir = work_dir("self");
    let inner = dir.join("inner");
    fs::create_dir_all(&inner).unwrap();
    // `inner/loop` 指向 `inner` 自身 ⇒ 档路径的 realpath 等于目录本体。
    if make_link(&inner, &inner.join("loop")).is_none() {
        eprintln!("跳过档路径等于目录本体一例：当前平台既不能建符号链接也不能建目录联接点");
        let _ = fs::remove_dir_all(&dir);
        return;
    }
    let err = contained(&inner, "loop").unwrap_err();
    assert_matches!(err, kernel::store::Error::Schema(_));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn 闸_通过_时_返回_相对_路径_且_不出_失败面() {
    let dir = work_dir("pass");
    let file = dir.join("pack.json");
    fs::write(&file, "{}").unwrap();

    let rel = safe_path(&file).unwrap();
    assert!(rel.is_relative(), "闸通过时返回相对片段：{rel:?}");

    let rel_dir = safe_dir(&dir).unwrap();
    assert!(rel_dir.is_relative());

    let joined = contained(&dir, "pack.json").unwrap();
    assert!(joined.is_relative());
    assert!(joined.ends_with("pack.json"));

    let _ = fs::remove_dir_all(&dir);
}
