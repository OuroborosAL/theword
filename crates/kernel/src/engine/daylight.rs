//! 天光与时辰：纯函数，逐位对应 `worldsim/timeenv.py:76-176`。
//!
//! **公式形禁改**：`daylight_at` 的指数与分段、`phase_of` 的环序区间，
//! 都直接决定 narrative 的天光描述。任何"优化"都会改变产出文本。
//!
//! 纪律：本文件内 `struct` / `enum` 定义数 = 0；十二时辰闭集只取 L1 的
//! `crate::schema::frame::Hour`（不另立第二份表）；夜阈只取
//! `crate::schema::consts::DARK_LIGHT`（不另定义第二份）；文案分档阈
//! `DESCRIBE_DARK` / `DESCRIBE_DIM` 与 `DARK_LIGHT` **不同组**，互不派生。

use core::fmt::Write as _;

use crate::schema::consts::DARK_LIGHT;
use crate::schema::frame::{Frame, Hour};
use crate::schema::tuning::HOURS_PER_DAY;

// 本模块只做**路径再导出**，既有引用路径 `crate::engine::daylight::<常量名>` 不变，
// 定义点与文档正文见 [`crate::schema::tuning`]。

/// 拂晓 / 黄昏天光。
pub use crate::schema::tuning::DAWN_LIGHT;
/// 钟初时（`Clock::new` 的缺省起点，供装配面取用）。
pub use crate::schema::tuning::DEFAULT_HOUR;
/// 文案分档：全黑阈（与 `DARK_LIGHT` 不同组，04-世界推演.md:558）。
pub use crate::schema::tuning::DESCRIBE_DARK;
/// 文案分档：昏昧阈。
pub use crate::schema::tuning::DESCRIBE_DIM;
/// 夜半天光。
pub use crate::schema::tuning::NIGHT_LIGHT;
/// 正午天光基准（公式形禁改，参照 `worldsim/timeenv.py`）。
pub use crate::schema::tuning::NOON_LIGHT;
/// 一时辰小时数。
pub use crate::schema::tuning::SHICHEN_HOURS;

/// 把任意小时数归一到 `[0, 24)`。
#[inline]
pub fn wrap_hour(hour: f64) -> f64 {
    let h = hour % HOURS_PER_DAY;
    let wrapped = if h < 0.0 { h + HOURS_PER_DAY } else { h };
    // Tiny negative inputs (e.g. -1e-17) round `h + 24.0` up to `24.0` in f64;
    // clamp to `0.0` so the postcondition `[0.0, 24.0)` always holds.
    if wrapped >= HOURS_PER_DAY || wrapped == 0.0 {
        0.0
    } else {
        wrapped
    }
}

/// 该时刻天光强度（0..1）。公式形禁改。
///
/// 逐行对应 Python：`e = sin((h-6)/12*pi)`；`e > 1e-6` 走白天分支
/// （浮点保护：18:00 的 sin(π) 约 1.2e-16，不能落进白天）。
pub fn daylight_at(hour: f64) -> f64 {
    let h = wrap_hour(hour);
    let e = ((h - 6.0) / 12.0 * core::f64::consts::PI).sin();
    if e > 1e-6 {
        NIGHT_LIGHT + (NOON_LIGHT - NIGHT_LIGHT) * e.powf(0.7)
    } else {
        NIGHT_LIGHT + (DAWN_LIGHT - NIGHT_LIGHT) * (1.0 + e * 3.0).max(0.0)
    }
}

/// 是否夜间：`daylight_at(hour) <= crate::schema::consts::DARK_LIGHT`。
#[inline]
pub fn night_at(hour: f64) -> bool {
    daylight_at(hour) <= DARK_LIGHT
}

/// 时辰（闭集取 L1 的 `Hour`；本 crate 不另立第二份十二时辰表）。
///
/// 判据：`(h - Hour::start_hour()).rem_euclid(24.0) < SHICHEN_HOURS`——跨零点的那一段
/// 时辰由 `rem_euclid` 天然覆盖（23:00–24:00 与 00:00–01:00）。
pub fn phase_of(hour: f64) -> Hour {
    let h = wrap_hour(hour);
    let found = Hour::ALL
        .iter()
        .copied()
        .find(|&phase| (h - phase.start_hour()).rem_euclid(24.0) < SHICHEN_HOURS);
    let Some(phase) = found else {
        // 十二时辰闭集覆盖满 24 小时，本分支不可达；兜底仍给一个闭集内变体。
        return Hour::Zi;
    };
    phase
}

/// 五键帧 DTO 装配点（唯一计算点，见 D1 裁决）。
pub fn frame(hour: f64) -> Frame {
    let h = wrap_hour(hour);
    let daylight = daylight_at(h);
    let phase = phase_of(h);
    let night = night_at(h);
    let text = describe_text(phase, daylight);
    Frame {
        hour: h,
        daylight,
        phase,
        night,
        text,
    }
}

/// 五键 JSON 投影（`frame(hour)` 的 serde 投影；键序升序，与既有件逐字节同形）。
///
/// 键面与 `Frame` 的五键 serde 面一一对应（`hour` / `daylight` / `phase` /
/// `night` / `text`），`phase` 落闭集的落盘串（与 `Hour` 的 serde `rename` 同源于
/// 同一张闭集表）。`serde_json::Map` 键序升序，故本投影与既有件逐字节同形。
pub fn time_info(hour: f64) -> serde_json::Value {
    let f = frame(hour);
    let mut map = serde_json::Map::new();
    map.insert("daylight".to_string(), serde_json::Value::from(f.daylight));
    map.insert("hour".to_string(), serde_json::Value::from(f.hour));
    map.insert("night".to_string(), serde_json::Value::from(f.night));
    map.insert(
        "phase".to_string(),
        serde_json::Value::from(f.phase.as_str()),
    );
    map.insert("text".to_string(), serde_json::Value::from(f.text));
    serde_json::Value::Object(map)
}

/// 一句话描述：时辰 + 明暗 + 目力提示。
pub fn describe(hour: f64) -> String {
    frame(hour).text
}

/// 文案三档：全黑 / 昏昧 / 尚可（逐字照既有件 `rust/crates/kernel_engine/src/daylight.rs:97-101`）。
///
/// 句式：`时辰名(俗名), 天光 {d:.2} —— {目力提示}`。
fn describe_text(phase: Hour, daylight: f64) -> String {
    let visibility = if daylight < DESCRIBE_DARK {
        "屋外几乎全黑, 隔着几步就看不见人脸, 除非手中提灯"
    } else if daylight < DESCRIBE_DIM {
        "天光昏昧, 远处只能看见轮廓"
    } else {
        "天光尚可, 目力所及能看清人形"
    };
    let mut out = String::with_capacity(64);
    let name = phase.as_str();
    let common = phase.common_name();
    // 写进同一支 String，不产生中间 String（`fmt::Write` 对 String 恒为 Ok）。
    let _ = write!(out, "{name}({common}), 天光 {daylight:.2} —— {visibility}");
    out
}
