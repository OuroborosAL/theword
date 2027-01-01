//! `crate::mech::obsface` —— 书载观察承接面：气候档位覆盖、书载天光、行表校验。
//!
//! 纪律：
//!
//! - **未命中档出声但不阻断**：返回值仍是 `Ok`（`01-契约与错误面.md`:174）。
//! - **行表 fail-closed**：行形坏即 `Err`，诊断带来源与行号。
//! - **不持账本**：出声一律经注入的 `&mut dyn Sink`（§1.4 第 3 条）。
//! - **零 LLM**：本模块不发任何请求、不引用判定端口。

use std::collections::BTreeMap;

use kernel::schema::port::{Kind, Sink};
use kernel::schema::tuning::{DARK, DAYLIGHT};
use serde::{Deserialize, Serialize};

use crate::mech::worldview::{CLIMATE_DOMAIN, View, degrade_ctx};

// 气候四档：落盘字面逐字取参照实现 `worldsim/obsface.py` 的四档
// （干旱 / 多雨 / 严寒 / 温和），档序一致。
kernel::wire_closed_set!(Tier {
    Arid => "干旱",
    Rainy => "多雨",
    Cold => "严寒",
    Mild => "温和",
});

// 书载光线观察文本闭集：取值闭集逐字是 `{"天黑", "天亮"}`
// （`00-实施总纲.md`:543）。
kernel::wire_closed_set!(Light {
    Dark => "天黑",
    Bright => "天亮",
});

/// 书载光线观察行（行表的一行）。
///
/// 字段面逐字两字段（`00-实施总纲.md`:542-543）：`text`（取值闭集
/// `{"天黑", "天亮"}`）与 `char_start`（该行在原文中的起始字符位）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Row {
    /// 书载光线观察文本；取值是闭集 `{"天黑", "天亮"}`。
    pub text: String,
    /// 该行在原文中的起始字符位。
    pub char_start: usize,
}

/// 气候档位覆盖的返回体。
///
/// `tier` 是命中的气候档（未命中档时为 `None`）；`values` 是覆盖值面
/// （键是天气配置键名，值是覆盖量）。
#[derive(Clone, Debug, PartialEq)]
pub struct Override {
    /// 命中的气候档（未命中档 ⇒ `None`）。
    pub tier: Option<Tier>,
    /// 覆盖值面：键是天气配置键名，值是覆盖量。
    pub values: BTreeMap<String, f64>,
}

/// 行表校验的错误面（行表校验的**唯一**失败面，`01-契约与错误面.md`:174）。
///
/// `climate_override` 未命中档**不是**失败面（出声但不阻断）。
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    /// 行形坏：诊断带来源与行号。
    BadRow {
        /// 行表来源名（装配面的 `Spec.light_obs`）。
        source: &'static str,
        /// 行号（从 1 起）。
        line: u64,
        /// 失败面说明。
        why: &'static str,
    },
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Error::BadRow { source, line, why } => {
                write!(f, "书载观察行坏：{source}:{line}（{why}）")
            }
        }
    }
}

// `std::error::Error` 手写：字段名 `source` 是行表来源名（`&'static str`），
// thiserror 会把同名域当作 `Error::source()` 并要求它实现 `StdError`；这里改手写
// Display / Error，保持字段名与契约表（`01-契约与错误面.md`:174）一致。
impl std::error::Error for Error {}

/// 行表来源名（装配面的 `Spec.light_obs`；`00-实施总纲.md`:531）。
const SOURCE: &str = "light_obs";

/// 失败面说明：行文本不在天光闭集内。
const WHY_TEXT: &str = "行文本不在天光闭集内";

/// 失败面说明：`char_start` 越出原文长度。
const WHY_START: &str = "char_start 越出原文长度";

// 书载「天黑」/「天亮」的折算值：定义点已迁入 `kernel::schema::tuning`
//
// 「天亮」的值面是 `configs/worldsim/sight.yaml` 的 `daylight_default`（冻结值 0.55）；
// 待定口径：Rust 侧该值的单源将随 `crate::mech::sight::Params`（sight 段不进
// 配置快照）落地，待 sight 件落地后改引其单源。

/// 气候档位覆盖：书载「气候」域的行 → 档位覆盖。
///
/// 构形匹配是闭集构形匹配（档位词面 ∈ 气候行文本；闭集序首命中胜，
/// 口径同参照实现的「多行命中首行胜（确定序）」）。三态：
///
/// - 气候域缺 ⇒ 零行为（域缺是数据真值，不是冒充；不出声）。
/// - 命中档 ⇒ `Ok`，覆盖值面按档给出。
/// - **未命中档 ⇒ 出声但不阻断**：返回值仍是 `Ok`，账上留痕
///   （`Kind::WorldviewAfReject`）。
pub fn climate_override(view: &View, sink: &mut dyn Sink) -> Result<Override, Error> {
    let era = view.era_view();
    let Some(text) = era.get(CLIMATE_DOMAIN) else {
        // 气候域缺 = 零行为：不冒充、不出声（域缺是数据真值）。
        return Ok(Override {
            tier: None,
            values: BTreeMap::new(),
        });
    };
    let mut hit: Option<Tier> = None;
    for tier in Tier::ALL {
        if text.contains(tier.as_str()) {
            hit = Some(*tier);
            break;
        }
    }
    let Some(tier) = hit else {
        // 未命中档：出声但不阻断（返回值仍是 Ok）。
        sink.degrade(
            Kind::WorldviewAfReject,
            degrade_ctx(),
            "书载气候行未命中气候档位闭集",
        );
        return Ok(Override {
            tier: None,
            values: BTreeMap::new(),
        });
    };
    Ok(Override {
        tier: Some(tier),
        values: overrides(tier),
    })
}

/// 书载天光折算：行表 → 天光值（`None` ⇒ 走缺省天光公式）。
///
/// 行表为空 ⇒ `Ok(None)`；行形坏 ⇒ `Err`（fail-closed，先过行表闸）。
/// 天光折算闭集两值（`worldsim/obsface.py` 的 `_BOOK_DAYLIGHT`）：天黑 → 全暗，
/// 天亮 → 缺省天光。行文本必在天光闭集内（过闸），故非空表必有命中。
pub fn book_daylight(rows: &[Row]) -> Result<Option<f64>, Error> {
    validate_light_rows(rows)?;
    let mut out: Option<f64> = None;
    for row in rows {
        let Some(value) = daylight_of(&row.text) else {
            continue;
        };
        out = Some(value);
    }
    Ok(out)
}

/// 行表校验：行形坏即 `Err`，诊断带来源与行号。
///
/// 判据逐字（`00-实施总纲.md`:544）：行文本不在 `{"天黑", "天亮"}` 闭集内 ⇒ `Err`。
pub fn validate_light_rows(rows: &[Row]) -> Result<(), Error> {
    check_rows(rows, None)
}

/// 行表校验（带原文长度）：行形坏即 `Err`，诊断带来源与行号。
///
/// 判据逐字（`00-实施总纲.md`:544）：行文本不在 `{"天黑", "天亮"}` 闭集内、
/// 或 `char_start` 越出原文长度 ⇒ `Err`。`text_len` 是原文长度（字符位）。
pub fn validate_light_rows_in(rows: &[Row], text_len: usize) -> Result<(), Error> {
    check_rows(rows, Some(text_len))
}

/// 逐行判据（`text_len` 为 `None` 时长度判据不生效）。
fn check_rows(rows: &[Row], text_len: Option<usize>) -> Result<(), Error> {
    for (index, row) in rows.iter().enumerate() {
        let line = u64::try_from(index + 1).unwrap_or(u64::MAX);
        if Light::try_from(row.text.as_str()).is_err() {
            return Err(Error::BadRow {
                source: SOURCE,
                line,
                why: WHY_TEXT,
            });
        }
        if let Some(len) = text_len
            && row.char_start > len
        {
            return Err(Error::BadRow {
                source: SOURCE,
                line,
                why: WHY_START,
            });
        }
    }
    Ok(())
}

/// 行文本 → 天光折算值（不在天光闭集内 ⇒ `None`）。
fn daylight_of(text: &str) -> Option<f64> {
    match Light::try_from(text) {
        Ok(Light::Dark) => Some(DARK),
        Ok(Light::Bright) => Some(DAYLIGHT),
        Err(_) => None,
    }
}

/// 档位 → 覆盖值面。
fn overrides(tier: Tier) -> BTreeMap<String, f64> {
    let mut out = BTreeMap::new();
    match tier {
        Tier::Arid => {
            out.insert("dose_rate".to_string(), 0.15);
        }
        Tier::Rainy => {
            out.insert("dose_rate".to_string(), 0.02);
        }
        Tier::Cold => {
            out.insert("dose_rate".to_string(), 0.03);
        }
        Tier::Mild => {}
    }
    out
}
