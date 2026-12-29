//! 时序解析（纯函数、零 IO、零状态、零账本）。
//!
//! 判据是形态 / 结构（数字形 × 量词形 × 方向形、地支时辰形），解析走 `std` 切片扫描，
//! **不引正则 crate**。

use kernel::schema::tuning::{HOURS_PER_DAY, SHICHEN_HOURS};

/// 中文数字形（索引即值）。
const CN_DIGITS: &str = "零一二三四五六七八九";
/// 单字量词形（逐位对 [`UNIT_DAYS`]）。
const UNIT_STEM: &str = "年月旬周日天夜刻";
/// 单字量词形的天数换算（与 [`UNIT_STEM`] 同序）。
const UNIT_DAYS: [f64; 8] = [365.0, 30.0, 10.0, 7.0, 1.0, 1.0, 1.0, 0.125];
/// 一时辰的天数（`SHICHEN_HOURS / HOURS_PER_DAY`；两个因子单点在
/// `kernel::schema::tuning`，本件不自持裸字面量）。
const SHICHEN_DAYS: f64 = SHICHEN_HOURS / HOURS_PER_DAY;
/// 地支序（索引 × 2 = 钟点）。
const DIZHI: &str = "子丑寅卯辰巳午未申酉戌亥";
/// 点值形态的精度标签。
const PRECISION_DAY: &str = "日";

/// 叙事时间的可排序坐标。
#[derive(Clone, Debug, PartialEq)]
pub struct Coord {
    /// 原文时间表达式。
    pub raw: String,
    /// 相对天数（可负）；日内时辰形没有日坐标时为 `None`（不造数）。
    pub days: Option<f64>,
    /// 点区间的下界。
    pub days_lo: Option<f64>,
    /// 点区间的上界。
    pub days_hi: Option<f64>,
    /// 日内时辰钟点（地支序 × 2）；非日内形态为 `None`。
    pub clock: Option<f64>,
    /// 精度标签（点值形态为「日」）。
    pub precision: Option<&'static str>,
}

/// 叙事时间解析：中文时间表达式 → 可排序坐标；不可解析 → `None`。
///
/// 两档形态：相对式（`[N]` 量词 `[前/后/余]`）与日内时辰形（地支 + 「时」）。
/// 两档同时出现时合并：相对式给出日坐标，时辰形给出 `clock`。时辰窗口一旦存在就必须
/// 写入 `clock`，不能被相对式短路丢掉。
#[must_use]
pub fn narrative_time(text: &str) -> Option<Coord> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    match (relative_coord(trimmed), shichen_coord(trimmed)) {
        (Some(mut relative), Some(shichen)) => {
            relative.clock = shichen.clock;
            Some(relative)
        }
        (Some(relative), None) => Some(relative),
        (None, Some(shichen)) => Some(shichen),
        (None, None) => None,
    }
}

/// 点值形态的坐标（点区间 + 精度「日」）。
fn point_coord(raw: &str, days: f64) -> Coord {
    Coord {
        raw: raw.to_string(),
        days: Some(days),
        days_lo: Some(days),
        days_hi: Some(days),
        clock: None,
        precision: Some(PRECISION_DAY),
    }
}

/// 相对式：数字形 × 量词形 × 方向形。
fn relative_coord(raw: &str) -> Option<Coord> {
    let chars: Vec<char> = raw.chars().collect();
    let mut start = 0usize;
    while start < chars.len() {
        if !is_number_char(chars[start]) {
            start += 1;
            continue;
        }
        let mut number_end = start;
        while number_end < chars.len() && is_number_char(chars[number_end]) {
            number_end += 1;
        }
        let number: String = chars[start..number_end].iter().copied().collect();
        let Some((unit, after_unit)) = unit_at(&chars, number_end) else {
            start = number_end;
            continue;
        };
        let (direction, _) = direction_at(&chars, after_unit);
        // 方向形强制：相对式构形是「[N]量词[前/后/余]」，零方向 = 零坐标。
        if direction == '\0' {
            start = number_end;
            continue;
        }
        let days = cn_to_num(&number) * unit_days(&unit);
        let signed = if direction == '前' { -days } else { days };
        return Some(point_coord(raw, signed));
    }
    None
}

/// 日内时辰形：地支 + 「时」。
fn shichen_coord(raw: &str) -> Option<Coord> {
    let chars: Vec<char> = raw.chars().collect();
    for window in chars.array_windows::<2>() {
        let (stem, suffix) = (window[0], window[1]);
        if let Some(index) = DIZHI.chars().position(|c| c == stem)
            && suffix == '时'
        {
            let hour = f64::from(u32::try_from(index).unwrap_or(0)) * 2.0;
            return Some(Coord {
                raw: raw.to_string(),
                days: None,
                days_lo: None,
                days_hi: None,
                clock: Some(hour),
                precision: None,
            });
        }
    }
    None
}

/// 量词形起点：单字量词（年 / 月 / 旬 / 周 / 日 / 天 / 夜 / 刻）或两字量词
/// （星期 / 时辰）；中间允许一个「个」。
fn unit_at(chars: &[char], from: usize) -> Option<(String, usize)> {
    let mut index = from;
    while index < chars.len() && chars[index].is_whitespace() {
        index += 1;
    }
    if index < chars.len() && chars[index] == '个' {
        index += 1;
        while index < chars.len() && chars[index].is_whitespace() {
            index += 1;
        }
    }
    match chars.get(index..) {
        Some([first, ..]) if is_unit_char(*first) => Some((first.to_string(), index + 1)),
        Some([first, second, ..]) if is_two_char_unit(*first, *second) => {
            Some(([*first, *second].iter().copied().collect(), index + 2))
        }
        _ => None,
    }
}

/// 方向形：前 / 后 / 余；未命中返回 `\0`。
fn direction_at(chars: &[char], from: usize) -> (char, usize) {
    let mut index = from;
    while index < chars.len() && chars[index].is_whitespace() {
        index += 1;
    }
    match chars.get(index) {
        Some(ch) if matches!(*ch, '前' | '后' | '余') => (*ch, index + 1),
        _ => ('\0', index),
    }
}

/// 单字量词形字符。
fn is_unit_char(ch: char) -> bool {
    UNIT_STEM.contains(ch)
}

/// 两字量词形：星期 / 时辰。
fn is_two_char_unit(first: char, second: char) -> bool {
    matches!((first, second), ('星', '期') | ('时', '辰'))
}

/// 数字形字符。
fn is_number_char(ch: char) -> bool {
    matches!(
        ch,
        '一' | '二'
            | '两'
            | '三'
            | '四'
            | '五'
            | '六'
            | '七'
            | '八'
            | '九'
            | '十'
            | '百'
            | '千'
            | '半'
    ) || ch.is_ascii_digit()
}

/// 单字数字形 → 值（数字形索引 / 十 / 半 / 两 特形）。
fn cn_val(ch: char) -> Option<f64> {
    if let Some(index) = CN_DIGITS.chars().position(|c| c == ch) {
        return Some(f64::from(u32::try_from(index).unwrap_or(0)));
    }
    match ch {
        '十' => Some(10.0),
        '半' => Some(0.5),
        '两' => Some(2.0),
        _ => None,
    }
}

/// 中文数字串 → 数值（单字形直取；多字串逐字累加，十进错位怪癖原样）。
fn cn_to_num(text: &str) -> f64 {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return 1.0;
    }
    if trimmed.chars().count() == 1
        && let Some(value) = cn_val(trimmed.chars().next().unwrap_or(' '))
    {
        return value;
    }
    let mut total = 0.0f64;
    let mut num = 0.0f64;
    for ch in trimmed.chars() {
        if let Some(value) = cn_val(ch) {
            if value >= 10.0 {
                let base = if num != 0.0 { num } else { 1.0 };
                total = base * value;
                num = 0.0;
            } else {
                num = if num >= 1.0 {
                    num * 10.0 + value
                } else {
                    value
                };
            }
        } else if ch.is_ascii_digit() {
            num = num * 10.0 + f64::from(ch.to_digit(10).unwrap_or(0));
        }
    }
    total + num
}

/// 量词形 → 天数。
fn unit_days(unit: &str) -> f64 {
    let mut chars = unit.chars();
    let Some(first) = chars.next() else {
        return 1.0;
    };
    if unit.chars().count() == 1 {
        return match UNIT_STEM.chars().position(|c| c == first) {
            Some(index) => UNIT_DAYS[index],
            None => 1.0,
        };
    }
    // 两字量词：时辰 → 一时辰（2 小时）；其余（星期）→ 一周（7 天）。
    match chars.next() {
        Some('辰') => SHICHEN_DAYS,
        _ => 7.0,
    }
}

#[cfg(test)]
mod tests {
    #![expect(clippy::unwrap_used, reason = "测试")]

    use super::narrative_time;

    #[test]
    fn relative_form_gives_positive_days_and_point_interval() {
        let coord = narrative_time("三日后").unwrap();
        assert_eq!(coord.days, Some(3.0));
        assert_eq!(coord.days_lo, coord.days_hi);
        assert!(coord.days.unwrap() > 0.0);
        assert_eq!(coord.precision, Some("日"));
    }

    #[test]
    fn intra_day_form_gives_clock_without_day_coordinate() {
        let coord = narrative_time("午时").unwrap();
        assert_eq!(coord.clock, Some(12.0));
        assert_eq!(coord.days, None);
    }

    #[test]
    fn unknown_text_yields_no_coordinate() {
        assert!(narrative_time("胡说八道").is_none());
    }

    #[test]
    fn mixed_relative_and_shichen_keeps_clock() {
        let coord = narrative_time("子时三日后的港口").unwrap();
        assert_eq!(coord.days, Some(3.0));
        assert_eq!(coord.clock, Some(0.0));
    }
}
