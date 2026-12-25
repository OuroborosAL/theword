//! 回合级指纹链的用例（规格 `specs/kernel_store.md` §3 `checkpoint.rs` 测试清单第 1 条）：
//! 连续两次快照的 `prev_fingerprint` 接上次的 `head_fingerprint`；篡改 `meta.json` 任一字节后
//! 校验失败；序列化后的 `meta.json` 顶层键集恰为五键。
//!
//! 夹具说明：L1 的路径闸只收**当前工作目录下的相对片段**（`cargo test` 的工作目录是包根），
//! 故夹具建在工作目录下的相对目录里；全程不触网、不写真实账本（降级账由库内 `Ledger` 收）。

#![expect(clippy::unwrap_used, reason = "测试")]

use std::fs;
use std::path::{Path, PathBuf};

use kernel::store::checkpoint::{Checkpointer, Registry, Spec};
use serde_json::Value;
use support::assert_matches;

/// 被快照的聚合体（两个分区：`clock` 与 `weather`）。
#[derive(Debug, Default)]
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
        "tmp-checkpoint-chain-{tag}-{}-{stamp}",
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
fn 连续两次快照的_prev_接上次的_head() {
    let dir = work_dir("chain");
    let mut cp = Checkpointer::new(registry(), dir.clone()).unwrap();
    let world = World {
        clock: 7,
        weather: "rain".to_string(),
    };
    let first_path = cp.save(&world, 1).unwrap();
    let second_path = cp.save(&world, 2).unwrap();

    let first = read_value(&first_path);
    let second = read_value(&second_path);
    assert_eq!(
        second["prev_fingerprint"].as_str(),
        first["head_fingerprint"].as_str(),
        "第二个快照的 prev_fingerprint 必须接上一个快照的 head_fingerprint"
    );

    // `meta.json` 是链头指针面：它的 prev 同样接上一次的 head。
    let meta = read_value(&dir.join("meta.json"));
    assert_eq!(
        meta["prev_fingerprint"].as_str(),
        first["head_fingerprint"].as_str()
    );
    assert_eq!(
        meta["head_fingerprint"].as_str(),
        second["head_fingerprint"].as_str()
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn 篡改_meta_任一字节后校验失败() {
    let dir = work_dir("tamper");
    let mut cp = Checkpointer::new(registry(), dir.clone()).unwrap();
    let world = World {
        clock: 1,
        weather: "sun".to_string(),
    };
    cp.save(&world, 1).unwrap();

    let meta_path = dir.join("meta.json");
    let original = fs::read(&meta_path).unwrap();
    // 逐字节篡改：任一字节被改后，载入都必须失败（键面不合 / 版本不符 / 与档面对账不上）。
    // canonical 字节序不带空白，任何一个字节都落在某个值或语法里，故不存在「改了仍等价」的字节。
    for (index, _) in original.iter().enumerate() {
        let mut tampered = original.clone();
        let Some(slot) = tampered.get_mut(index) else {
            continue;
        };
        *slot ^= 0x01;
        fs::write(&meta_path, &tampered).unwrap();
        let mut sink = World::default();
        let err = cp.load_latest(&mut sink, None).unwrap_err();
        assert_matches!(
            err,
            kernel::store::Snap::Corrupt { .. } | kernel::store::Snap::VersionMismatch { .. }
        );
    }
    fs::write(&meta_path, &original).unwrap();

    // 篡改被还原后，载入恢复成功（证明失败面来自篡改本身，不是夹具坏了）。
    let mut sink = World::default();
    let report = cp.load_latest(&mut sink, None).unwrap();
    assert_eq!(report.round_no, 1);
    assert_eq!(sink.clock, 1);
    assert_eq!(sink.weather, "sun");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn meta_顶层键集恰为五键() {
    let dir = work_dir("keys");
    let mut cp = Checkpointer::new(registry(), dir.clone()).unwrap();
    let world = World {
        clock: 3,
        weather: "cloud".to_string(),
    };
    cp.save(&world, 5).unwrap();

    let meta = read_value(&dir.join("meta.json"));
    let obj = meta.as_object().unwrap();
    assert_eq!(obj.len(), 5, "meta.json 顶层键集恰为五键");
    for key in [
        "version",
        "generation",
        "created_wall",
        "head_fingerprint",
        "prev_fingerprint",
    ] {
        assert!(obj.contains_key(key), "meta.json 缺键 {key}");
    }

    let _ = fs::remove_dir_all(&dir);
}
