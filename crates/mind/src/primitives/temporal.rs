//! 创作链时序适配；时序解析（纯函数、零 IO、零状态、零账本）。
//!
//! 零词典：判据是形态 / 结构（数字形 × 量词形 × 方向形、地支时辰形、相对日指示族、
//! 第 N 天、季节族），解析走 `std` 切片扫描，**不引正则 crate**（第三方白名单无
//! `regex`，`00-实施总纲.md:355`）。形态常量的取值逐字取参照实现
//! `decon/temporal.py:36-52`、`:57-64`。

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
/// 相对日指示族的前缀（翌 / 次 / 隔）。
const DEIXIS_HEAD: &str = "翌次隔";
/// 相对日指示族的尾语素。
const DEIXIS_STEM: &str = "日天年月晚晨";
/// 相对日指示族的尾语素天数（与 [`DEIXIS_STEM`] 同序）。
const DEIXIS_DAYS: [f64; 6] = [1.0, 1.0, 365.0, 30.0, 1.0, 1.0];
/// 季节族词干。
const SEASON_STEM: &str = "春夏秋冬";
/// 季节族的季度起点（与 [`SEASON_STEM`] 同序）。
const SEASON_START: [f64; 4] = [30.0, 120.0, 240.0, 300.0];
/// 点值形态的精度标签。
const PRECISION_DAY: &str = "日";
/// 地理常识表（编译期常量；本 crate 零 IO、零运行期数据文件）。
const GEO_FACTS: &[(&str, &[&str])] = &[
    (
        "海",
        &[
            "海是地球上最大的水体，绝大部分是咸水",
            "海岸线曲折处易形成港湾，港口多择此而建",
            "海风与陆风随昼夜方向交替",
        ],
    ),
    (
        "河",
        &[
            "河流自地势高处流向低处",
            "河流交汇与泛滥之处易形成冲积平原",
            "河谷是聚落与道路的常见选址",
        ],
    ),
    (
        "江",
        &[
            "江流自地势高处流向低处，与河同理",
            "江畔冲积地带地势平缓，利于耕作",
        ],
    ),
    (
        "湖",
        &[
            "湖泊是内陆水体，多由河流汇集而成",
            "湖面蒸发与水体热容量可调节周边气候",
        ],
    ),
    (
        "山",
        &[
            "山地海拔高，气温随高度上升而下降",
            "山脉走向影响两侧的降水分布",
            "山谷是聚落与道路的常见选址",
        ],
    ),
    ("城", &["城镇沿水源与交通线集聚", "城墙多依地势与水系修筑"]),
    ("村", &["村落多依山傍水而居", "地形决定灌溉方式与农事种类"]),
    (
        "岛",
        &[
            "岛屿四面环海，物资多依赖海运或空运",
            "岛屿淡水资源紧张，蓄水与取水是常设课题",
        ],
    ),
    ("沙漠", &["沙漠降水稀少，植被稀疏", "沙漠昼夜温差大"]),
    (
        "森林",
        &["林下腐殖层厚，土壤肥沃", "林地涵养水源，河流含沙量低"],
    ),
    (
        "平原",
        &["平原地势平坦，利于耕作与交通", "排水不畅之处易形成沼泽"],
    ),
    ("高原", &["高原海拔高，空气稀薄", "高原昼夜温差大"]),
];

/// 叙事时间的可排序坐标（落定）。
#[derive(Clone, Debug, PartialEq)]
pub struct Coord {
    /// 原文时间表达式。
    pub raw: String,
    /// 相对天数（可负）；日内时辰形与模糊量没有日坐标时为 `None`（不造数）。
    pub days: Option<f64>,
    /// 点区间的下界（模糊量形态）。
    pub days_lo: Option<f64>,
    /// 点区间的上界（模糊量形态）。
    pub days_hi: Option<f64>,
    /// 日内时辰钟点（地支序 × 2）；非日内形态为 `None`。
    pub clock: Option<f64>,
    /// 精度标签（点值形态为「日」）。
    pub precision: Option<&'static str>,
}

/// 日锚定的输入标记：原文位置 + 标记文本。
#[derive(Clone, Debug)]
pub struct Marker {
    /// 标记在原文中的起始字符位。
    pub char_start: usize,
    /// 标记文本（待解析的时间表达式）。
    pub text: String,
}

/// 叙事时间解析：中文时间表达式 → 可排序坐标；不可解析 → `None`。
///
/// 两档形态：相对式（`[N]` 量词 `[前/后/余]`）与日内时辰形（地支 + 「时」）。
/// 解析用 `std` 切片扫描，不引正则 crate（第三方白名单无 `regex`，
/// `00-实施总纲.md:355`）。
#[must_use]
pub fn narrative_time(text: &str) -> Option<Coord> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    relative_coord(trimmed).or_else(|| shichen_coord(trimmed))
}

/// 扩展档解析：在 `narrative_time` 的两档形态之外多认指示族 / 第 N 天 / 季节族；
/// 认不出仍返回 `None`（不造数、不返回默认坐标）。
///
/// 扩展族取参照实现 `decon/temporal.py:225-249` 的三族闭类构形：
/// 相对日指示族（翌 / 次 / 隔 + 日天年月晚晨）、第 N 天 / 第 N 日、季节族。
#[must_use]
pub fn narrative_time_ex(text: &str) -> Option<Coord> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    deixis_coord(trimmed)
        .or_else(|| nth_day_coord(trimmed))
        .or_else(|| season_coord(trimmed))
        .or_else(|| narrative_time(trimmed))
}

/// 日锚定：逐行取其之前最近的时间标记并解析坐标，无标记者继承前一条坐标；
/// 返回锚定条数（拿到日坐标的行数）。
///
/// 行型由调用方以泛型传入（本 crate 十模块之间零 `use`，`00-实施总纲.md:451`），
/// 赋值由闭包完成。
#[must_use]
pub fn anchor_timeline<R, F>(
    rows: &mut [R],
    clean_text: &str,
    markers: &[Marker],
    mut assign: F,
) -> usize
where
    F: FnMut(&mut R, &Coord),
{
    if clean_text.is_empty() || markers.is_empty() {
        return 0;
    }
    let mut ordered: Vec<&Marker> = markers.iter().collect();
    ordered.sort_by_key(|marker| marker.char_start);
    let mut anchored = 0usize;
    let mut last: Option<Coord> = None;
    for (index, row) in rows.iter_mut().enumerate() {
        let Some(marker) = ordered.get(index) else {
            // 标记用尽 → 继承前一条坐标。
            if let Some(coord) = &last {
                assign(row, coord);
                anchored += 1;
            }
            continue;
        };
        let Some(mut coord) = narrative_time_ex(&marker.text) else {
            // 认不出 → 继承前一条坐标。
            if let Some(previous) = &last {
                assign(row, previous);
                anchored += 1;
            }
            continue;
        };
        if let Some(previous) = &last
            && coord.days.is_none()
        {
            // 只出日内时辰的标记不推进日坐标 → 继承前一条的日坐标。
            coord.days = previous.days;
            coord.days_lo = previous.days_lo;
            coord.days_hi = previous.days_hi;
        }
        assign(row, &coord);
        if coord.days.is_some() {
            anchored += 1;
        }
        last = Some(coord);
    }
    anchored
}

/// 地理事实：给定描述返回地理常识事实串（编译期 `const` 表，本 crate 零 IO）；
/// 未收录 → 空 `Vec`（不返回默认表，`05-涌现叙事与小说构造.md:232` 的缺失纪律）。
#[must_use]
pub fn geo_facts(desc: &str) -> Vec<&'static str> {
    let mut facts: Vec<&'static str> = Vec::new();
    for entry in GEO_FACTS {
        let (key, entries) = *entry;
        if desc.contains(key) {
            facts.extend(entries.iter().copied());
        }
    }
    facts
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
        // 方向形强制（原形闭修复, 2026-12-18 生产验尸）：相对式构形是
        // 「[N]量词[前/后/余]」——方向后缀是构形必备件, 不是可选件。
        // 无方向的「五年/一个年」是时长量或碎片（「年青」切出「一个年」
        // 生产实证 131x 假标记）, 不是锚定坐标——放行会把垃圾坐标灌进
        // 整条时间轴继承链。零方向 = 零坐标, 与「认不出不造数」同款纪律。
        if direction == ' ' {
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

/// 相对日指示族：翌 / 次 / 隔 + 尾语素（日天年月晚晨）。
fn deixis_coord(raw: &str) -> Option<Coord> {
    let chars: Vec<char> = raw.chars().collect();
    for (index, ch) in chars.iter().enumerate() {
        if !DEIXIS_HEAD.contains(*ch) {
            continue;
        }
        let Some(offset) = chars[index + 1..].iter().position(|c| !c.is_whitespace()) else {
            continue;
        };
        let stem = chars[index + 1 + offset];
        let Some(stem_index) = DEIXIS_STEM.chars().position(|c| c == stem) else {
            continue;
        };
        return Some(point_coord(raw, DEIXIS_DAYS[stem_index]));
    }
    None
}

/// 第 N 天 / 第 N 日。
fn nth_day_coord(raw: &str) -> Option<Coord> {
    let chars: Vec<char> = raw.chars().collect();
    for (index, ch) in chars.iter().enumerate() {
        if *ch != '第' {
            continue;
        }
        let mut cursor = index + 1;
        while cursor < chars.len() && chars[cursor].is_whitespace() {
            cursor += 1;
        }
        let number_start = cursor;
        while cursor < chars.len() && is_number_char_ex(chars[cursor]) {
            cursor += 1;
        }
        if cursor == number_start {
            continue;
        }
        let number: String = chars[number_start..cursor].iter().copied().collect();
        while cursor < chars.len() && chars[cursor].is_whitespace() {
            cursor += 1;
        }
        if !matches!(chars.get(cursor), Some(&'天') | Some(&'日')) {
            continue;
        }
        let (direction, _) = direction_at(&chars, cursor + 1);
        let days = cn_to_num(&number);
        let signed = if direction == '前' { -days } else { days };
        return Some(point_coord(raw, signed));
    }
    None
}

/// 季节族：春 / 夏 / 秋 / 冬 → 季度起点（保守点值）。
fn season_coord(raw: &str) -> Option<Coord> {
    for ch in raw.chars() {
        if let Some(index) = SEASON_STEM.chars().position(|c| c == ch) {
            return Some(point_coord(raw, SEASON_START[index]));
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

/// 方向形：前 / 后 / 余；缺省为「后」（相对式默认向后推进）。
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

/// 数字形字符（相对式的数字类，参照实现 `decon/temporal.py:78` 的字符类）。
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

/// 数字形字符（扩展档的第 N 天族，多一个「零」字，参照实现 `decon/temporal.py:234`）。
fn is_number_char_ex(ch: char) -> bool {
    is_number_char(ch) || ch == '零'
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

/// 中文数字串 → 数值（参照实现 `decon/temporal.py:84-104` 的算式与怪癖同真：
/// 单字形直取；多字串逐字累加，十进错位怪癖原样；百千等非形式字静默跳过）。
fn cn_to_num(text: &str) -> f64 {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return 1.0;
    }
    // let-chain（RUST-FEATURES.md「let-chains」条）：单字判定与取值合成一个条件，
    // 不嵌两层 `if`。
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

/// 量词形 → 天数（参照实现 `decon/temporal.py:127-135` 的形态形编码）。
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

    use super::{Coord, Marker, anchor_timeline, geo_facts, narrative_time, narrative_time_ex};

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
        assert!(narrative_time_ex("胡说八道").is_none());
    }

    #[test]
    fn extended_families_are_recognized() {
        assert_eq!(narrative_time_ex("次日").unwrap().days, Some(1.0));
        assert_eq!(narrative_time_ex("第三天").unwrap().days, Some(3.0));
        assert_eq!(narrative_time_ex("开春").unwrap().days, Some(30.0));
    }

    #[derive(Clone, Debug, Default, PartialEq)]
    struct Row {
        days: Option<f64>,
    }

    #[test]
    fn anchoring_takes_marker_and_inherits_previous_one() {
        let mut rows = vec![Row::default(); 3];
        let markers = vec![
            Marker {
                char_start: 0,
                text: "三日后".to_string(),
            },
            Marker {
                char_start: 8,
                text: "很久以后".to_string(),
            },
        ];
        let anchored = anchor_timeline(
            &mut rows,
            "正文正文正文正文正文",
            &markers,
            |row: &mut Row, coord: &Coord| row.days = coord.days,
        );
        assert_eq!(anchored, 3);
        assert_eq!(rows[0].days, Some(3.0));
        assert_eq!(rows[1].days, Some(3.0));
        assert_eq!(rows[2].days, Some(3.0));
    }

    #[test]
    fn anchoring_without_markers_anchors_nothing() {
        let mut rows = vec![Row::default(); 2];
        let anchored = anchor_timeline(&mut rows, "正文", &[], |row: &mut Row, coord: &Coord| {
            row.days = coord.days;
        });
        assert_eq!(anchored, 0);
    }

    #[test]
    fn geo_facts_are_empty_for_unlisted_description() {
        assert!(geo_facts("火星").is_empty());
        assert!(!geo_facts("海").is_empty());
    }
}
