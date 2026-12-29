//! `crate::mech::config` —— 配置单源：八段 YAML 装配期一次反序列化进不可变快照。
//!
//! 纪律：
//!
//! 键面：`configs/worldsim/worldsim.yaml` 承载 `weather` / `economy` / `judge` / `agents` /
//! `consistency` / `limits` 六段，`configs/worldsim/budget.yaml` 承载 `budget` 段，
//! `configs/worldsim/schedule.yaml` 承载 `schedule` 段；每段的键面以这三份文件的冻结键
//! 为准（`02-crate与目标文件.md:728-731`）。

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use serde::{Deserialize, Serialize};

/// 失败面闭集（`Config` 五变体，契约表 `01-契约与错误面.md:223`）。
///
/// 定义点在 crate 根（`_plan/world_mech-plan.json` notes 第 3 条）；本模块显式再导出，
/// 使 `crate::mech::config::Config` 与 `crate::mech::Config` 同名可达（禁通配再导出）。
pub use crate::mech::Config;

// —— 闭集 ——

// 八段闭集：段名逐字为 `weather` / `economy` / `budget` / `schedule` / `judge` /
// `agents` / `consistency` / `limits`（`02-crate与目标文件.md:167`、
// `01-契约与错误面.md:762`）。
// 注：闭集由宏展开，宏调用处挂 `///` 会被 rustdoc 判为「宏调用不生成文档」；先例见
// `kernel_schema/src/material_pack.rs:25-26`。
kernel::wire_closed_set!(Section {
    Weather => "weather",
    Economy => "economy",
    Budget => "budget",
    Schedule => "schedule",
    Judge => "judge",
    Agents => "agents",
    Consistency => "consistency",
    Limits => "limits",
});

// 判定链步名闭集（四步）：表外步名在装配期即 `Err`（`04-世界推演.md:448`）。
//
// 落盘名与 `crate::mech::judge` 的四步一一对应；本闭集是**配置面**的步名闭集，
// 判定链侧应复用本闭集，不另持第二份步名表。
// 注：闭集由宏展开，宏调用处挂 `///` 会被 rustdoc 判为「宏调用不生成文档」；先例见
// `kernel_schema/src/material_pack.rs:25-26`。
kernel::wire_closed_set!(Step {
    Classify => "classify",
    Cause => "cause",
    Consequences => "consequences",
    Agency => "agency",
});

// 预算五档档名闭集：`regular` / `reaction` / `boost` / `director` / `attendee`
// （与 L1 `kernel::schema::model::Class` 五值同集；配置面的落盘名取小写，
// 见 `configs/worldsim/budget.yaml` 的 `tiers` 键面）。
// 注：闭集由宏展开，宏调用处挂 `///` 会被 rustdoc 判为「宏调用不生成文档」；先例见
// `kernel_schema/src/material_pack.rs:25-26`。
kernel::wire_closed_set!(Tier {
    Regular => "regular",
    Reaction => "reaction",
    Boost => "boost",
    Director => "director",
    Attendee => "attendee",
});

/// 判定链步数（四步）：每档槽数的下界（`04-世界推演.md:428`、`:439`）。
///
/// 与 `kernel::engine::schedule::JUDGE_STEPS`（L2 的同名常量）与
/// [`Step::ALL`]`len()` 同值；本模块是 L0 契约层，不向下依赖 L2，故由判定链侧断言
/// 两侧相等。
pub use kernel::schema::tuning::WORLD_MECH_JUDGE_STEPS as JUDGE_STEPS;

// —— 错误面 ——

/// 配置快照错误面（模块级错误类型，落 `crate::mech::config`）。
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// YAML 解析失败，行号回指原文。
    #[error("配置 YAML 解析失败：{origin}:{line}（{why:?}）")]
    BadYaml {
        /// 出问题的配置文件。
        origin: PathBuf,
        /// 出错行号（从 1 起；无位置信息时为 0）。
        line: u32,
        /// 失败面（语法错落在 `Config::Syntax`）。
        why: Config,
    },
    /// 取值不合契约。
    #[error("配置取值不合契约：{key}（{why:?}）")]
    BadValue {
        /// 不合契约的键（静态键名）。
        key: &'static str,
        /// 失败面。
        why: Config,
    },
}

// —— 主类型 ——

/// 装配期一次取定的不可变配置快照（八段）。
///
/// 键面：`<段>.<键>`；容器再往下带一层——映射带子键（`段.键.子键`），序列带下标
/// （`段.键.下标`）。三张表分别是字符串面、数值面、布尔面；读取面只经这三张表，
/// 读取不到即 `Err`，不返回缺省值。
///
/// **不实现 `Default`**（`01-契约与错误面.md:762`）：「配置坏了还继续跑」写不出来。
#[derive(Clone, Debug)]
pub struct Snapshot {
    /// 字符串字段（值经驻留表共享同一 `Arc<str>`）。
    pub values: HashMap<String, Arc<str>>,
    /// 数值字段。
    pub numbers: HashMap<String, f64>,
    /// 布尔字段。
    pub flags: HashMap<String, bool>,
}

impl<'de> Deserialize<'de> for Snapshot {
    /// 从 `{values, numbers, flags}` 三张表反序列化；字符串值经驻留表共享。
    ///
    /// 说明：本工作区的 `serde` 只开 `derive` 特性（`rewrite/Cargo.toml` 的
    /// `[workspace.dependencies]`），而 `Arc<str>` 的 `Deserialize` 实现挂在 `rc`
    /// 特性下，故此处手写实现而非 `#[derive(Deserialize)]`；公开面
    /// （`Snapshot: Deserialize`）与规格的类型面等价。
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        /// 三张表的落盘形（字符串先落 `String`，再经驻留表转 `Arc<str>`）。
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Raw {
            /// 字符串表。
            values: HashMap<String, String>,
            /// 数值表。
            numbers: HashMap<String, f64>,
            /// 布尔表。
            flags: HashMap<String, bool>,
        }

        let raw = Raw::deserialize(deserializer)?;
        let mut values = HashMap::with_capacity(raw.values.len());
        for (key, text) in raw.values {
            values.insert(key, intern(&text));
        }
        Ok(Snapshot {
            values,
            numbers: raw.numbers,
            flags: raw.flags,
        })
    }
}

// —— 辅助类型（只服务两件事：行号回指 / 逐行读表） ——

/// 行定位：把 YAML 解析失败的行号带回错误面。
///
/// 只服务一件事——`Error::BadYaml { line, .. }` 的行号来源；不引入新的
/// 公开能力。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line {
    /// 行号（从 1 起；无位置信息时为 0）。
    number: u32,
}

impl Line {
    /// 新建行定位。
    pub const fn new(number: u32) -> Self {
        Line { number }
    }

    /// 行号。
    pub const fn number(self) -> u32 {
        self.number
    }
}

/// 行表游标：按稳定键序逐行读一张表里某一段的条目。
///
/// 只服务一件事——「逐行读表」；不引入新的公开能力。
#[derive(Clone, Debug)]
pub struct Cursor<T> {
    /// 行集（行序即读序）。
    rows: Vec<(String, T)>,
    /// 读到的位置。
    index: usize,
}

impl<T: Clone> Cursor<T> {
    /// 由行集建游标（行序由调用方给定；本模块按键序给）。
    pub fn new(rows: Vec<(String, T)>) -> Self {
        Cursor { rows, index: 0 }
    }

    /// 取下一行；取尽即 `None`。
    ///
    /// 不以 `next` 命名：游标不是迭代器（不实现 `Iterator`），避免与
    /// `std::iter::Iterator::next` 混淆（`clippy::should_implement_trait`）。
    pub fn pull(&mut self) -> Option<(String, T)> {
        let row = self.rows.get(self.index)?.clone();
        self.index += 1;
        Some(row)
    }

    /// 剩余行数。
    pub fn remaining(&self) -> usize {
        self.rows.len().saturating_sub(self.index)
    }
}

// —— 段内结构体（八个子配置） ——

/// `weather` 段（冻结键来自 `configs/worldsim/worldsim.yaml` 的 `[weather]` 节）。
#[derive(Clone, Debug, PartialEq)]
pub struct Weather {
    /// 天气是否启用。
    pub enabled: bool,
    /// 天气周期（回合数）。
    pub period: f64,
    /// 推进速度。
    pub speed: f64,
    /// 强度峰值。
    pub peak: f64,
    /// 室内因子（室内取值按此折算）。
    pub indoor_factor: f64,
    /// 剂量增速。
    pub dose_rate: f64,
    /// 剂量衰减系数。
    pub dose_decay: f64,
    /// 带宽。
    pub band_w: f64,
    /// 四档强度界（严格递增；四界判据在天气模块的构造期）。
    pub tier_bounds: [f64; 4],
    /// 画布上限（格数）。
    pub canvas_cap: u64,
    /// 强制强度（`null` ⇒ 不强制）。
    pub forced_level: Option<f64>,
}

/// `economy` 段（冻结键来自 `configs/worldsim/worldsim.yaml` 的 `[economy]` 节）。
#[derive(Clone, Debug, PartialEq)]
pub struct Economy {
    /// 证据门槛。
    pub evidence_threshold: f64,
    /// 注意力代价。
    pub attention_cost: f64,
    /// 每回合助推额度。
    pub boost_per_round: f64,
    /// 助推存量上限。
    pub boost_max_stock: f64,
    /// 存款利率。
    pub deposit_rate: f64,
    /// 贷款利率。
    pub loan_rate: f64,
    /// 账目来源闭集（落盘字面即账目名）。
    pub ledger_sources: Vec<Arc<str>>,
    /// 声望衰减。
    pub reputation_decay: f64,
    /// 声望下界。
    pub reputation_min: f64,
    /// 声望上界。
    pub reputation_max: f64,
    /// 提案奖励。
    pub pitch_reward: f64,
    /// 提案周期（回合数）。
    pub pitch_period_rounds: f64,
    /// 提案投票是否启用。
    pub pitch_vote_enabled: bool,
    /// 偷窃敌意阈值。
    pub steal_hostility_threshold: f64,
    /// 每角色每回合口粮消耗（计数；正值结算至少扣 1）。
    pub consume_per_agent: f64,
    /// 每角色每回合维持费（计数；正值结算至少扣 1）。
    pub upkeep_fee: f64,
    /// 逾期声望罚分。
    pub overdue_rep_penalty: f64,
}

/// `budget` 段（冻结键来自 `configs/worldsim/budget.yaml` 的 `[budget]` 节）。
#[derive(Clone, Debug, PartialEq)]
pub struct Budget {
    /// 预算五档：每回合判定槽数（每档 ≥ [`JUDGE_STEPS`]，装配期闸）。
    pub tiers: BTreeMap<Tier, u64>,
    /// 缺省回合档。
    pub default_class: Tier,
}

/// `schedule` 段（冻结键来自 `configs/worldsim/schedule.yaml` 的 `[schedule]` 节）。
#[derive(Clone, Debug, PartialEq)]
pub struct Schedule {
    /// 缺省组件序。
    pub component_order_default: Vec<Arc<str>>,
    /// 按回合档覆盖的组件序（空覆盖读作空序）。
    pub component_order_per_class: BTreeMap<Tier, Vec<Arc<str>>>,
    /// 行动环序模式（落盘字面由调度侧解释）。
    pub next_acting_mode: Arc<str>,
    /// 选取权阈值。
    pub llm_select_threshold: f64,
}

/// `judge` 段（冻结键来自 `configs/worldsim/worldsim.yaml` 的 `[judge]` 节）。
#[derive(Clone, Debug, PartialEq)]
pub struct Judge {
    /// 判定步序（步名取 [`Step`] 闭集；表外步名在装配期即拒）。
    pub steps: Vec<Step>,
    /// 高关注票制是否启用。
    pub votes_high_enabled: bool,
    /// 高关注票数。
    pub votes_high: f64,
    /// 驱力增量上限。
    pub drive_delta_limit: f64,
}

/// `agents` 段（冻结键来自 `configs/worldsim/worldsim.yaml` 的 `[agents]` 节）。
#[derive(Clone, Debug, PartialEq)]
pub struct Agents {
    /// 驱力基线（键为驱力键名）。
    pub needs_baseline: BTreeMap<String, f64>,
    /// 每小时驱力衰减（键为驱力键名）。
    pub decay_per_hour: BTreeMap<String, f64>,
    /// 驱力阈值（键为驱力键名）。
    pub threshold: BTreeMap<String, f64>,
    /// 目标数上限。
    pub goal_cap: f64,
    /// 焦虑上限。
    pub anxiety_max: f64,
    /// 攻击性上限。
    pub aggression_max: f64,
    /// 维护压力的 safety 降幅。
    pub upkeep_safety_drop: f64,
    /// 维护压力的 aggression 升幅。
    pub upkeep_aggression_bump: f64,
}

/// `consistency` 段（冻结键来自 `configs/worldsim/worldsim.yaml` 的 `[consistency]` 节）。
#[derive(Clone, Debug, PartialEq)]
pub struct Consistency {
    /// 一致性判据的置信阈值（键为判据类别名）。
    pub conf: BTreeMap<String, f64>,
    /// 时段词窗（键为时段名）。
    pub period_words: BTreeMap<String, Period>,
    /// 摘要条数上限。
    pub digest_cap: f64,
}

/// 时段词窗（`lo` / `hi` 两端小时）。
#[derive(Clone, Debug, PartialEq)]
pub struct Period {
    /// 起点小时。
    pub lo: u64,
    /// 终点小时。
    pub hi: u64,
}

/// `limits` 段（冻结键来自 `configs/worldsim/worldsim.yaml` 的 `[limits]` 节）。
#[derive(Clone, Debug, PartialEq)]
pub struct Limits {
    /// 邻里访问上限。
    pub neighborhood_visits: u64,
    /// 级联遍数上限。
    pub cascade_passes: u64,
}

// —— 键面表（装配期用） ——

/// 段内键的值形：决定落哪张表、怎么摊平。
enum Shape {
    /// 数值标量 → `numbers` 表。
    Number,
    /// 布尔标量 → `flags` 表。
    Flag,
    /// 字符串标量 → `values` 表。
    Text,
    /// 字符串序列 → `values` 表（键带下标）。
    Texts,
    /// 定长数值序列 → `numbers` 表（键带下标）。
    Numbers(usize),
    /// 可选数值（YAML 允许 `null`；`null` 不落表，读取面读作 `None`）。
    Optional,
    /// 映射：子键闭集 + 逐子键的值形（子键缺即拒）。
    Map(&'static [(&'static str, &'static Shape)]),
    /// 映射：子键闭集 + 逐子键的值形（子键可缺；缺者不落表）。
    MapOpt(&'static [(&'static str, &'static Shape)]),
}

/// 数值形状（供静态表引用）。
const NUMBER: &Shape = &Shape::Number;
/// 布尔形状（供静态表引用）。
const FLAG: &Shape = &Shape::Flag;
/// 字符串形状（供静态表引用）。
const TEXT: &Shape = &Shape::Text;
/// 字符串序列形状（供静态表引用）。
const TEXTS: &Shape = &Shape::Texts;
/// 档值形状（`max_calls` 一键）。
const MAX_CALLS: &Shape = &Shape::Map(&[("max_calls", NUMBER)]);
/// 按档覆盖的组件序形状（子键可缺）。
const TIER_ORDER: &Shape = &Shape::MapOpt(&[
    ("regular", TEXTS),
    ("reaction", TEXTS),
    ("boost", TEXTS),
    ("director", TEXTS),
    ("attendee", TEXTS),
]);
/// 驱力键形状（四个驱力键，同一形状）。
const NEEDS: &Shape = &Shape::Map(&[
    ("libido_supply", NUMBER),
    ("narcissistic_supply", NUMBER),
    ("safety", NUMBER),
    ("superego_pressure", NUMBER),
]);
/// 时段词窗形状（`lo` / `hi` 两键）。
const PERIODS: &Shape = &Shape::Map(&[("lo", NUMBER), ("hi", NUMBER)]);

/// `weather` 段的键面表（冻结键来自 `configs/worldsim/worldsim.yaml` 的 `[weather]` 节）。
const WEATHER_KEYS: &[Field] = &[
    ("enabled", "weather.enabled", FLAG),
    ("period", "weather.period", NUMBER),
    ("speed", "weather.speed", NUMBER),
    ("peak", "weather.peak", NUMBER),
    ("indoor_factor", "weather.indoor_factor", NUMBER),
    ("dose_rate", "weather.dose_rate", NUMBER),
    ("dose_decay", "weather.dose_decay", NUMBER),
    ("band_w", "weather.band_w", NUMBER),
    ("tier_bounds", "weather.tier_bounds", &Shape::Numbers(4)),
    ("canvas_cap", "weather.canvas_cap", NUMBER),
    ("forced_level", "weather.forced_level", &Shape::Optional),
];

/// `economy` 段的键面表（冻结键来自 `configs/worldsim/worldsim.yaml` 的 `[economy]` 节）。
const ECONOMY_KEYS: &[Field] = &[
    ("evidence_threshold", "economy.evidence_threshold", NUMBER),
    ("attention_cost", "economy.attention_cost", NUMBER),
    ("boost_per_round", "economy.boost_per_round", NUMBER),
    ("boost_max_stock", "economy.boost_max_stock", NUMBER),
    ("deposit_rate", "economy.deposit_rate", NUMBER),
    ("loan_rate", "economy.loan_rate", NUMBER),
    ("ledger_sources", "economy.ledger_sources", TEXTS),
    ("reputation_decay", "economy.reputation_decay", NUMBER),
    ("reputation_min", "economy.reputation_min", NUMBER),
    ("reputation_max", "economy.reputation_max", NUMBER),
    ("pitch_reward", "economy.pitch_reward", NUMBER),
    ("pitch_period_rounds", "economy.pitch_period_rounds", NUMBER),
    ("pitch_vote_enabled", "economy.pitch_vote_enabled", FLAG),
    (
        "steal_hostility_threshold",
        "economy.steal_hostility_threshold",
        NUMBER,
    ),
    ("consume_per_agent", "economy.consume_per_agent", NUMBER),
    ("upkeep_fee", "economy.upkeep_fee", NUMBER),
    ("overdue_rep_penalty", "economy.overdue_rep_penalty", NUMBER),
];

/// `budget` 段的键面表（冻结键来自 `configs/worldsim/budget.yaml` 的 `[budget]` 节）。
const BUDGET_KEYS: &[Field] = &[
    (
        "tiers",
        "budget.tiers",
        &Shape::Map(&[
            ("regular", MAX_CALLS),
            ("reaction", MAX_CALLS),
            ("boost", MAX_CALLS),
            ("director", MAX_CALLS),
            ("attendee", MAX_CALLS),
        ]),
    ),
    ("default_class", "budget.default_class", TEXT),
];

/// `schedule` 段的键面表（冻结键来自 `configs/worldsim/schedule.yaml` 的 `[schedule]` 节）。
const SCHEDULE_KEYS: &[Field] = &[
    (
        "component_order",
        "schedule.component_order",
        &Shape::Map(&[("default", TEXTS), ("per_class", TIER_ORDER)]),
    ),
    (
        "next_acting",
        "schedule.next_acting",
        &Shape::Map(&[("mode", TEXT), ("llm_select_threshold", NUMBER)]),
    ),
];

/// `judge` 段的键面表（冻结键来自 `configs/worldsim/worldsim.yaml` 的 `[judge]` 节）。
const JUDGE_KEYS: &[Field] = &[
    ("steps", "judge.steps", TEXTS),
    ("votes_high_enabled", "judge.votes_high_enabled", FLAG),
    ("votes_high", "judge.votes_high", NUMBER),
    ("drive_delta_limit", "judge.drive_delta_limit", NUMBER),
];

/// `agents` 段的键面表（冻结键来自 `configs/worldsim/worldsim.yaml` 的 `[agents]` 节）。
const AGENTS_KEYS: &[Field] = &[
    ("needs_baseline", "agents.needs_baseline", NEEDS),
    ("decay_per_hour", "agents.decay_per_hour", NEEDS),
    ("threshold", "agents.threshold", NEEDS),
    ("goal_cap", "agents.goal_cap", NUMBER),
    ("anxiety_max", "agents.anxiety_max", NUMBER),
    ("aggression_max", "agents.aggression_max", NUMBER),
    ("upkeep_safety_drop", "agents.upkeep_safety_drop", NUMBER),
    (
        "upkeep_aggression_bump",
        "agents.upkeep_aggression_bump",
        NUMBER,
    ),
];

/// `consistency` 段的键面表（冻结键来自 `configs/worldsim/worldsim.yaml` 的
/// `[consistency]` 节）。
const CONSISTENCY_KEYS: &[Field] = &[
    (
        "conf",
        "consistency.conf",
        &Shape::Map(&[
            ("时间线", NUMBER),
            ("事实", NUMBER),
            ("世界观", NUMBER),
            ("人物", NUMBER),
        ]),
    ),
    (
        "period_words",
        "consistency.period_words",
        &Shape::Map(&[
            ("清晨", PERIODS),
            ("上午", PERIODS),
            ("中午", PERIODS),
            ("下午", PERIODS),
            ("傍晚", PERIODS),
            ("夜晚", PERIODS),
            ("深夜", PERIODS),
        ]),
    ),
    ("digest_cap", "consistency.digest_cap", NUMBER),
];

/// `limits` 段的键面表（冻结键来自 `configs/worldsim/worldsim.yaml` 的 `[limits]` 节）。
const LIMITS_KEYS: &[Field] = &[
    ("neighborhood_visits", "limits.neighborhood_visits", NUMBER),
    ("cascade_passes", "limits.cascade_passes", NUMBER),
];

/// 键面条目：（字段名，错误面静态键路径，值形）。
type Field = (&'static str, &'static str, &'static Shape);

/// 进快照的配置件与其承载的段。
const FILES: &[(&str, &[Section])] = &[
    (
        "worldsim.yaml",
        &[
            Section::Weather,
            Section::Economy,
            Section::Judge,
            Section::Agents,
            Section::Consistency,
            Section::Limits,
        ],
    ),
    ("budget.yaml", &[Section::Budget]),
    ("schedule.yaml", &[Section::Schedule]),
];

// —— 装配期入口 ——

/// 装配期唯一的配置解析入口：读 `dir` 下的三份配置件，一次反序列化进八段快照。
///
/// 读 `worldsim.yaml` / `budget.yaml` / `schedule.yaml`；`sight.yaml` 的 10 键不进
/// 快照（由 `crate::mech::sight::Params` 承载）。装配期闸在此落地：每档槽数不得
/// 小于判定步数 [`JUDGE_STEPS`]，改小即 `Err`（`04-世界推演.md:439`）。
///
/// 配置错误是 `Err`，不走降级：本函数不持账本、不注入 sink。
pub fn snapshot(dir: &Path) -> Result<Snapshot, Error> {
    let mut tables = Tables::default();
    for &(file, sections) in FILES {
        let origin = dir.join(file);
        let text = std::fs::read_to_string(&origin).map_err(|_| Error::BadValue {
            key: file,
            why: Config::MissingKey { key: file },
        })?;
        let doc = yaml_serde::from_str::<yaml_serde::Value>(&text).map_err(|err| {
            let line = Line::new(
                err.location()
                    .map(|at| u32::try_from(at.line()).unwrap_or(0))
                    .unwrap_or(0),
            );
            Error::BadYaml {
                origin: origin.clone(),
                line: line.number(),
                why: Config::Syntax {
                    line: line.number(),
                },
            }
        })?;
        load_file(file, sections, &doc, &mut tables)?;
    }
    let snapshot = Snapshot {
        values: tables.values,
        numbers: tables.numbers,
        flags: tables.flags,
    };
    snapshot.validate()?;
    Ok(snapshot)
}

/// 三张表的写入面（装配期内部用）。
#[derive(Default)]
struct Tables {
    /// 字符串表。
    values: HashMap<String, Arc<str>>,
    /// 数值表。
    numbers: HashMap<String, f64>,
    /// 布尔表。
    flags: HashMap<String, bool>,
}

// —— 装配期校验与摊平 ——

/// 校验一份配置件：段名闭集 + 逐段装载。
fn load_file(
    file: &'static str,
    sections: &'static [Section],
    doc: &yaml_serde::Value,
    tables: &mut Tables,
) -> Result<(), Error> {
    let Some(mapping) = doc.as_mapping() else {
        return Err(bad_type(file));
    };
    for (key, _) in mapping.iter() {
        let Some(name) = key.as_str() else {
            return Err(bad_type(file));
        };
        if !sections.iter().any(|section| section.as_str() == name) {
            return Err(Error::BadValue {
                key: file,
                why: Config::UnknownKey {
                    key: format!("{file}.{name}"),
                },
            });
        }
    }
    for &section in sections {
        let Some(value) = map_get(mapping, section.as_str()) else {
            return Err(Error::BadValue {
                key: section.as_str(),
                why: Config::MissingKey {
                    key: section.as_str(),
                },
            });
        };
        load_section(section, value, tables)?;
    }
    Ok(())
}

/// 校验一段：段内键面闭集 + 缺键即拒 + 逐键值形，并把叶子摊进三张表。
fn load_section(
    section: Section,
    value: &yaml_serde::Value,
    tables: &mut Tables,
) -> Result<(), Error> {
    let Some(mapping) = value.as_mapping() else {
        return Err(bad_type(section.as_str()));
    };
    let keys = section_keys(section);
    for (key, _) in mapping.iter() {
        let Some(name) = key.as_str() else {
            return Err(bad_type(section.as_str()));
        };
        if !keys.iter().any(|(field, _, _)| *field == name) {
            return Err(Error::BadValue {
                key: section.as_str(),
                why: Config::UnknownKey {
                    key: format!("{}.{name}", section.as_str()),
                },
            });
        }
    }
    for &(field, path, shape) in keys {
        let Some(sub) = map_get(mapping, field) else {
            return Err(Error::BadValue {
                key: path,
                why: Config::MissingKey { key: path },
            });
        };
        flatten(path, path, shape, sub, tables)?;
    }
    validate_section(section, tables)?;
    Ok(())
}

/// 段内闭集校验：判定步名表外即拒（`04-世界推演.md:448`）、缺省档名表外即拒。
fn validate_section(section: Section, tables: &Tables) -> Result<(), Error> {
    if section == Section::Judge {
        let mut rows: Vec<(usize, String)> = tables
            .values
            .iter()
            .filter(|(name, _)| name.starts_with("judge.steps."))
            .map(|(name, text)| (index_of(name), text.as_ref().to_string()))
            .collect();
        rows.sort_by_key(|(index, _)| *index);
        let mut steps = Vec::with_capacity(rows.len());
        for (expect, (index, raw)) in rows.iter().enumerate() {
            if *index != expect {
                return Err(Error::BadValue {
                    key: "judge.steps",
                    why: Config::OutOfRange { key: "judge.steps" },
                });
            }
            let Ok(step) = Step::try_from(raw.as_str()) else {
                return Err(Error::BadValue {
                    key: "judge.steps",
                    why: Config::UnknownKey { key: raw.clone() },
                });
            };
            steps.push(step);
        }
        require_canonical_steps(&steps)?;
    }
    if section == Section::Budget
        && let Some(text) = tables.values.get("budget.default_class")
    {
        let raw: &str = text.as_ref();
        if Tier::try_from(raw).is_err() {
            return Err(Error::BadValue {
                key: "budget.default_class",
                why: Config::UnknownKey {
                    key: raw.to_string(),
                },
            });
        }
    }
    if section == Section::Economy {
        for (lookup, key) in [
            ("economy.consume_per_agent", "economy.consume_per_agent"),
            ("economy.upkeep_fee", "economy.upkeep_fee"),
        ] {
            let Some(value) = tables.numbers.get(lookup).copied() else {
                continue;
            };
            if !value.is_finite() || value < 0.0 {
                return Err(Error::BadValue {
                    key,
                    why: Config::OutOfRange { key },
                });
            }
        }
    }
    Ok(())
}

/// 按形状摊平一个叶子：数值落 `numbers`、布尔落 `flags`、字符串落 `values`。
///
/// `path` 是表键（动态），`static_path` 是错误面用的静态键。
fn flatten(
    path: &str,
    static_path: &'static str,
    shape: &Shape,
    value: &yaml_serde::Value,
    tables: &mut Tables,
) -> Result<(), Error> {
    match shape {
        Shape::Number => {
            let Some(number) = value.as_f64() else {
                return Err(bad_type(static_path));
            };
            tables.numbers.insert(path.to_string(), number);
        }
        Shape::Flag => {
            let Some(flag) = value.as_bool() else {
                return Err(bad_type(static_path));
            };
            tables.flags.insert(path.to_string(), flag);
        }
        Shape::Text => {
            let Some(text) = value.as_str() else {
                return Err(bad_type(static_path));
            };
            tables.values.insert(path.to_string(), intern(text));
        }
        Shape::Texts => {
            let Some(items) = value.as_sequence() else {
                return Err(bad_type(static_path));
            };
            for (index, item) in items.iter().enumerate() {
                let Some(text) = item.as_str() else {
                    return Err(bad_type(static_path));
                };
                tables
                    .values
                    .insert(format!("{path}.{index}"), intern(text));
            }
        }
        Shape::Numbers(len) => {
            let Some(items) = value.as_sequence() else {
                return Err(bad_type(static_path));
            };
            if items.len() != *len {
                return Err(bad_type(static_path));
            };
            for (index, item) in items.iter().enumerate() {
                let Some(number) = item.as_f64() else {
                    return Err(bad_type(static_path));
                };
                tables.numbers.insert(format!("{path}.{index}"), number);
            }
        }
        Shape::Optional => {
            if value.is_null() {
                return Ok(());
            }
            let Some(number) = value.as_f64() else {
                return Err(bad_type(static_path));
            };
            tables.numbers.insert(path.to_string(), number);
        }
        Shape::Map(entries) | Shape::MapOpt(entries) => {
            let optional = matches!(shape, Shape::MapOpt(_));
            let Some(mapping) = value.as_mapping() else {
                return Err(bad_type(static_path));
            };
            for (key, _) in mapping.iter() {
                let Some(name) = key.as_str() else {
                    return Err(bad_type(static_path));
                };
                if !entries.iter().any(|(field, _)| *field == name) {
                    return Err(Error::BadValue {
                        key: static_path,
                        why: Config::UnknownKey {
                            key: format!("{path}.{name}"),
                        },
                    });
                }
            }
            for &(field, sub_shape) in *entries {
                let Some(sub) = map_get(mapping, field) else {
                    if optional {
                        continue;
                    }
                    return Err(Error::BadValue {
                        key: static_path,
                        why: Config::MissingKey { key: static_path },
                    });
                };
                flatten(
                    &format!("{path}.{field}"),
                    static_path,
                    sub_shape,
                    sub,
                    tables,
                )?;
            }
        }
    }
    Ok(())
}

/// 装配期闸：每档槽数不得小于判定步数（[`JUDGE_STEPS`] = 4）。
///
/// 把它改小在**装配期**即 `Err`，不在回合内才炸（`04-世界推演.md:439`）。
fn gate_budget(snapshot: &Snapshot) -> Result<(), Error> {
    for &tier in Tier::ALL {
        let key = tier_path(tier);
        let slots = snapshot.integer(key)?;
        if slots < JUDGE_STEPS {
            return Err(Error::BadValue {
                key,
                why: Config::OutOfRange { key },
            });
        }
    }
    Ok(())
}

/// 判定链步序必须恰好是 [`Step::ALL`]：空、截断、重复、乱序一律拒。
fn require_canonical_steps(steps: &[Step]) -> Result<(), Error> {
    if steps != Step::ALL {
        return Err(Error::BadValue {
            key: "judge.steps",
            why: Config::OutOfRange { key: "judge.steps" },
        });
    }
    Ok(())
}

// —— 读取面 ——

impl Snapshot {
    /// 装配 / 恢复共用闸：八个 typed reader、完整 `judge.steps`、[`gate_budget`]。
    ///
    /// 任一段读不出来即 `Err`，不把缺段折成运行期兜底。
    pub fn validate(&self) -> Result<(), Error> {
        self.weather()?;
        self.economy()?;
        self.budget()?;
        self.schedule()?;
        self.judge()?;
        self.agents()?;
        self.consistency()?;
        self.limits()?;
        gate_budget(self)?;
        Ok(())
    }

    /// `weather` 段。
    pub fn weather(&self) -> Result<Weather, Error> {
        Ok(Weather {
            enabled: self.flag("weather.enabled")?,
            period: self.number("weather.period")?,
            speed: self.number("weather.speed")?,
            peak: self.number("weather.peak")?,
            indoor_factor: self.number("weather.indoor_factor")?,
            dose_rate: self.number("weather.dose_rate")?,
            dose_decay: self.number("weather.dose_decay")?,
            band_w: self.number("weather.band_w")?,
            tier_bounds: [
                self.number("weather.tier_bounds.0")?,
                self.number("weather.tier_bounds.1")?,
                self.number("weather.tier_bounds.2")?,
                self.number("weather.tier_bounds.3")?,
            ],
            canvas_cap: self.integer("weather.canvas_cap")?,
            forced_level: self.optional("weather.forced_level")?,
        })
    }

    /// `economy` 段。
    ///
    /// 依据同 [`Snapshot::weather`]（签名规格未定，实现期定夺）。
    pub fn economy(&self) -> Result<Economy, Error> {
        Ok(Economy {
            evidence_threshold: self.number("economy.evidence_threshold")?,
            attention_cost: self.number("economy.attention_cost")?,
            boost_per_round: self.number("economy.boost_per_round")?,
            boost_max_stock: self.number("economy.boost_max_stock")?,
            deposit_rate: self.number("economy.deposit_rate")?,
            loan_rate: self.number("economy.loan_rate")?,
            ledger_sources: self.texts("economy.ledger_sources")?,
            reputation_decay: self.number("economy.reputation_decay")?,
            reputation_min: self.number("economy.reputation_min")?,
            reputation_max: self.number("economy.reputation_max")?,
            pitch_reward: self.number("economy.pitch_reward")?,
            pitch_period_rounds: self.number("economy.pitch_period_rounds")?,
            pitch_vote_enabled: self.flag("economy.pitch_vote_enabled")?,
            steal_hostility_threshold: self.number("economy.steal_hostility_threshold")?,
            consume_per_agent: self.number("economy.consume_per_agent")?,
            upkeep_fee: self.number("economy.upkeep_fee")?,
            overdue_rep_penalty: self.number("economy.overdue_rep_penalty")?,
        })
    }

    /// `budget` 段。
    ///
    /// 依据同 [`Snapshot::weather`]（签名规格未定，实现期定夺）。
    pub fn budget(&self) -> Result<Budget, Error> {
        let mut tiers = BTreeMap::new();
        for &tier in Tier::ALL {
            let key = tier_path(tier);
            tiers.insert(tier, self.integer(key)?);
        }
        Ok(Budget {
            tiers,
            default_class: self.tier("budget.default_class")?,
        })
    }

    /// `schedule` 段。
    ///
    /// 依据同 [`Snapshot::weather`]（签名规格未定，实现期定夺）。
    pub fn schedule(&self) -> Result<Schedule, Error> {
        let mut per_class = BTreeMap::new();
        for &tier in Tier::ALL {
            let lookup = format!("schedule.component_order.per_class.{}", tier.as_str());
            per_class.insert(
                tier,
                self.texts_at(&lookup, "schedule.component_order.per_class")?,
            );
        }
        Ok(Schedule {
            component_order_default: self.texts("schedule.component_order.default")?,
            component_order_per_class: per_class,
            next_acting_mode: Arc::clone(self.text("schedule.next_acting.mode")?),
            llm_select_threshold: self.number("schedule.next_acting.llm_select_threshold")?,
        })
    }

    /// `judge` 段。
    ///
    /// 依据同 [`Snapshot::weather`]（签名规格未定，实现期定夺）。
    pub fn judge(&self) -> Result<Judge, Error> {
        let mut steps = Vec::new();
        for text in self.texts("judge.steps")? {
            let raw: &str = text.as_ref();
            let Ok(step) = Step::try_from(raw) else {
                return Err(Error::BadValue {
                    key: "judge.steps",
                    why: Config::UnknownKey {
                        key: raw.to_string(),
                    },
                });
            };
            steps.push(step);
        }
        require_canonical_steps(&steps)?;
        Ok(Judge {
            steps,
            votes_high_enabled: self.flag("judge.votes_high_enabled")?,
            votes_high: self.number("judge.votes_high")?,
            drive_delta_limit: self.number("judge.drive_delta_limit")?,
        })
    }

    /// `agents` 段。
    ///
    /// 依据同 [`Snapshot::weather`]（签名规格未定，实现期定夺）。
    pub fn agents(&self) -> Result<Agents, Error> {
        Ok(Agents {
            needs_baseline: BTreeMap::from([
                (
                    "libido_supply".to_string(),
                    self.number("agents.needs_baseline.libido_supply")?,
                ),
                (
                    "narcissistic_supply".to_string(),
                    self.number("agents.needs_baseline.narcissistic_supply")?,
                ),
                (
                    "safety".to_string(),
                    self.number("agents.needs_baseline.safety")?,
                ),
                (
                    "superego_pressure".to_string(),
                    self.number("agents.needs_baseline.superego_pressure")?,
                ),
            ]),
            decay_per_hour: BTreeMap::from([
                (
                    "libido_supply".to_string(),
                    self.number("agents.decay_per_hour.libido_supply")?,
                ),
                (
                    "narcissistic_supply".to_string(),
                    self.number("agents.decay_per_hour.narcissistic_supply")?,
                ),
                (
                    "safety".to_string(),
                    self.number("agents.decay_per_hour.safety")?,
                ),
                (
                    "superego_pressure".to_string(),
                    self.number("agents.decay_per_hour.superego_pressure")?,
                ),
            ]),
            threshold: BTreeMap::from([
                (
                    "libido_supply".to_string(),
                    self.number("agents.threshold.libido_supply")?,
                ),
                (
                    "narcissistic_supply".to_string(),
                    self.number("agents.threshold.narcissistic_supply")?,
                ),
                (
                    "safety".to_string(),
                    self.number("agents.threshold.safety")?,
                ),
                (
                    "superego_pressure".to_string(),
                    self.number("agents.threshold.superego_pressure")?,
                ),
            ]),
            goal_cap: self.number("agents.goal_cap")?,
            anxiety_max: self.number("agents.anxiety_max")?,
            aggression_max: self.number("agents.aggression_max")?,
            upkeep_safety_drop: self.number("agents.upkeep_safety_drop")?,
            upkeep_aggression_bump: self.number("agents.upkeep_aggression_bump")?,
        })
    }

    /// `consistency` 段。
    ///
    /// 依据同 [`Snapshot::weather`]（签名规格未定，实现期定夺）。
    pub fn consistency(&self) -> Result<Consistency, Error> {
        Ok(Consistency {
            conf: BTreeMap::from([
                (
                    "时间线".to_string(),
                    self.number("consistency.conf.时间线")?,
                ),
                ("事实".to_string(), self.number("consistency.conf.事实")?),
                (
                    "世界观".to_string(),
                    self.number("consistency.conf.世界观")?,
                ),
                ("人物".to_string(), self.number("consistency.conf.人物")?),
            ]),
            period_words: BTreeMap::from([
                (
                    "清晨".to_string(),
                    Period {
                        lo: self.integer("consistency.period_words.清晨.lo")?,
                        hi: self.integer("consistency.period_words.清晨.hi")?,
                    },
                ),
                (
                    "上午".to_string(),
                    Period {
                        lo: self.integer("consistency.period_words.上午.lo")?,
                        hi: self.integer("consistency.period_words.上午.hi")?,
                    },
                ),
                (
                    "中午".to_string(),
                    Period {
                        lo: self.integer("consistency.period_words.中午.lo")?,
                        hi: self.integer("consistency.period_words.中午.hi")?,
                    },
                ),
                (
                    "下午".to_string(),
                    Period {
                        lo: self.integer("consistency.period_words.下午.lo")?,
                        hi: self.integer("consistency.period_words.下午.hi")?,
                    },
                ),
                (
                    "傍晚".to_string(),
                    Period {
                        lo: self.integer("consistency.period_words.傍晚.lo")?,
                        hi: self.integer("consistency.period_words.傍晚.hi")?,
                    },
                ),
                (
                    "夜晚".to_string(),
                    Period {
                        lo: self.integer("consistency.period_words.夜晚.lo")?,
                        hi: self.integer("consistency.period_words.夜晚.hi")?,
                    },
                ),
                (
                    "深夜".to_string(),
                    Period {
                        lo: self.integer("consistency.period_words.深夜.lo")?,
                        hi: self.integer("consistency.period_words.深夜.hi")?,
                    },
                ),
            ]),
            digest_cap: self.number("consistency.digest_cap")?,
        })
    }

    /// `limits` 段。
    ///
    /// 依据同 [`Snapshot::weather`]（签名规格未定，实现期定夺）。
    pub fn limits(&self) -> Result<Limits, Error> {
        Ok(Limits {
            neighborhood_visits: self.integer("limits.neighborhood_visits")?,
            cascade_passes: self.integer("limits.cascade_passes")?,
        })
    }

    /// 读数值（静态键）。
    fn number(&self, key: &'static str) -> Result<f64, Error> {
        self.number_at(key, key)
    }

    /// 读数值（表键动态、错误面键静态）。
    fn number_at(&self, lookup: &str, key: &'static str) -> Result<f64, Error> {
        let Some(value) = self.numbers.get(lookup) else {
            if self.values.contains_key(lookup) || self.flags.contains_key(lookup) {
                return Err(bad_type(key));
            }
            return Err(missing(key));
        };
        Ok(*value)
    }

    /// 读整数值（数值表里的整数字段）。
    ///
    /// 转换走 `Display` + `parse`，不走 `as` 截断：`30.0` 读作 `30`，`30.5` 读作不合形。
    fn integer(&self, key: &'static str) -> Result<u64, Error> {
        let raw = self.number(key)?;
        let Ok(parsed) = raw.to_string().parse::<u64>() else {
            return Err(bad_type(key));
        };
        Ok(parsed)
    }

    /// 读布尔值（静态键）。
    fn flag(&self, key: &'static str) -> Result<bool, Error> {
        let Some(value) = self.flags.get(key) else {
            if self.values.contains_key(key) || self.numbers.contains_key(key) {
                return Err(bad_type(key));
            }
            return Err(missing(key));
        };
        Ok(*value)
    }

    /// 读字符串值（静态键）。
    fn text(&self, key: &'static str) -> Result<&Arc<str>, Error> {
        let Some(value) = self.values.get(key) else {
            if self.numbers.contains_key(key) || self.flags.contains_key(key) {
                return Err(bad_type(key));
            }
            return Err(missing(key));
        };
        Ok(value)
    }

    /// 读可选数值（`null` 不落表 ⇒ 读作 `None`）。
    fn optional(&self, key: &'static str) -> Result<Option<f64>, Error> {
        if !self.numbers.contains_key(key) {
            if self.values.contains_key(key) || self.flags.contains_key(key) {
                return Err(bad_type(key));
            }
            return Ok(None);
        }
        Ok(self.numbers.get(key).copied())
    }

    /// 读字符串序列（键带下标）。
    fn texts(&self, key: &'static str) -> Result<Vec<Arc<str>>, Error> {
        self.texts_at(key, key)
    }

    /// 读字符串序列（表键动态、错误面键静态）。
    fn texts_at(&self, lookup: &str, key: &'static str) -> Result<Vec<Arc<str>>, Error> {
        let prefix = format!("{lookup}.");
        let mut rows: Vec<(String, Arc<str>)> = Vec::new();
        for (name, value) in self.values.iter() {
            if !name.starts_with(prefix.as_str()) {
                continue;
            }
            rows.push((name.to_string(), Arc::clone(value)));
        }
        rows.sort_by_key(|(name, _)| index_of(name));
        let mut cursor = Cursor::new(rows);
        let mut out = Vec::new();
        while let Some((name, value)) = cursor.pull() {
            if index_of(&name) != out.len() {
                return Err(missing(key));
            }
            out.push(value);
        }
        Ok(out)
    }

    /// 读回合档名（静态键；表外档名即拒）。
    fn tier(&self, key: &'static str) -> Result<Tier, Error> {
        let text = self.text(key)?;
        let raw: &str = text.as_ref();
        match Tier::try_from(raw) {
            Ok(tier) => Ok(tier),
            Err(_) => Err(Error::BadValue {
                key,
                why: Config::UnknownKey {
                    key: raw.to_string(),
                },
            }),
        }
    }
}

// —— 内部小工具 ——

/// 段 → 段内键面表（**穷尽 `match`**：新增段而漏登记 ⇒ 编译期报错）。
///
/// E34 修法：旧实现用 `SECTION_KEYS.iter().find(..).unwrap_or(&[])`，查不中就回空切片，
/// 会让该段跳过全部键面校验与摊平（缺键检查与 `UnknownKey` 双双空转）；现改为穷尽匹配，
/// 漏登记不再可能运行期静默失效。
fn section_keys(section: Section) -> &'static [Field] {
    match section {
        Section::Weather => WEATHER_KEYS,
        Section::Economy => ECONOMY_KEYS,
        Section::Budget => BUDGET_KEYS,
        Section::Schedule => SCHEDULE_KEYS,
        Section::Judge => JUDGE_KEYS,
        Section::Agents => AGENTS_KEYS,
        Section::Consistency => CONSISTENCY_KEYS,
        Section::Limits => LIMITS_KEYS,
    }
}

/// 预算档 → 错误面静态键路径（**穷尽 `match`**：新增档而漏登记 ⇒ 编译期报错）。
///
/// E34 修法：旧实现用 `TIER_KEYS.iter().find(..).unwrap_or("budget.tiers")`，查不中就回
/// 泛键名，会让越界错误指错键；现改为穷尽匹配。
fn tier_path(tier: Tier) -> &'static str {
    match tier {
        Tier::Regular => "budget.tiers.regular.max_calls",
        Tier::Reaction => "budget.tiers.reaction.max_calls",
        Tier::Boost => "budget.tiers.boost.max_calls",
        Tier::Director => "budget.tiers.director.max_calls",
        Tier::Attendee => "budget.tiers.attendee.max_calls",
    }
}

/// 映射取键（线性找，不依赖 `Mapping` 的 `Index` 泛型）。
fn map_get<'a>(mapping: &'a yaml_serde::Mapping, key: &str) -> Option<&'a yaml_serde::Value> {
    mapping
        .iter()
        .find(|(name, _)| name.as_str() == Some(key))
        .map(|(_, value)| value)
}

/// 表键的下标后缀（`path.N` → `N`；无下标则 `usize::MAX`）。
fn index_of(name: &str) -> usize {
    let Some((_, tail)) = name.rsplit_once('.') else {
        return usize::MAX;
    };
    tail.parse::<usize>().unwrap_or(usize::MAX)
}

/// 缺键（静态键）。
fn missing(key: &'static str) -> Error {
    Error::BadValue {
        key,
        why: Config::MissingKey { key },
    }
}

/// 值形不合契约（静态键）。
fn bad_type(key: &'static str) -> Error {
    Error::BadValue {
        key,
        why: Config::BadType { key },
    }
}

/// 字符串驻留表：同名字符串在进程内共享同一 `Arc<str>`。
static INTERN: OnceLock<Mutex<HashMap<String, Arc<str>>>> = OnceLock::new();

/// 取驻留后的字符串。
fn intern(text: &str) -> Arc<str> {
    let table = INTERN.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = table
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(existing) = guard.get(text) {
        return Arc::clone(existing);
    }
    let shared: Arc<str> = Arc::from(text);
    guard.insert(text.to_string(), Arc::clone(&shared));
    shared
}
