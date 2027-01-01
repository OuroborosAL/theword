//! 分区快照面的用例（规格 `specs/kernel_store.md` §3 `checkpoint.rs` 测试清单第 2 条）：
//! 未注册必集分区 → `Err(..PartitionNotRegistered { .. })`；档版本不符 →
//! `Err(..VersionMismatch { .. })`；`expect_generation` 不符 → `Err(..GenerationMismatch { .. })`；
//! 载入闸序倒置不半载（闸全过前 `source` 不被改动）。
//!
//! 夹具说明：L1 的路径闸只收**当前工作目录下的相对片段**（`cargo test` 的工作目录是包根），
//! 故夹具建在工作目录下的相对目录里；全程不触网。

#![expect(clippy::unwrap_used, reason = "测试")]

use std::fs;
use std::path::{Path, PathBuf};

use kernel::store::checkpoint::{Checkpointer, Registry, Spec};
use serde_json::Value;
use support::assert_matches;

/// 被快照的聚合体（两个分区：`clock` 与 `weather`）。
///
/// 实现 `PartialEq` 是为了断言「闸未过时世界逐字段不变」（零半载）。
#[derive(Debug, Default, PartialEq, Eq)]
struct World {
    clock: i64,
    weather: String,
}

/// 建一个注册了两个分区的注册表（分区名取自 L1 `PARTITIONS` 闭集）。
fn registry() -> Registry<World> {
    let mut reg = Registry::new();
    reg.register(Spec {
        name: "clock",
        to_state: Box::new(|w: &World| Ok(serde_json::json!({ "clock": w.clock }))),
        from_state: Box::new(|w: &mut World, v: Value| {
            w.clock = v.get("clock").and_then(Value::as_i64).unwrap_or_default();
            Ok(())
        }),
    })
    .unwrap();
    reg.register(Spec {
        name: "weather",
        to_state: Box::new(|w: &World| Ok(serde_json::json!({ "weather": w.weather }))),
        from_state: Box::new(|w: &mut World, v: Value| {
            w.weather = v
                .get("weather")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            Ok(())
        }),
    })
    .unwrap();
    reg
}

/// 工作目录下的唯一夹具目录（相对路径；闸的作用域是工作目录之下的相对片段）。
fn work_dir(tag: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = PathBuf::from(format!(
        "tmp-checkpoint-partitions-{tag}-{}-{stamp}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// 读一个 JSON 档为值树。
fn read_value(path: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn 未注册必集分区_被拒() {
    let dir = work_dir("unregistered");
    let mut reg = Registry::new();
    // ① 分区名不在 L1 `PARTITIONS` 必集闭集内 → 拒。
    let err = reg
        .register(Spec {
            name: "not_a_partition",
            to_state: Box::new(|_w: &World| Ok(Value::Null)),
            from_state: Box::new(|_w: &mut World, _v: Value| Ok(())),
        })
        .unwrap_err();
    assert_matches!(
        err,
        kernel::store::Snap::PartitionNotRegistered { name } if name == "not_a_partition"
    );

    // ② 重名注册 → 同样拒。
    let mut reg = registry();
    let err = reg
        .register(Spec {
            name: "clock",
            to_state: Box::new(|_w: &World| Ok(Value::Null)),
            from_state: Box::new(|_w: &mut World, _v: Value| Ok(())),
        })
        .unwrap_err();
    assert_matches!(
        err,
        kernel::store::Snap::PartitionNotRegistered { name } if name == "clock"
    );

    // ③ 档里有必集分区而册里没注册 → 载入面拒（零半载：世界未被改动）。
    let mut cp = Checkpointer::new(registry(), dir.clone()).unwrap();
    let world = World {
        clock: 4,
        weather: "fog".to_string(),
    };
    cp.save(&world, 1).unwrap();

    let mut thin = Registry::new();
    thin.register(Spec {
        name: "clock",
        to_state: Box::new(|w: &World| Ok(serde_json::json!({ "clock": w.clock }))),
        from_state: Box::new(|w: &mut World, v: Value| {
            w.clock = v.get("clock").and_then(Value::as_i64).unwrap_or_default();
            Ok(())
        }),
    })
    .unwrap();
    let mut cp = Checkpointer::new(thin, dir.clone()).unwrap();
    let mut sink = World::default();
    let err = cp.load_latest(&mut sink, None).unwrap_err();
    assert_matches!(
        err,
        kernel::store::Snap::PartitionNotRegistered { name } if name == "weather"
    );
    assert_eq!(sink.clock, 0, "闸没过之前世界不得被改动");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn 档版本不符_被拒() {
    let dir = work_dir("version");
    let mut cp = Checkpointer::new(registry(), dir.clone()).unwrap();
    let world = World {
        clock: 9,
        weather: "hail".to_string(),
    };
    let archive = cp.save(&world, 1).unwrap();

    // 把档里的契约版本改成别的值 → 版本闸拒（不建迁移入口）。
    let mut value = read_value(&archive);
    value["version"] = Value::from(999_i64);
    fs::write(&archive, serde_json::to_string(&value).unwrap()).unwrap();

    let mut sink = World::default();
    let err = cp.load_latest(&mut sink, None).unwrap_err();
    assert_matches!(err, kernel::store::Snap::VersionMismatch { .. });
    assert_eq!(sink.clock, 0, "闸没过之前世界不得被改动");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn expect_generation_不符_被拒() {
    let dir = work_dir("generation");
    let mut cp = Checkpointer::new(registry(), dir.clone()).unwrap();
    let world = World {
        clock: 2,
        weather: "snow".to_string(),
    };
    cp.save(&world, 1).unwrap();

    let mut sink = World::default();
    let err = cp.load_latest(&mut sink, Some(999)).unwrap_err();
    assert_matches!(err, kernel::store::Snap::GenerationMismatch { .. });
    assert_eq!(sink.clock, 0, "闸没过之前世界不得被改动");

    // 代际相符时载入成功，两个分区都回填。
    let mut sink = World::default();
    let report = cp.load_latest(&mut sink, Some(1)).unwrap();
    assert_eq!(report.generation, 1);
    assert_eq!(report.partitions_loaded, vec!["clock", "weather"]);
    assert_eq!(sink.clock, 2);
    assert_eq!(sink.weather, "snow");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn 闸未过_世界不被改动() {
    let dir = work_dir("half-load");
    let mut cp = Checkpointer::new(registry(), dir.clone()).unwrap();
    let world = World {
        clock: 11,
        weather: "clear".to_string(),
    };
    let archive = cp.save(&world, 1).unwrap();

    // 把档的键面改成不合（多喂一个键）→ 档面闸拒；世界一个字节都不许动。
    let mut value = read_value(&archive);
    value["extra_key"] = Value::from(1_i64);
    fs::write(&archive, serde_json::to_string(&value).unwrap()).unwrap();

    let mut sink = World::default();
    let err = cp.load_latest(&mut sink, None).unwrap_err();
    assert_matches!(err, kernel::store::Snap::Corrupt { .. });
    assert_eq!(sink, World::default(), "闸全过之前世界不得被改动（零半载）");

    let _ = fs::remove_dir_all(&dir);
}
