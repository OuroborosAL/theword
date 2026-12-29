//! 天气模块的验收用例。
//!
//! 全部零网络：夹具是纯内存的 `kernel::engine::space::Space` 与天气参数 JSON。

#![expect(clippy::unwrap_used, reason = "测试")]
#![expect(clippy::expect_used, reason = "测试")]

use kernel::engine::space::Space;
use serde_json::json;
use support::assert_matches;
use world::mech::sight;
use world::mech::weather::{self, Weather};
use world::mech::{Config, Error};

/// 造一个 5×1 的地面空间（一层）。
fn space() -> Space {
    let mut s = Space::new(5, 1, (0, 0));
    let _layer = s.layer(0);
    s
}

/// 造一份天气参数（`[weather]` 的 11 个冻结键）。
fn params(tier_bounds: [f64; 4], forced_level: Option<f64>) -> Weather {
    params_with_enabled(true, tier_bounds, forced_level)
}

/// 同上，但可关断 `[weather].enabled`。
fn params_with_enabled(enabled: bool, tier_bounds: [f64; 4], forced_level: Option<f64>) -> Weather {
    let value = json!({
        "enabled": enabled,
        "period": 16.0,
        "speed": 3.2,
        "peak": 0.85,
        "indoor_factor": 0.22,
        "dose_rate": 0.075,
        "dose_decay": 0.975,
        "band_w": 58.0,
        "tier_bounds": tier_bounds,
        "canvas_cap": 200000,
        "forced_level": forced_level,
    });
    serde_json::from_value(value).expect("天气参数应可反序列化")
}

/// `enabled: false` ⇒ 尘强恒 0、档位 1「无风」、各层保底尘（`worldsim/weather.py:193`）。
///
/// `forced_level` 给到强沙尘暴档也不得越过门控：`enabled` 是冻结节，关断即整条强度
/// 曲线与强制锁态一并失效。
#[test]
fn disabled_weather_keeps_zero_level_and_base_dust() {
    let mut space = space();
    let base = [3u8, 7, 11, 5, 9];
    space.layer(0).dust_mut().copy_from_slice(&base);
    let mut w = Weather::new(
        &space,
        params_with_enabled(false, [0.05, 0.2, 0.42, 0.65], Some(0.9)),
        0.0,
    )
    .expect("四界递增应构造成功");

    let sky = w.tick(5);

    assert_eq!(sky.level, 0.0, "enabled=false ⇒ 尘强恒 0：{sky:?}");
    assert_eq!(sky.tier, 1, "档位 1（无风）");
    assert_eq!(sky.text, "无风", "五档文案首档逐字");
    assert_eq!(sky.round, 5);
    assert_eq!(w.level(), 0.0);
    assert_eq!(
        w.dust().get(&0).map(Vec::as_slice),
        Some(base.as_slice()),
        "各层保底尘（不推进尘带）"
    );
}

/// 四界非严格递增 ⇒ 构造期 `Err`（不留给运行期断言）。
#[test]
fn tier_bounds_not_increasing_rejected_at_construction() {
    let space = space();
    let bad = params([0.2, 0.1, 0.42, 0.65], None);
    let err = Weather::new(&space, bad, 0.0).expect_err("四界非严格递增必须在构造期被闸住");
    assert_matches!(
        err,
        Error::Config {
            why: Config::OutOfRange { .. },
            ..
        }
    );
}

/// 同一 `round_no` 两次 `tick` 逐字相等。
#[test]
fn tick_is_reproducible_for_same_round() {
    let space = space();
    let mut w = Weather::new(&space, params([0.05, 0.2, 0.42, 0.65], None), 0.0)
        .expect("四界递增应构造成功");
    let first = w.tick(3);
    let second = w.tick(3);
    assert_eq!(first, second);
    assert_eq!(first.round, 3);
    let mut other = Weather::new(&space, params([0.05, 0.2, 0.42, 0.65], None), 0.0)
        .expect("四界递增应构造成功");
    assert_eq!(other.tick(3), first);
}

/// 五档文案逐字落在闭集 `无风 / 浮尘 / 扬沙 / 沙尘暴 / 强沙尘暴` 内。
#[test]
fn five_tier_texts_are_verbatim() {
    let space = space();
    let cases = [
        (0.01, "无风"),
        (0.1, "浮尘"),
        (0.3, "扬沙"),
        (0.5, "沙尘暴"),
        (0.9, "强沙尘暴"),
    ];
    for (level, expect) in cases {
        let mut w = Weather::new(&space, params([0.05, 0.2, 0.42, 0.65], Some(level)), 0.0)
            .expect("四界递增应构造成功");
        let sky = w.tick(0);
        assert_eq!(sky.level, level);
        assert_eq!(sky.text, expect);
        assert!(
            ["无风", "浮尘", "扬沙", "沙尘暴", "强沙尘暴"].contains(&sky.text.as_str()),
            "文案越出五档闭集：{sky:?}"
        );
    }
}

/// 高度 1 的开敞行：未阻光格都在边界上，掩膜全部室外；围合内院在高度 > 1 时仍为室内。
#[test]
fn indoor_mask_open_height_one_is_outdoor_enclosed_court_is_indoor() {
    let open = space();
    let open_mask = weather::indoor_mask(&open, 0);
    assert_eq!(open_mask.len(), 5);
    assert!(
        open_mask.iter().all(|indoor| !*indoor),
        "高度 1 开敞行的未阻光格应全部室外：{open_mask:?}"
    );

    let mut court = Space::new(5, 3, (0, 0));
    {
        let layer = court.layer(0);
        // 围一圈阻光墙，只留内院 (2,1) 不与边界连通。
        for y in 0..3 {
            for x in 0..5 {
                if (x == 0 || x == 4 || y == 0 || y == 2)
                    && let Some(idx) = layer.index(x, y)
                {
                    layer.blocked_mut()[idx] = true;
                }
            }
        }
    }
    let court_mask = weather::indoor_mask(&court, 0);
    let inner = court
        .layer_of(0)
        .and_then(|layer| layer.index(2, 1))
        .unwrap();
    assert!(
        court_mask.get(inner).copied().unwrap_or(false),
        "围合内院应判室内：{court_mask:?}"
    );
}

/// 室内掩膜在 `weather` 与 `sight` 两侧逐格相等（同一 Space、同源函数）。
#[test]
fn indoor_mask_is_single_source_across_modules() {
    let space = space();
    let from_weather = weather::indoor_cells(&space);
    let from_sight = sight::indoor_cells(&space);
    assert_eq!(from_weather, from_sight);
    let layer = from_weather.keys().next().unwrap();
    assert_eq!(from_weather.get(layer).map(|m| m.len()), Some(5));
    assert_eq!(
        from_sight.get(layer).map(|m| m.as_slice()),
        from_weather.get(layer).map(|m| m.as_slice())
    );
}
