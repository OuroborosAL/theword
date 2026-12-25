//! `crate::mech::consistency` —— 事中一致性哨兵：四类判据纯函数（只读、零副作用、零 LLM）。
//!
//! 纪律：
//!
//! - **纯函数、只读、零副作用**：本模块不写流件、不改状态面、不改空间面。finding 的落盘
//!   由调用点（`crate::asm::engine` 的 reflect 步）经 `kernel::store::eventlog::Log::append`
//!   完成；本模块只给行面与闭合闸（[`Finding::row`] / [`Finding::check_row`]）。
//! - **零 LLM**：本模块不发一次出站请求，也不引用任何出站端口类型（本文件源码内
//!   「出站端口」类名零命中，见 `tests/consistency.rs` 的源码扫描断言）。
//! - **去重不烧号**：同一 `(who, category, rule)` 在一回合内只产出一条。
//! - 本模块**不持**新的错误枚举：闭合闸失败归 crate 根的 `Error::Config`。
//!
//! ## 判据的四类与三闭集
//!
//! 四类判据（类别闭集 [`Category`]）：时间线 / 事实 / 世界观 / 人物；严重度闭集
//! [`Severity`]：高 / 中 / 低。词面逐字取参照实现 `worldsim/consistency.py:79-80` 的
//! `CATEGORIES` / `SEVERITIES`。
//!
//! ## 角色面
//!
//! 判据的输入面是「角色 + 配置 + 状态面 + 空间面 +（可选）世界观面 +（可选）钟面」。
//!
//! 角色态（存活位 / 位置 / 画像规则）按 `agent/<agent.name>/…` 从状态面读：
//!
//! | 状态面键 | 含义 | 参照实现出处 |
//! |---|---|---|
//! | `agent/<名>/cell` | 角色所在格（三元整数列表） | `worldsim/consistency.py:246` |
//! | `agent/<名>/alive` | 存活位（布尔；**缺键 ⇒ 显式不判**，不按存活兜底） | 同上（参照实现放在内存角色态里） |
//! | `agent/<名>/consistency_rules` | 画像一致性规则（字符串列表） | `worldsim/consistency.py:130` |
//!
//! 缺键一律显式不判（`04-世界推演.md:701`：缺数据不等于没问题，判定方要么跳过该闸，
//! 要么显式判不过）——不用兜底值继续跑，也不把缺数据折成「没问题」。
//!
//! 事实判据要「地名表」与「某格属于哪个地名」两面。L2 的 `Space` 面把地点注册表收在
//! 私有键 `place_cells`（地点代表格）与 `place_areas`（地点区域格集）里，且**未公开
//! 读取面**，故本件暂经 `Space` 的 `Serialize` 面读回这两键（只读）；参照实现对应
//! `space.places()` 与 `space._place_of(cell)`。

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::PathBuf;

use kernel::engine::clock::Clock;
use kernel::engine::space::{Cell, Space};
use kernel::schema::schema_actor::Agent;
use kernel::schema::tuning::{EVID_CAP, MIN_PLACE_LEN, OOC_TAIL, WORLD_TAIL};
use kernel::store::state::Store;
use serde::{Deserialize, Serialize};

use crate::mech::worldview::View;
use crate::mech::{Config, Error};

// 判据类别闭集（四值）。
//
// 词面逐字取参照实现 `worldsim/consistency.py:79` 的 `CATEGORIES`
// （`时间线` / `事实` / `世界观` / `人物`）。
// 注：闭集由宏展开，宏调用处挂 `///` 会被 rustdoc 判为「宏调用不生成文档」；先例见
// `kernel_schema/src/material_pack.rs:25-26`。
kernel::wire_closed_set!(Category {
    Timeline => "时间线",
    Fact => "事实",
    Worldview => "世界观",
    Persona => "人物",
});

// 严重度闭集（三值）。
//
// 词面逐字取参照实现 `worldsim/consistency.py:80` 的 `SEVERITIES`
// （`高` / `中` / `低`）。
// 注：闭集由宏展开，宏调用处挂 `///` 会被 rustdoc 判为「宏调用不生成文档」；先例见
// `kernel_schema/src/material_pack.rs:25-26`。
kernel::wire_closed_set!(Severity {
    High => "高",
    Medium => "中",
    Low => "低",
});

// —— 词面常量（参照实现的禁改面，逐字保留） ——

/// 事实判据的断言式三形（参照实现 `worldsim/consistency.py:91` 的 `_FACT_PREFIX`）。
const FACT_PREFIXES: [&str; 3] = ["我在", "我回到了", "我到了"];

/// 世界观禁令否定词五形（参照实现 `worldsim/consistency.py:102` 的 `_WORLD_NEG`）。
const WORLD_NEG: [&str; 5] = ["不许", "禁止", "不得", "无法", "不能"];

/// 人物 OOC 否定词五形（参照实现 `worldsim/consistency.py:134` 的 `_OOC_NEG`）。
const OOC_NEG: [&str; 5] = ["不该", "绝不会", "从不", "绝不", "不再"];

// 世界观/人物尾串字数帽、地名最短字数、证据摘录字数帽：定义点已迁入

/// 世界观判据的剔标点集（参照实现 `worldsim/consistency.py:106` 的 `_WORLD_STRIP`）。
const WORLD_STRIP: [char; 9] = ['，', '。', '、', '；', '：', '的', '了', '被', '把'];

/// 人物判据的剔标点集（参照实现 `worldsim/consistency.py:138` 的 `_OOC_STRIP`）。
const OOC_STRIP: [char; 6] = ['，', '。', '、', '；', '：', '的'];

/// 世界观触碰判据的停用 bigram 四词（参照实现 `worldsim/consistency.py:108` 的 `_GRAM_STOP`）。
const GRAM_STOP: [&str; 4] = ["使用", "进行", "任何", "他人"];

/// 死而行动判据的规则名（参照实现 `worldsim/consistency.py:76` 附近的 `_DEATH_RULE`）。
const DEATH_RULE: &str = "dead_acting";

/// 死而行动判据的文案（参照实现 `worldsim/consistency.py:75` 的 `_DEAD_DETAIL`，逐字）。
const DEATH_DETAIL: &str = "角色已死亡仍行动/发言";

/// 状态面键的 `agent/` 前缀。
const AGENT_PREFIX: &str = "agent/";

/// ctx 闭合闸失败时的 `origin` 占位路径（装配期形态，无源文件可指）。
const CTX_ORIGIN: &str = "consistency";

// —— 类型面 ——

/// 事中判据的输入面。
///
/// 闭合闸（必填项缺一）经 [`Ctx::checked`] 落地：Rust 的类型层已经把必填项写成非
/// `Option` 引用，故闭合闸只能落在构造期，产出 `Error::Config`
/// （`Config::MissingKey`），与参照实现 `_check_ctx` 的闭合闸同口径。
#[derive(Clone, Copy)]
pub struct Ctx<'a> {
    /// 一致性段的配置面（`consistency` 段）。
    pub cfg: &'a crate::mech::config::Consistency,
    /// 状态面（只读）。
    pub state: &'a Store,
    /// 空间面（只读）。
    pub space: &'a Space,
    /// 世界观面（可选项；缺 ⇒ 世界观判据不判）。
    pub worldview: Option<&'a View>,
    /// 钟面（可选项；缺 ⇒ 时段词判据不判）。
    pub clock: Option<&'a Clock>,
}

/// 一致性发现：本模块的产出面。
///
/// 字段面对照参照实现 `worldsim/consistency.py:96` 的 finding 八键面
/// （`fid` / `category` / `severity` / `who` / `rule` / `evidence` / `detail` / `conf`）：
/// **`fid` 不在结构体内** —— 它由落盘方（调用点）发号，本模块**去重不烧号**，
/// 且判定面是纯函数（同一输入两次产出逐条相等），故结构体只带其余七键；
/// 落盘行的八键面见 [`FINDING_KEYS`]，行面构造见 [`Finding::row`]。
#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    /// 判据类别（四值闭集）。
    pub category: Category,
    /// 严重度（三值闭集）。
    pub severity: Severity,
    /// 主体（actor 名；actor 不可判定时为空串）。
    pub who: String,
    /// 判据片段（时段词 / 地名 / 否定词 + 尾串 / `dead_acting`）。
    pub rule: String,
    /// 证据摘录（回合文本的前 [`EVID_CAP`] 字）。
    pub evidence: String,
    /// 判据说明。
    pub detail: String,
    /// 置信度（取 `consistency.conf` 表；表外按 0.0 读）。
    pub conf: f64,
}

/// 落盘 finding 行的键面（八键闭合）。
///
/// 逐字取参照实现 `worldsim/consistency.py:96` 的 `_FINDING_KEYS`。`fid` 由落盘方发号，
/// 其余七键是 [`Finding`] 的字段。
pub const FINDING_KEYS: [&str; 8] = [
    "fid", "category", "severity", "who", "rule", "evidence", "detail", "conf",
];

// —— 函数面 ——

impl fmt::Debug for Ctx<'_> {
    /// 手写实现：世界观面只报「在 / 不在」，不要求 `View` 自身实现 `Debug`。
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Ctx")
            .field("cfg", &self.cfg)
            .field("state", &self.state)
            .field("space", &self.space)
            .field("worldview", &self.worldview.is_some())
            .field("clock", &self.clock)
            .finish_non_exhaustive()
    }
}

impl<'a> Ctx<'a> {
    /// 闭合闸：必填三项缺一即 `Err`（装配期形态）。
    ///
    /// 缺项 ⇒ `Error::Config { why: Config::MissingKey { .. } }`；可选两项
    /// 缺省不影响本函数（缺的世界观 / 钟面只是让对应判据不判）。
    pub fn checked(
        cfg: Option<&'a crate::mech::config::Consistency>,
        state: Option<&'a Store>,
        space: Option<&'a Space>,
        worldview: Option<&'a View>,
        clock: Option<&'a Clock>,
    ) -> Result<Ctx<'a>, Error> {
        let Some(cfg) = cfg else {
            return Err(missing("cfg"));
        };
        let Some(state) = state else {
            return Err(missing("state"));
        };
        let Some(space) = space else {
            return Err(missing("space"));
        };
        Ok(Ctx {
            cfg,
            state,
            space,
            worldview,
            clock,
        })
    }
}

/// 四类判据的纯函数判定面：一条输入产出一组 finding。
///
/// 纯函数、只读、零副作用、去重不烧号（参照实现 `worldsim/consistency.py:229-230` 的
/// 模块头注口径）。本函数**不写流件**：落盘由调用点（`crate::asm::engine` 的 reflect 步）
/// 经 `kernel::store::eventlog::Log::append` 完成。
///
/// 判据清单：
///
/// 1. **时间线①**：角色已死亡仍行动/发言（严重度「高」）。
/// 2. **时间线②**：文本里的时段词与钟面小时不在同一时段桶（严重度「低」）。钟面缺 ⇒
///    该判据不判。
/// 3. **事实**：文本声称在某个地名，而角色实际所在地的地名不是它（严重度「中」）。
///    角色位置未知（状态面缺 `agent/<名>/cell`）⇒ 不判。
/// 4. **世界观**：文本触碰世界观约束里的禁令尾串（严重度「中」）。世界观面缺 ⇒ 不判。
/// 5. **人物**：文本触碰画像一致性规则里的 OOC 尾串（严重度「中」）。角色规则未知 ⇒ 不判。
///
/// **`who` 与去重键取形参 `agent.name`**（不做事后从状态面反推）：与参照实现
/// `worldsim/consistency.py:230-260` 同式（那边用 `agent.name` 作 who 与去重键）。
/// `agent.name` 为空 ⇒ 角色态判据（①③⑤）显式不判、`who` 留空串——缺数据不等于没问题，
/// 也不等于有问题（`04-世界推演.md:701`）。
pub fn check_turn(agent: &Agent, turn_text: &str, ctx: &Ctx<'_>) -> Vec<Finding> {
    let text = turn_text.trim();
    if text.is_empty() {
        return Vec::new();
    }
    let name = agent.name.as_str();
    let who = name.to_string();
    let evidence = evidence_of(text);
    let mut out: Vec<Finding> = Vec::new();
    let mut seen: BTreeSet<(String, Category, String)> = BTreeSet::new();

    // 判据一：死而行动（时间线，高）。存活位缺键 ⇒ 显式不判（`04-世界推演.md:701`）。
    if !name.is_empty()
        && let Some(false) = alive_of(ctx.state, name)
    {
        push(
            &mut out,
            &mut seen,
            &who,
            conf_of(ctx.cfg, Category::Timeline),
            &evidence,
            Category::Timeline,
            Severity::High,
            DEATH_RULE,
            DEATH_DETAIL.to_string(),
        );
    }

    // 判据二：时段词与钟面小时不同桶（时间线，低）。
    // 钟面小时未知时无法比对时段词，跳过（缺失即不判，不用默认时刻）。
    if let Some(hour) = ctx.clock.and_then(|clock| clock.hour()) {
        for (word, period) in &ctx.cfg.period_words {
            if text.contains(word.as_str()) && !in_bucket(hour, period.lo, period.hi) {
                push(
                    &mut out,
                    &mut seen,
                    &who,
                    conf_of(ctx.cfg, Category::Timeline),
                    &evidence,
                    Category::Timeline,
                    Severity::Low,
                    word,
                    format!("文本说『{word}』, 此刻 hour={hour:.1}"),
                );
            }
        }
    }

    // 判据三：断言所在与实际所在不符（事实，中）。
    if !name.is_empty()
        && let Some(cell) = cell_of(ctx.state, name)
    {
        let places = places_of(ctx.space);
        let actual = place_at(&places, &cell);
        for place in &places.names {
            if place.chars().count() < MIN_PLACE_LEN {
                continue;
            }
            if actual.as_deref() == Some(place.as_str()) {
                continue;
            }
            if FACT_PREFIXES
                .iter()
                .any(|prefix| text.contains(&format!("{prefix}{place}")))
            {
                push(
                    &mut out,
                    &mut seen,
                    &who,
                    conf_of(ctx.cfg, Category::Fact),
                    &evidence,
                    Category::Fact,
                    Severity::Medium,
                    place.as_str(),
                    format!(
                        "声称在『{place}』, 实际位置『{}』",
                        actual.as_deref().unwrap_or("未知")
                    ),
                );
            }
        }
    }

    // 判据四：触碰世界观禁令（世界观，中）。
    if let Some(view) = ctx.worldview {
        for rule in view.constraints() {
            for (neg, tail) in neg_hits(rule, &WORLD_NEG, WORLD_TAIL, &WORLD_STRIP) {
                if !bigram_hit(&tail, text) {
                    continue;
                }
                push(
                    &mut out,
                    &mut seen,
                    &who,
                    conf_of(ctx.cfg, Category::Worldview),
                    &evidence,
                    Category::Worldview,
                    Severity::Medium,
                    &format!("{neg}{tail}"),
                    format!("触碰规则『…{neg}{tail}…』"),
                );
            }
        }
    }

    // 判据五：触碰画像 OOC 规则（人物，中）。
    if !name.is_empty() {
        for rule in rules_of(ctx.state, name) {
            for (neg, tail) in neg_hits(&rule, &OOC_NEG, OOC_TAIL, &OOC_STRIP) {
                if !text.contains(tail.as_str()) {
                    continue;
                }
                push(
                    &mut out,
                    &mut seen,
                    &who,
                    conf_of(ctx.cfg, Category::Persona),
                    &evidence,
                    Category::Persona,
                    Severity::Medium,
                    &format!("{neg}{tail}"),
                    format!("触画像规则『…{neg}{tail}…』"),
                );
            }
        }
    }

    out
}

impl Finding {
    /// 构造落盘行（八键面）。
    ///
    /// `fid` 由落盘方发号（本模块去重不烧号）；其余七键逐字取本结构体的字段。
    /// 字节序由落盘方的 `canonical_json` 单源负责，本件只给行面。
    pub fn row(&self, fid: u64) -> BTreeMap<String, serde_json::Value> {
        let mut row = BTreeMap::new();
        row.insert("fid".to_string(), serde_json::Value::from(fid));
        row.insert(
            "category".to_string(),
            serde_json::Value::from(self.category.as_str()),
        );
        row.insert(
            "severity".to_string(),
            serde_json::Value::from(self.severity.as_str()),
        );
        row.insert("who".to_string(), serde_json::Value::from(self.who.clone()));
        row.insert(
            "rule".to_string(),
            serde_json::Value::from(self.rule.clone()),
        );
        row.insert(
            "evidence".to_string(),
            serde_json::Value::from(self.evidence.clone()),
        );
        row.insert(
            "detail".to_string(),
            serde_json::Value::from(self.detail.clone()),
        );
        row.insert("conf".to_string(), serde_json::Value::from(self.conf));
        row
    }

    /// 落盘行的键面闭合闸：多余键 / 缺键 / 值不合形 ⇒ `Err`（该 finding 被拒，不写流件）。
    ///
    /// 错误面归 crate 根的 `Error::Config`：缺键 ⇒ `Config::MissingKey`、
    /// 多余键 ⇒ `Config::UnknownKey`、类别 / 严重度不合闭集 ⇒ `Config::BadType`、
    /// 置信度越界 ⇒ `Config::OutOfRange`。
    pub fn check_row(row: &BTreeMap<String, serde_json::Value>) -> Result<(), Error> {
        for key in FINDING_KEYS {
            if !row.contains_key(key) {
                return Err(row_error(Config::MissingKey { key }));
            }
        }
        for key in row.keys() {
            if !FINDING_KEYS.contains(&key.as_str()) {
                return Err(row_error(Config::UnknownKey { key: key.clone() }));
            }
        }
        let Some(_who) = row.get("who").and_then(|value| value.as_str()) else {
            return Err(row_error(Config::BadType { key: "who" }));
        };
        for key in ["rule", "evidence", "detail"] {
            if row.get(key).and_then(|value| value.as_str()).is_none() {
                return Err(row_error(Config::BadType { key }));
            }
        }
        let Some(category) = row.get("category").and_then(|value| value.as_str()) else {
            return Err(row_error(Config::BadType { key: "category" }));
        };
        if Category::try_from(category).is_err() {
            return Err(row_error(Config::BadType { key: "category" }));
        }
        let Some(severity) = row.get("severity").and_then(|value| value.as_str()) else {
            return Err(row_error(Config::BadType { key: "severity" }));
        };
        if Severity::try_from(severity).is_err() {
            return Err(row_error(Config::BadType { key: "severity" }));
        }
        let Some(conf) = row.get("conf").and_then(|value| value.as_f64()) else {
            return Err(row_error(Config::BadType { key: "conf" }));
        };
        if !(0.0..=1.0).contains(&conf) {
            return Err(row_error(Config::OutOfRange { key: "conf" }));
        }
        let Some(fid) = row.get("fid").and_then(|value| value.as_u64()) else {
            return Err(row_error(Config::BadType { key: "fid" }));
        };
        if fid < 1 {
            return Err(row_error(Config::OutOfRange { key: "fid" }));
        }
        Ok(())
    }
}

// —— 内部实现 ——

/// 落一条 finding（带 `(who, category, rule)` 去重）。
#[expect(
    clippy::too_many_arguments,
    reason = "落账面是七键结构，按键逐个传入以免再包一层元组"
)]
fn push(
    out: &mut Vec<Finding>,
    seen: &mut BTreeSet<(String, Category, String)>,
    who: &str,
    conf: f64,
    evidence: &str,
    category: Category,
    severity: Severity,
    rule: &str,
    detail: String,
) {
    if !seen.insert((who.to_string(), category, rule.to_string())) {
        return;
    }
    out.push(Finding {
        category,
        severity,
        who: who.to_string(),
        rule: rule.to_string(),
        evidence: evidence.to_string(),
        detail,
        conf,
    });
}

/// 判定置信度（取 `consistency.conf` 表；表外按 0.0 读）。
fn conf_of(cfg: &crate::mech::config::Consistency, category: Category) -> f64 {
    cfg.conf.get(category.as_str()).copied().unwrap_or(0.0)
}

/// 证据摘录（回合文本的前 [`EVID_CAP`] 字）。
fn evidence_of(text: &str) -> String {
    text.chars().take(EVID_CAP).collect()
}

/// 时段桶判定（含跨零点环形；参照实现 `worldsim/consistency.py:112` 的 `_in_bucket`）。
fn in_bucket(hour: f64, lo: u64, hi: u64) -> bool {
    if lo < hi {
        return hour >= f64::from(u32::try_from(lo).unwrap_or(0))
            && hour < f64::from(u32::try_from(hi).unwrap_or(24));
    }
    let lo_hour = f64::from(u32::try_from(lo).unwrap_or(0));
    let hi_hour = f64::from(u32::try_from(hi).unwrap_or(24));
    hour >= lo_hour || hour < hi_hour
}

/// 角色的存活位（缺键 ⇒ `None`：显式不判，不按「存活」兜底）。
///
/// E34 修法：旧实现缺键按存活读（`unwrap_or(true)`），把「缺数据」折成「没问题」。
/// 现改为三态：`Some(true)` / `Some(false)` / `None`（缺键或非布尔），由调用方显式处置
/// （`04-世界推演.md:701`：缺数据不等于没问题，判定方要么跳过该闸，要么显式判不过）。
fn alive_of(state: &Store, name: &str) -> Option<bool> {
    state
        .read(&format!("{AGENT_PREFIX}{name}/alive"))
        .and_then(|entry| entry.value.as_bool())
}

/// 角色所在格（缺键 ⇒ 位置未知 ⇒ 不判事实）。
fn cell_of(state: &Store, name: &str) -> Option<Cell> {
    let entry = state.read(&format!("{AGENT_PREFIX}{name}/cell"))?;
    let items = entry.value.as_array()?;
    if items.len() != 3 {
        return None;
    }
    let mut coords = [0i32; 3];
    for (item, slot) in items.iter().zip(coords.iter_mut()) {
        let raw = item.as_i64()?;
        let Ok(value) = i32::try_from(raw) else {
            return None;
        };
        *slot = value;
    }
    Some(Cell(coords[0], coords[1], coords[2]))
}

/// 角色的画像一致性规则（缺键 ⇒ 无规则 ⇒ 人物判据不判）。
fn rules_of(state: &Store, name: &str) -> Vec<String> {
    let Some(entry) = state.read(&format!("{AGENT_PREFIX}{name}/consistency_rules")) else {
        return Vec::new();
    };
    let Some(items) = entry.value.as_array() else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| item.as_str().map(|text| text.to_string()))
        .collect()
}

/// 地名表与归属面：地点注册表（地名 / 代表格 / 区域格集）。
struct Places {
    /// 地名表（保序、去重）。
    names: Vec<String>,
    /// 地点代表格。
    cells: BTreeMap<String, Cell>,
    /// 地点区域格集。
    areas: BTreeMap<String, Vec<Cell>>,
}

/// 读地点注册表（`place_cells` / `place_areas` 两键）。
fn places_of(space: &Space) -> Places {
    let mut places = Places {
        names: Vec::new(),
        cells: BTreeMap::new(),
        areas: BTreeMap::new(),
    };
    let Ok(value) = serde_json::to_value(space) else {
        return places;
    };
    let Some(object) = value.as_object() else {
        return places;
    };
    if let Some(cells) = object
        .get("place_cells")
        .and_then(|value| value.as_object())
    {
        for (name, cell) in cells {
            let Some(cell) = cell_from_value(cell) else {
                continue;
            };
            places.cells.insert(name.clone(), cell);
            places.push_name(name);
        }
    }
    if let Some(areas) = object
        .get("place_areas")
        .and_then(|value| value.as_object())
    {
        for (name, list) in areas {
            let Some(items) = list.as_array() else {
                continue;
            };
            let cells: Vec<Cell> = items.iter().filter_map(cell_from_value).collect();
            places.areas.insert(name.clone(), cells);
            places.push_name(name);
        }
    }
    places
}

/// 某格所属的地名（先看区域格集，再看代表格；都不命中 ⇒ 位置未知）。
fn place_at(places: &Places, cell: &Cell) -> Option<String> {
    for (name, cells) in &places.areas {
        if cells.iter().any(|inside| inside == cell) {
            return Some(name.clone());
        }
    }
    places
        .cells
        .iter()
        .find(|(_, representative)| **representative == *cell)
        .map(|(name, _)| name.clone())
}

/// 解一格坐标（三元整数数组）。
fn cell_from_value(value: &serde_json::Value) -> Option<Cell> {
    let items = value.as_array()?;
    if items.len() != 3 {
        return None;
    }
    let mut coords = [0i32; 3];
    for (item, slot) in items.iter().zip(coords.iter_mut()) {
        let raw = item.as_i64()?;
        let Ok(number) = i32::try_from(raw) else {
            return None;
        };
        *slot = number;
    }
    Some(Cell(coords[0], coords[1], coords[2]))
}

impl Places {
    /// 记一个地名（保序、去重）。
    fn push_name(&mut self, name: &str) {
        if name.is_empty() || self.names.iter().any(|known| known == name) {
            return;
        }
        self.names.push(name.to_string());
    }
}

/// 否定词命中：返回 `(否定词, 尾串)` 列表。
///
/// 逐字照参照实现 `worldsim/consistency.py:99-113` 的 `_neg_hits`：每条规则扫**全部**
/// 否定词；段界 = 下一否定词现身位；同位次长词优先（消重叠）；尾串按字数帽截断并剔标点；
/// 尾串不足两字不算命中。
fn neg_hits(rule: &str, negs: &[&str], cap: usize, strip: &[char]) -> Vec<(String, String)> {
    let chars: Vec<char> = rule.chars().collect();
    let mut occurrences: Vec<(usize, usize, &str)> = Vec::new();
    for neg in negs {
        let needle: Vec<char> = neg.chars().collect();
        let width = needle.len();
        if width == 0 || width > chars.len() {
            continue;
        }
        for start in 0..=chars.len() - width {
            if chars[start..start + width] == needle[..] {
                occurrences.push((start, width, neg));
            }
        }
    }
    occurrences.sort_by(|left, right| left.0.cmp(&right.0).then(right.1.cmp(&left.1)));
    let mut taken: BTreeSet<usize> = BTreeSet::new();
    let mut out: Vec<(String, String)> = Vec::new();
    for (index, (start, width, neg)) in occurrences.iter().enumerate() {
        if taken.contains(start) {
            continue;
        }
        taken.insert(*start);
        let next = occurrences[index + 1..]
            .iter()
            .find(|(at, _, _)| *at > *start)
            .map(|(at, _, _)| *at)
            .unwrap_or(chars.len());
        let end = (start + width + cap).min(next).max(start + width);
        let tail: String = chars[start + width..end]
            .iter()
            .collect::<String>()
            .trim_matches(|ch: char| strip.contains(&ch))
            .to_string();
        if tail.chars().count() >= 2 {
            out.push(((*neg).to_string(), tail));
        }
    }
    out
}

/// 世界观触碰判据：尾串 bigram 与文本交叠（剔停用词）。
///
/// 逐字照参照实现 `worldsim/consistency.py:115-118` 的 `_bigram_hit`。
fn bigram_hit(tail: &str, text: &str) -> bool {
    let chars: Vec<char> = tail.chars().collect();
    chars
        .windows(2)
        .map(|pair| pair.iter().collect::<String>())
        .filter(|gram| !GRAM_STOP.contains(&gram.as_str()))
        .any(|gram| text.contains(gram.as_str()))
}

/// ctx 闭合闸的缺键错误（装配期形态）。
fn missing(key: &'static str) -> Error {
    Error::Config {
        origin: PathBuf::from(CTX_ORIGIN),
        line: 0,
        why: Config::MissingKey { key },
    }
}

/// 落盘行的不合形错误。
fn row_error(why: Config) -> Error {
    Error::Config {
        origin: PathBuf::from(CTX_ORIGIN),
        line: 0,
        why,
    }
}
