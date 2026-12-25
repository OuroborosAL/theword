//! `world::mech::worldview` 集成用例：四键透传 / 拒收三支 / 三态诊断 / 落账。
//!
//! 纪律：
//!
//! - **四字段私有**：本文件只经四个 `&self` 访问器取值（外部改写编译不过——
//!   私有性由类型层固化，本文件不写任何字段改写）。
//! - **零网络**：夹具是本地临时目录里的 af_world 文件（文件缝六键契约）。
//! - **拒收不出半截对象**：三支拒收都断言 `Err(AfWorldReject { .. })`。

#![expect(clippy::unwrap_used, reason = "测试")]

#[path = "mech_common/mod.rs"]
mod common;

use std::path::{Path, PathBuf};

use kernel::schema::port::{Ctx, Kind, Loud, Sink};
use support::assert_matches;

use world::mech::worldview::{State, diagnose, load};
use world::mech::{Error, Reject};

/// 合形 af_world 夹具（六键；四个数据键各带可逐字比对的取值）。
const GOOD: &str = r#"{
  "version": 1,
  "producer": "decon.psyche.p4_world",
  "world_class": {"era": "唐末", "type": null, "samples": 3},
  "world_rules": ["关外风沙紧", "驿道年久失修"],
  "world_baseline": {
    "地理": ["北境多山"],
    "经济": ["盐铁为大宗"],
    "气候": ["终年干旱"]
  },
  "world_chain": "北—南链路"
}"#;

/// 陈腐夹具：`version` ≠ 1。
const STALE: &str = r#"{
  "version": 2,
  "producer": "decon.psyche.p4_world",
  "world_class": {"era": "唐末"},
  "world_rules": [],
  "world_baseline": {},
  "world_chain": "链"
}"#;

/// 形状不合夹具：`world_rules` 不是列表。
const BAD_SHAPE: &str = r#"{
  "version": 1,
  "producer": "decon.psyche.p4_world",
  "world_class": {"era": "唐末"},
  "world_rules": "不是列表",
  "world_baseline": {},
  "world_chain": "链"
}"#;

/// 假账本：只记 kind（不落盘、不联网）。
#[derive(Default)]
struct Fake {
    /// 已落账的 kind（按落账序）。
    kinds: Vec<Kind>,
}

impl Sink for Fake {
    fn degrade(&mut self, kind: Kind, _ctx: Ctx<'_>, _note: &str) {
        self.kinds.push(kind);
    }
    fn drop_item(&mut self, kind: Kind, _ctx: Ctx<'_>, _note: &str) {
        self.kinds.push(kind);
    }
    fn tick(&mut self, kind: Kind, _n: u64) {
        self.kinds.push(kind);
    }
    fn fail(&mut self, kind: Kind, _ctx: Ctx<'_>, _note: &str) -> Loud {
        self.kinds.push(kind);
        Loud {
            kind,
            note: "fake".to_string(),
        }
    }
}

/// 写夹具文件（临时目录内）。
fn write_fixture(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, body).unwrap();
    path
}

/// 取访问器返回的字符串列表（便于与字面量逐字比对）。
fn texts(rows: &[String]) -> Vec<&str> {
    rows.iter().map(String::as_str).collect()
}

#[test]
fn 四键逐字透传_不截断不加工() {
    let tmp = common::Tmp::new("worldview").unwrap();
    let path = write_fixture(tmp.path(), "af_world.json", GOOD);
    let mut sink = Fake::default();

    let view = load(&path, &mut sink).unwrap();

    assert_eq!(
        texts(view.constraints()),
        vec!["关外风沙紧", "驿道年久失修"]
    );
    assert_eq!(texts(view.geo_hints()), vec!["北境多山"]);
    assert_eq!(texts(view.econ_hints()), vec!["盐铁为大宗"]);
    let era = view.era_view();
    assert_eq!(era.get("era").map(String::as_str), Some("唐末"));
    assert_eq!(era.get("地理").map(String::as_str), Some("北境多山"));
    assert_eq!(era.get("经济").map(String::as_str), Some("盐铁为大宗"));
    assert_eq!(era.get("气候").map(String::as_str), Some("终年干旱"));
    assert_eq!(
        era.get("world_chain").map(String::as_str),
        Some("北—南链路")
    );
    // 装载成功不落账（出声只发生在拒收面）。
    assert!(sink.kinds.is_empty());
}

#[test]
fn 拒收_产物缺_出账并回拒收错型() {
    let tmp = common::Tmp::new("worldview").unwrap();
    let path = tmp.path().join("af_world.json");
    let mut sink = Fake::default();

    let err = load(&path, &mut sink).unwrap_err();

    assert_matches!(err, Error::AfWorldReject { path: p, why: Reject::Missing } if p == path);
    assert_eq!(sink.kinds, vec![Kind::WorldviewAfWorldProducerMissing]);
}

#[test]
fn 拒收_版本陈腐_出账并回拒收错型() {
    let tmp = common::Tmp::new("worldview").unwrap();
    let path = write_fixture(tmp.path(), "af_world.json", STALE);
    let mut sink = Fake::default();

    let err = load(&path, &mut sink).unwrap_err();

    assert_matches!(err, Error::AfWorldReject { path: p, why: Reject::Stale } if p == path);
    assert_eq!(sink.kinds, vec![Kind::WorldviewAfReject]);
}

#[test]
fn 拒收_形状不合_出账并回拒收错型() {
    let tmp = common::Tmp::new("worldview").unwrap();
    let path = write_fixture(tmp.path(), "af_world.json", BAD_SHAPE);
    let mut sink = Fake::default();

    let err = load(&path, &mut sink).unwrap_err();

    assert_matches!(err, Error::AfWorldReject { path: p, why: Reject::ShapeMismatch } if p == path);
    assert_eq!(sink.kinds, vec![Kind::WorldviewAfReject]);
}

#[test]
fn 诊断三态_不是失败面() {
    let tmp = common::Tmp::new("worldview").unwrap();
    let good = write_fixture(tmp.path(), "good.json", GOOD);
    let stale = write_fixture(tmp.path(), "stale.json", STALE);
    let missing = tmp.path().join("absent.json");

    assert_eq!(diagnose(&good), State::Ok);
    assert_eq!(diagnose(&stale), State::Stale);
    assert_eq!(diagnose(&missing), State::Missing);
}
