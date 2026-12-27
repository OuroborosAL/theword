//! 确定性历法与季节换算（纯函数、零 IO、零墙钟依赖）。
//!
//! 口径：固定 360 日年历（12 月 × 30 日，每季 3 月 = 90 日，7 日一周），
//! 由权威钟日序 `day: u32`（0 起）纯算术推导，不引入外部时间库。

use serde::{Deserialize, Serialize};

/// 每年月数（固定 12 月）。
pub const MONTHS_PER_YEAR: u32 = 12;

/// 每月日数（固定 30 日）。
pub const DAYS_PER_MONTH: u32 = 30;

/// 每年日数（`12 * 30 = 360`）。
pub const DAYS_PER_YEAR: u32 = MONTHS_PER_YEAR * DAYS_PER_MONTH;

/// 每周日数（7 日）。
pub const DAYS_PER_WEEK: u32 = 7;

/// 四季闭集。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Season {
    /// 春（1–3 月）。
    Spring,
    /// 夏（4–6 月）。
    Summer,
    /// 秋（7–9 月）。
    Autumn,
    /// 冬（10–12 月）。
    Winter,
}

impl Season {
    /// 四季全集（按年序）。
    pub const ALL: &'static [Season] = &[
        Season::Spring,
        Season::Summer,
        Season::Autumn,
        Season::Winter,
    ];

    /// 中文季名。
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Season::Spring => "春",
            Season::Summer => "夏",
            Season::Autumn => "秋",
            Season::Winter => "冬",
        }
    }
}

/// 历法日期（由 `day: u32` 确定性换算）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CalendarDate {
    /// 年序（1 起）。
    pub year: u32,
    /// 季节。
    pub season: Season,
    /// 月份（`1..=12`）。
    pub month: u8,
    /// 日（`1..=30`）。
    pub day_of_month: u8,
    /// 星期（`1..=7`）。
    pub weekday: u8,
}

/// 由 0 起世界日序换算历法日期（纯函数，不溢出）。
#[must_use]
pub fn from_day(day: u32) -> CalendarDate {
    let year = (day / DAYS_PER_YEAR).saturating_add(1);
    let day_of_year = day % DAYS_PER_YEAR;
    let month_idx = day_of_year / DAYS_PER_MONTH; // 0..12
    let dom_idx = day_of_year % DAYS_PER_MONTH; // 0..30
    let weekday_idx = day % DAYS_PER_WEEK; // 0..7

    let season = match month_idx / 3 {
        0 => Season::Spring,
        1 => Season::Summer,
        2 => Season::Autumn,
        _ => Season::Winter,
    };
    let month = u8::try_from(month_idx + 1).unwrap_or(1);
    let day_of_month = u8::try_from(dom_idx + 1).unwrap_or(1);
    let weekday = u8::try_from(weekday_idx + 1).unwrap_or(1);

    CalendarDate {
        year,
        season,
        month,
        day_of_month,
        weekday,
    }
}

/// 季节昼长偏置（小时）：夏季 +2h，冬季 -2h，春秋为 0。
#[must_use]
pub const fn daylight_bias_hours(season: Season) -> f64 {
    match season {
        Season::Spring | Season::Autumn => 0.0,
        Season::Summer => 2.0,
        Season::Winter => -2.0,
    }
}

/// 固定年历节日名（无节日返回 `None`）。
#[must_use]
pub const fn festival_name(date: &CalendarDate) -> Option<&'static str> {
    match (date.month, date.day_of_month) {
        (1, 1) => Some("元日"),
        (3, 15) => Some("春社"),
        (6, 15) => Some("夏至祭"),
        (8, 15) => Some("仲秋节"),
        (10, 1) => Some("秋收祭"),
        (12, 30) => Some("岁除"),
        _ => None,
    }
}
