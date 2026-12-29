//! 视线模块的验收用例。
//!
//! 全部零网络：夹具是纯内存的 `kernel::engine::space::Space` 与 `sight` 参数 JSON。

#![expect(clippy::unwrap_used, reason = "测试")]
#![expect(clippy::expect_used, reason = "测试")]

use std::collections::{BTreeMap, BTreeSet};

use kernel::engine::space::{Cell, Space};
use serde_json::json;
use support::assert_matches;
use world::mech::sight::{
    self, Cache, Observer, Params, Subject, can_see, light_at, light_field, sight_field,
};
use world::mech::{Config, Error};

/// 造一个 5×1 的地面空间（一层）。
fn space() -> Space {
    let mut s = Space::new(5, 1, (0, 0));
    let _layer = s.layer(0);
    s
}

/// 造一份视线参数（`sight` 段 10 键）。
fn params() -> Params {
    let value = json!({
        "light_decay": 0.80,
        "light_min": 0.05,
        "fog_k": 0.32,
        "dust_block": 225,
        "daylight_default": 0.55,
        "dark_light": 0.12,
        "sight_range": 60,
        "hear_radius": 12.0,
        "floor_weight": 3.0,
        "sight_dust_damp": 0.85,
    });
    serde_json::from_value(value).expect("视线参数应可反序列化")
}

/// 两名占用者：一左一右，各在三格与一格处。
fn occupants() -> BTreeMap<String, Cell> {
    let mut map = BTreeMap::new();
    map.insert("阿甲".to_string(), Cell(0, 0, 0));
    map.insert("阿乙".to_string(), Cell(0, 3, 0));
    map
}

/// 观察者 / 目标靠类型区分，方向恒为「观察者格 → 目标格」。
#[test]
fn observer_subject_direction_is_explicit() {
    let space = space();
    let params = params();
    let occupants = occupants();
    let target_cell = *occupants.get("阿乙").unwrap();
    assert_eq!(target_cell, Cell(0, 3, 0));
    let dark = light_field(&space, &params, Some(0.0));
    let lamps: BTreeSet<Cell> = BTreeSet::from([target_cell]);
    let observer = Observer(Cell(0, 0, 0));
    let subject = Subject(target_cell);
    // 目标自带灯 ⇒ 可见（「提灯者自曝」）。
    assert!(can_see(
        &space,
        Some(&dark),
        Some(&lamps),
        observer,
        subject
    ));
    // 目标不带灯且处在暗处 ⇒ 不可见（亮度判据）。
    assert!(!can_see(&space, Some(&dark), None, observer, subject));
    // 方向传反：目标换成暗处的观察者格 ⇒ 不可见（传反在答案上可观察）。
    assert!(!can_see(
        &space,
        Some(&dark),
        Some(&lamps),
        Observer(target_cell),
        Subject(Cell(0, 0, 0))
    ));
}

/// `Witnesses` 走具名字段；「谁能看见谁」在目击者判定与可见场查询两处同答案。
#[test]
fn witnesses_use_named_fields_and_match_visibility_query() {
    let space = space();
    let params = params();
    let light = light_field(&space, &params, Some(0.55));
    let occupants = occupants();
    let at = Cell(0, 4, 0);
    let witnesses =
        sight::witnesses_of(&space, &at, &occupants, Some(&light), None).expect("目击者判定应成功");
    let by_field: BTreeSet<&str> = occupants
        .iter()
        .filter(|(_, cell)| sight_field(&space, cell).contains(&at))
        .map(|(name, _)| name.as_str())
        .collect();
    let by_witness: BTreeSet<&str> = witnesses.observers.iter().map(|n| n.as_str()).collect();
    assert_eq!(by_witness, by_field);
    assert_eq!(by_witness, BTreeSet::from(["阿甲", "阿乙"]));
    assert!(witnesses.subjects.is_empty());
}

/// 无光且目标隔墙 ⇒ 双方都不在结果里。
#[test]
fn no_light_and_wall_leaves_both_sides_out() {
    let mut space = space();
    space.layer(0).blocked_mut()[2] = true;
    let params = params();
    let dark = light_field(&space, &params, Some(0.0));
    let occupants = occupants();
    let at = Cell(0, 4, 0);
    let witnesses =
        sight::witnesses_of(&space, &at, &occupants, Some(&dark), None).expect("目击者判定应成功");
    assert!(witnesses.observers.is_empty());
    assert!(witnesses.subjects.is_empty());
}

/// `space.invalidate` 之后掩膜缓存失效（修订号变化 ⇒ 重算，命中计数归零）。
#[test]
fn mask_cache_invalidates_on_space_invalidate() {
    let mut space = space();
    let params = params();
    let mut cache = Cache::new();
    let _first = cache.light_field(&space, &params, Some(0.55));
    assert_eq!(cache.hits(), 0);
    let before = cache.light_field(&space, &params, Some(0.55));
    assert!(cache.hits() > 0);
    space.layer(0).blocked_mut()[2] = true;
    let rev = space.revision();
    space.invalidate();
    assert_ne!(space.revision(), rev);
    let after = cache.light_field(&space, &params, Some(0.55));
    assert_eq!(cache.hits(), 0);
    assert_ne!(
        light_at(&before, &Cell(0, 2, 0)),
        light_at(&after, &Cell(0, 2, 0))
    );
}

/// 环境天光缺失（`None`）不得回落成 `daylight_default` 白天；显式缺省白天仍照亮室外。
#[test]
fn missing_daylight_is_not_treated_as_default_day() {
    let space = space();
    let params = params();
    let missing = light_field(&space, &params, None);
    let day = light_field(&space, &params, Some(params.daylight_default));
    let cell = Cell(0, 2, 0);
    assert_eq!(
        light_at(&missing, &cell),
        0.0,
        "未知天光 ⇒ 室外格亮度 0，不代入 daylight_default"
    );
    assert_eq!(light_at(&day, &cell), params.daylight_default);
    assert!(!can_see(
        &space,
        Some(&missing),
        None,
        Observer(Cell(0, 0, 0)),
        Subject(Cell(0, 3, 0))
    ));
    assert!(can_see(
        &space,
        Some(&day),
        None,
        Observer(Cell(0, 0, 0)),
        Subject(Cell(0, 3, 0))
    ));
}

/// 事发现场格不在空间内 ⇒ `Err`（本模块无自有错误枚举）。
#[test]
fn witnesses_of_rejects_cell_outside_space() {
    let space = space();
    let occupants = occupants();
    let err = sight::witnesses_of(&space, &Cell(7, 0, 0), &occupants, None, None)
        .expect_err("不存在的层应被拒");
    assert_matches!(
        err,
        Error::Config {
            why: Config::MissingKey { .. },
            ..
        }
    );
}
