//! `world::mech::obsface` 集成用例：空表 / 坏行 / 闭集 / 长度越界 / 档位覆盖出声。
//!
//! 纪律：零网络（夹具是本地临时目录里的 af_world 文件）；行表判据 fail-closed；
//! 未命中档出声但**不阻断**（返回值仍是 `Ok`，账上留痕）。

#![expect(clippy::unwrap_used, reason = "测试")]

#[path = "mech_common/mod.rs"]
mod common;

use std::path::{Path, PathBuf};

use kernel::schema::port::{Ctx, Kind, Loud, Sink};
use support::assert_matches;

use world::mech::obsface::{
    Error, Row, Tier, book_daylight, climate_override, validate_light_rows, validate_light_rows_in,
};
use world::mech::worldview::load;

/// af_world 夹具：气候域命中「干旱」。
const CLIMATE_ARID: &str = r#"{
  "version": 1,
  "producer": "decon.psyche.p4_world",
  "world_class": {"era": "唐末"},
  "world_rules": [],
  "world_baseline": {
    "地理": ["北境多山"],
    "经济": ["盐铁为大宗"],
    "气候": ["终年干旱"]
  },
  "world_chain": "链"
}"#;

/// af_world 夹具：气候域行未命中任何档位。
const CLIMATE_UNMATCHED: &str = r#"{
  "version": 1,
  "producer": "decon.psyche.p4_world",
  "world_class": {"era": "唐末"},
  "world_rules": [],
  "world_baseline": {
    "地理": ["北境多山"],
    "气候": ["风雨无常"]
  },
  "world_chain": "链"
}"#;

/// af_world 夹具：气候域缺（域缺是数据真值，不是坏行）。
const NO_CLIMATE: &str = r#"{
  "version": 1,
  "producer": "decon.psyche.p4_world",
  "world_class": {"era": "唐末"},
  "world_rules": [],
  "world_baseline": {
    "地理": ["北境多山"],
    "经济": ["盐铁为大宗"]
  },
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

/// 造一行书载光线观察行。
fn row(text: &str, char_start: usize) -> Row {
    Row {
        text: text.to_string(),
        char_start,
    }
}

#[test]
fn 空行表_走缺省天光公式() {
    let empty: Vec<Row> = Vec::new();
    assert_eq!(book_daylight(&empty).unwrap(), None);
}

#[test]
fn 天黑天亮_折算成天光值() {
    let dark = book_daylight(&[row("天黑", 0)]).unwrap();
    assert_eq!(dark, Some(0.0));
    let bright = book_daylight(&[row("天亮", 0)]).unwrap();
    assert!(bright.is_some_and(|value| value > 0.0));
}

#[test]
fn 坏行_行形坏即拒_诊断带来源与行号() {
    let rows = vec![row("天黑", 0), row("阴天", 4)];
    let err = validate_light_rows(&rows).unwrap_err();
    assert_matches!(
        err,
        Error::BadRow {
            source: "light_obs",
            line: 2,
            ..
        }
    );
    // 同一条判据也拦住天光折算（fail-closed）。
    let err = book_daylight(&rows).unwrap_err();
    assert_matches!(
        err,
        Error::BadRow {
            source: "light_obs",
            line: 2,
            ..
        }
    );
}

#[test]
fn 文本不在闭集内_即拒() {
    let rows = vec![row("阴雨", 0)];
    let err = validate_light_rows(&rows).unwrap_err();
    assert_matches!(
        err,
        Error::BadRow {
            source: "light_obs",
            line: 1,
            ..
        }
    );
}

#[test]
fn 字符位越出原文长度_即拒() {
    let rows = vec![row("天黑", 99)];
    let err = validate_light_rows_in(&rows, 10).unwrap_err();
    assert_matches!(
        err,
        Error::BadRow {
            source: "light_obs",
            line: 1,
            ..
        }
    );
    // 长度判据之外，行文本仍须在天光闭集内。
    let ok = validate_light_rows_in(&[row("天黑", 3)], 10);
    assert!(ok.is_ok());
}

#[test]
fn 气候档位命中_给覆盖值面() {
    let tmp = common::Tmp::new("obsface").unwrap();
    let path = write_fixture(tmp.path(), "arid.json", CLIMATE_ARID);
    let mut sink = Fake::default();
    let view = load(&path, &mut sink).unwrap();

    let over = climate_override(&view, &mut sink).unwrap();

    assert_eq!(over.tier, Some(Tier::Arid));
    assert_eq!(over.values.get("dose_rate"), Some(&0.15));
    assert!(sink.kinds.is_empty());
}

#[test]
fn 气候档未命中_出声但不阻断() {
    let tmp = common::Tmp::new("obsface").unwrap();
    let path = write_fixture(tmp.path(), "unmatched.json", CLIMATE_UNMATCHED);
    let mut sink = Fake::default();
    let view = load(&path, &mut sink).unwrap();

    let over = climate_override(&view, &mut sink).unwrap();

    assert_eq!(over.tier, None);
    assert!(over.values.is_empty());
    // 出声留痕：账上恰一条降级记录。
    assert_eq!(sink.kinds, vec![Kind::WorldviewAfReject]);
}

#[test]
fn 气候域缺_零行为不冒充() {
    let tmp = common::Tmp::new("obsface").unwrap();
    let path = write_fixture(tmp.path(), "noclimate.json", NO_CLIMATE);
    let mut sink = Fake::default();
    let view = load(&path, &mut sink).unwrap();

    let over = climate_override(&view, &mut sink).unwrap();

    assert_eq!(over.tier, None);
    assert!(over.values.is_empty());
    assert!(sink.kinds.is_empty());
}
