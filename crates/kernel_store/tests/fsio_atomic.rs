//! 原子写薄壳的用例：残 tmp 记账口径、写入失败不改字节、durable 落完整内容、原子写单源。
//!
//! 口径说明（`sync_all` 先于 `rename`）：写序 `write_all` → `sync_all` → `rename` 由 L1
//! 唯一原语 `kernel_schema::fsio::atomic_write_text` 固定（实现见
//! `kernel_schema/src/fsio.rs` 的 `atomic_write_flushed`：先 `write_all`、再按 `durable`
//! 触发 `sync_all`、最后 `rename`），其同步动作的注入 seam 是 L1 的私有 `Flush`，
//! 域内不可见。故本用例在本层可观测的等价断言是「目标档在全量写完前从不被看到
//! 半截内容」（非原子写会露半截），以及「写失败时目标位置字节不变」。
//!
//! 全在临时目录内做，绝不触网。

#![expect(clippy::unwrap_used, reason = "测试")]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use kernel_schema::port::{Ctx, Kind, Loud, Sink};
use kernel_store::fsio::write_text;
use support::assert_matches;

/// 假 Sink：收集降级 / 丢弃条目（不落真账本）。
#[derive(Default)]
struct Recorder {
    degrades: Vec<(Kind, String)>,
    drops: Vec<(Kind, String)>,
}

impl Sink for Recorder {
    fn degrade(&mut self, kind: Kind, _ctx: Ctx<'_>, note: &str) {
        self.degrades.push((kind, note.to_string()));
    }

    fn drop_item(&mut self, kind: Kind, _ctx: Ctx<'_>, note: &str) {
        self.drops.push((kind, note.to_string()));
    }

    fn tick(&mut self, _kind: Kind, _n: u64) {}

    fn fail(&mut self, kind: Kind, _ctx: Ctx<'_>, note: &str) -> Loud {
        Loud {
            kind,
            note: note.to_string(),
        }
    }
}

/// 唯一临时目录（带 tag 与纳秒戳，避免并行用例互撞）。
fn temp_dir(tag: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "kernel-store-fsio-atomic-{tag}-{}-{stamp}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn 残_tmp_按名形状_逐个_记账_且_主链_仍_ok() {
    let dir = temp_dir("leftover");
    // 名形状 `^.+\.\d+\.\d+\.tmp$`：命中。
    let hit = dir.join("pack.json.111.222.tmp");
    // 少一段数字段：不命中。
    let miss_one = dir.join("pack.json.111.tmp");
    // 后缀段不是数字：不命中。
    let miss_word = dir.join("pack.json.pid.222.tmp");
    // 根本不是 tmp 后缀：不命中。
    let miss_suffix = dir.join("pack.json.tmp");
    for file in [&hit, &miss_one, &miss_word, &miss_suffix] {
        fs::write(file.as_path(), "半截").unwrap();
    }

    let target = dir.join("pack.json");
    let mut rec = Recorder::default();
    write_text(&target, "新全量", true, &mut rec).unwrap();

    assert_eq!(
        fs::read_to_string(&target).unwrap(),
        "新全量",
        "主链仍应 Ok"
    );
    assert_eq!(
        rec.degrades.len(),
        1,
        "只有名形状匹配的残 tmp 被记账：{:?}",
        rec.degrades
    );
    assert_eq!(rec.degrades[0].0, Kind::AtomicWriteTmpLeft);
    assert_eq!(rec.degrades[0].1, "fsio.tmp_cleanup", "note 串固定");
    assert!(rec.drops.is_empty(), "残 tmp 不是丢弃面");
}

#[test]
fn 写失败时_目标位置_字节不变() {
    let dir = temp_dir("failure");
    // 目标路径的父路径是一个普通文件 ⇒ 建 tmp 失败（IO 失败面）。
    let blocker = dir.join("blocker");
    fs::write(&blocker, "原字节").unwrap();
    let target = blocker.join("pack.json");

    let mut rec = Recorder::default();
    let err = write_text(&target, "新全量", true, &mut rec).unwrap_err();

    assert_matches!(err, kernel_store::Error::Fs(_));
    assert_eq!(
        fs::read_to_string(&blocker).unwrap(),
        "原字节",
        "目标位置字节不得变"
    );
}

#[test]
fn durable_真_假_都_落_完整_内容_且_不留_残_tmp() {
    for durable in [true, false] {
        let tag = if durable { "durable" } else { "plain" };
        let dir = temp_dir(tag);
        let target = dir.join("pack.json");
        fs::write(&target, "旧全量").unwrap();

        let mut rec = Recorder::default();
        write_text(&target, "新全量", durable, &mut rec).unwrap();

        assert_eq!(fs::read_to_string(&target).unwrap(), "新全量");
        for entry in fs::read_dir(&dir).unwrap() {
            let name = entry.unwrap().file_name().to_string_lossy().into_owned();
            assert!(!name.ends_with(".tmp"), "写完不得留残 tmp：{name}");
        }
        assert!(rec.degrades.is_empty(), "干净目录不该有残 tmp 记账");
    }
}

#[test]
fn 写入期间_目标档_不出现_半截内容() {
    let dir = temp_dir("atomic");
    let target = dir.join("pack.json");
    fs::write(&target, "旧全量").unwrap();
    let payload = "x".repeat(2 * 1024 * 1024);

    let stop = Arc::new(AtomicBool::new(false));
    let observed: Arc<Mutex<Vec<u64>>> = Arc::new(Mutex::new(Vec::new()));
    let watcher = {
        let stop = Arc::clone(&stop);
        let observed = Arc::clone(&observed);
        let target = target.clone();
        std::thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                if let Ok(meta) = fs::metadata(&target) {
                    observed.lock().unwrap().push(meta.len());
                }
                std::thread::sleep(std::time::Duration::from_micros(200));
            }
        })
    };

    let mut rec = Recorder::default();
    write_text(&target, &payload, true, &mut rec).unwrap();

    stop.store(true, Ordering::Relaxed);
    watcher.join().unwrap();

    let old_len = u64::try_from("旧全量".len()).unwrap();
    let new_len = u64::try_from(payload.len()).unwrap();
    let seen = observed.lock().unwrap().clone();
    for len in seen {
        assert!(
            len == old_len || len == new_len,
            "目标档出现过半截内容：{len} 字节（只许 {old_len} 或 {new_len}）"
        );
    }
    assert_eq!(fs::read_to_string(&target).unwrap().len(), payload.len());
}

#[test]
fn 原子写原语_单源_本_crate_不另立() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let own = manifest.join("src");
    assert!(
        !has_definition(&own, "fn atomic_write_"),
        "本 crate 不得另立原子写实现（单源判据）"
    );
    // 路径口径：规格 §1.7 注 3 与 §12.4 把四闸与原子写原语的唯一实现钉在
    // **`crates/kernel_schema/src/fsio.rs`**（workspace 根 `Cargo.toml` 的 members 是
    // `crates/*`，故 L1 落在 `crates/kernel_schema`，不是 workspace 根下的 `kernel_schema`）。
    // 本行原先写 `../../kernel_schema/...`，从 `crates/kernel_store` 上溯两级会指到不存在的
    // 目录，判据恒假；此处只修正被测路径，判据语义（L1 是原子写单源、本 crate 不另立）不变。
    let l1 = manifest.join("../kernel_schema/src/fsio.rs");
    assert!(
        has_definition(&l1, "fn atomic_write_"),
        "L1 原子写原语应落在 kernel_schema/src/fsio.rs"
    );
}

/// 路径（文件或目录树）里是否出现给定文本的定义点（注释行不算，免去文档里的字面量误判）。
fn has_definition(path: &Path, needle: &str) -> bool {
    if path.is_file() {
        let Ok(text) = fs::read_to_string(path) else {
            return false;
        };
        return text
            .lines()
            .any(|line| !line.trim_start().starts_with("//") && line.contains(needle));
    }
    let Ok(entries) = fs::read_dir(path) else {
        return false;
    };
    for entry in entries.flatten() {
        if has_definition(&entry.path(), needle) {
            return true;
        }
    }
    false
}
