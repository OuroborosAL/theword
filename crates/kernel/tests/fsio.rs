//! `kernel::schema::fsio` 的落盘往返、残 tmp 记账与路径闸用例。

#![expect(clippy::unwrap_used, reason = "测试")]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use kernel::schema::fsio::{Error, atomic_write_text, contained, safe_dir, safe_name, safe_path};
use kernel::schema::port::{Ctx, Kind, Loud, Sink};
use support::assert_matches;

/// 测试内的假 Sink：只记降级事件（kind + note）。
#[derive(Default)]
struct Dummy {
    events: Vec<(Kind, String)>,
}

impl Dummy {
    /// 是否记过某 kind 的降级。
    fn has(&self, kind: Kind) -> bool {
        self.events.iter().any(|(k, _)| *k == kind)
    }
}

impl Sink for Dummy {
    fn degrade(&mut self, kind: Kind, _ctx: Ctx<'_>, note: &str) {
        self.events.push((kind, note.to_string()));
    }
    fn drop_item(&mut self, kind: Kind, _ctx: Ctx<'_>, note: &str) {
        self.events.push((kind, note.to_string()));
    }
    fn tick(&mut self, kind: Kind, _n: u64) {
        self.events.push((kind, String::new()));
    }
    fn fail(&mut self, kind: Kind, _ctx: Ctx<'_>, note: &str) -> Loud {
        Loud {
            kind,
            note: note.to_string(),
        }
    }
}

/// 唯一临时目录（绝对路径，写盘用例用）。
fn temp_dir(tag: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "kernel-schema-fsio-test-{tag}-{}-{stamp}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// 当前工作目录下的唯一相对子目录（路径闸用例用：闸只收根下相对片段）。
fn relative_dir(tag: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let rel = PathBuf::from(format!(".fsio-gate-{tag}-{}-{stamp}", std::process::id()));
    fs::create_dir_all(&rel).unwrap();
    rel
}

/// 目录里形如 `{suffix}.{pid}.{ns}.tmp` 的档名。
fn tmp_files(dir: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.ends_with(".tmp") {
            out.push(name);
        }
    }
    out
}

#[test]
fn 写入过程中目标档要么旧全量要么新全量() {
    let dir = temp_dir("roundtrip");
    let target = dir.join("pack.json");
    let old_text = "旧".repeat(4096);
    let new_text = "新".repeat(4096);
    atomic_write_text(&target, &old_text, true, &mut Dummy::default()).unwrap();

    let stop = Arc::new(AtomicBool::new(false));
    let seen: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let reader = {
        let stop = Arc::clone(&stop);
        let seen = Arc::clone(&seen);
        let target = target.clone();
        std::thread::spawn(move || {
            while !stop.load(Ordering::SeqCst) {
                if let Ok(text) = fs::read_to_string(&target) {
                    seen.lock().unwrap().push(text);
                }
            }
        })
    };
    // 让读侧先跑起来，再写新全量（观察窗口要覆盖 rename）。
    std::thread::sleep(std::time::Duration::from_millis(50));
    atomic_write_text(&target, &new_text, true, &mut Dummy::default()).unwrap();
    stop.store(true, Ordering::SeqCst);
    reader.join().unwrap();

    let seen = seen.lock().unwrap();
    assert!(!seen.is_empty(), "读侧没有观察到任何一版内容");
    for text in seen.iter() {
        assert!(
            text == &old_text || text == &new_text,
            "观察到半截档（长度 {}）",
            text.len()
        );
    }
    assert_eq!(fs::read_to_string(&target).unwrap(), new_text);
    assert!(tmp_files(&dir).is_empty(), "写完不留 tmp");
}

#[test]
fn 残_tmp_记账且主链_仍_ok() {
    let dir = temp_dir("leftover");
    let stale = dir.join(format!("pack.json.{}.1.tmp", std::process::id()));
    fs::write(&stale, "半截").unwrap();
    let target = dir.join("pack.json");

    let mut sink = Dummy::default();
    atomic_write_text(&target, "新全量", true, &mut sink).unwrap();

    assert!(
        sink.has(Kind::AtomicWriteTmpLeft),
        "残 tmp 未记账：{:?}",
        sink.events
    );
    assert!(
        sink.events
            .iter()
            .any(|(_, note)| note.contains("pack.json")),
        "残 tmp 记账未带档名：{:?}",
        sink.events
    );
    assert_eq!(fs::read_to_string(&target).unwrap(), "新全量");
    assert!(stale.exists(), "残 tmp 只记账不删");
}

#[test]
fn 写失败后自建_tmp_已删且主链_是_err() {
    let dir = temp_dir("failure");
    // 目标是已存在的目录 ⇒ rename 步必失败（tmp 已建且写满）。
    let target = dir.join("target-dir");
    fs::create_dir_all(&target).unwrap();

    let mut sink = Dummy::default();
    let err = atomic_write_text(&target, "内容", true, &mut sink).unwrap_err();
    assert_matches!(err, Error::Io { .. });
    assert!(
        tmp_files(&dir).is_empty(),
        "写失败后残 tmp 未删：{:?}",
        tmp_files(&dir)
    );
    assert!(
        !sink.has(Kind::AtomicWriteTmpLeft),
        "自建 tmp 已删，不该记残 tmp：{:?}",
        sink.events
    );
}

#[test]
fn safe_path_拒_上跳段_绝对路径_与_前缀() {
    assert!(safe_path(Path::new("../逃逸")).is_err(), "'..' 段须拒");
    assert!(
        safe_path(Path::new("子/../../逃逸")).is_err(),
        "'..' 段须拒"
    );
    assert!(safe_path(Path::new("/etc/passwd")).is_err(), "绝对路径须拒");
    assert!(safe_path(Path::new(".")).is_err(), "空片段须拒");
    assert!(
        safe_path(Path::new("子目录/档.json")).is_ok(),
        "根下相对片段须放行"
    );
    #[cfg(windows)]
    assert!(safe_path(Path::new("C:\\越界")).is_err(), "前缀须拒");
}

#[test]
fn safe_name_只收单一路径段() {
    assert!(safe_name("").is_err(), "空名须拒");
    assert!(safe_name(".").is_err(), "相对引用须拒");
    assert!(safe_name("..").is_err(), "上跳须拒");
    assert!(safe_name("a/b").is_err(), "含分隔符须拒");
    assert!(safe_name("a\\b").is_err(), "含分隔符须拒");
    assert!(safe_name("C:档").is_err(), "含盘符须拒");
    assert_eq!(safe_name("档.json").unwrap(), "档.json");
}

#[test]
fn safe_dir_拒_上跳段_绝对路径_与非目录() {
    let dir = relative_dir("dir-ok");
    assert!(safe_dir(&dir).is_ok(), "根下相对目录须放行");
    assert!(safe_dir(Path::new("../外")).is_err(), "'..' 段须拒");
    assert!(safe_dir(&std::env::temp_dir()).is_err(), "绝对路径须拒");

    let dir_file = relative_dir("dir-file");
    let file = dir_file.join("不是目录.txt");
    fs::write(&file, "x").unwrap();
    assert!(safe_dir(&file).is_err(), "非目录须拒");

    fs::remove_dir_all(&dir).unwrap();
    fs::remove_dir_all(&dir_file).unwrap();
}

#[cfg(unix)]
#[test]
fn safe_dir_拒_目录含入外() {
    let dir = relative_dir("dir-link");
    let outside = temp_dir("outside");
    std::os::unix::fs::symlink(&outside, dir.join("link")).unwrap();
    assert!(safe_dir(&dir).is_err(), "目录内指向目录外的链接须拒");
    fs::remove_dir_all(&dir).unwrap();
}

#[cfg(unix)]
#[test]
fn safe_path_拒_realpath_越界() {
    let dir = relative_dir("path-escape");
    let outside = temp_dir("outside-path");
    std::os::unix::fs::symlink(&outside, dir.join("link")).unwrap();
    assert!(safe_path(&dir.join("link")).is_err(), "指向根外的链接须拒");
    fs::remove_dir_all(&dir).unwrap();
}

#[cfg(unix)]
#[test]
fn contained_拒_档路径等于目录本体() {
    let dir = relative_dir("contained-self");
    // 符号链接的 target 相对链接所在目录解释，故这里给绝对路径。
    let abs_dir = fs::canonicalize(&dir).unwrap();
    std::os::unix::fs::symlink(&abs_dir, dir.join("self")).unwrap();
    assert!(
        contained(&dir, "self").is_err(),
        "档 realpath 等于目录本体须拒"
    );
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn contained_拒_越界档名_并放行_正常档名() {
    let dir = relative_dir("contained");
    assert!(contained(&dir, "..").is_err(), "'..' 须拒");
    assert!(contained(&dir, ".").is_err(), "相对引用须拒");
    assert!(contained(&dir, "a/b").is_err(), "含分隔符须拒");
    assert!(
        contained(&std::env::temp_dir(), "档.json").is_err(),
        "绝对目录须拒"
    );
    assert!(contained(&dir, "档.json").is_ok(), "正常档名须放行");
    fs::remove_dir_all(&dir).unwrap();
}

#[cfg(unix)]
#[test]
fn contained_拒_realpath_越界() {
    let dir = relative_dir("contained-escape");
    let outside = temp_dir("outside-escape");
    std::os::unix::fs::symlink(&outside, dir.join("逃逸.json")).unwrap();
    assert!(contained(&dir, "逃逸.json").is_err(), "指向目录外的档须拒");
    fs::remove_dir_all(&dir).unwrap();
}
