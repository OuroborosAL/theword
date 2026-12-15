//! 导演投影层：零 LLM、零 IO、只读的事件流 → 章节窗口投影。
//!
//! 三条边界：
//!
//! 1. **零 LLM 零 IO 是编译约束**：本文件不引推理端口、不写 `async`、不碰 `Path` / `fs`；
//!    [`direct`] 的形参里没有 `Port` 泛型参、不持 IO 句柄。唯一的端口依赖是降级账接口
//!    `kernel_schema::port::Sink`（记账，不做 IO）。
//! 2. **导演不写事件日志**：只读投影，不新增 `Axis`、不改事件行。
//! 3. **显著度只用两个有生产者的量**：`salience_base(kind)`，`is_major` 为真时取
//!    `max(major_floor)`，结果 `clamp(0.0, 1.0)`；`cause_eid` 不进公式（§8.3 规则 3）。
//!
//! 两处口径登记（规格与代码现状的差异，均在下方逐项注明）：
//!
//! - `Axis` 的落点在 `kernel_schema::consts`（该 crate 的 `model.rs` 只 `use` 它、未再
//!   导出；规格写作 `kernel_schema::model::Axis`）——本文件直接取 `consts` 路径。
//! - 空事件要 `sink.degrade(Kind::DirectorNoEvents, ..)`（§8.3「空事件」/ §8.11），故
//!   [`direct`] 带 `sink: &mut dyn Sink` 形参（与 `worldmodel::adapt_baseline` 同处置）；
//!   本文件不再有「两参入口 + 内部空 `Sink` 消化」并存的写法。

use core::fmt::Write as _;
use std::collections::BTreeSet;

use kernel_schema::consts::{Axis, Domain, Model};
use kernel_schema::model::Digest;
use kernel_schema::port::{Ctx, Kind as PortKind, Sink};
use kernel_schema::tuning::FACES;
use serde::{Deserialize, Serialize};

// 闭集宏的展开点须在作用域内可解析这两个 derive 名（与 `kernel_schema::consts` 内各展开点一致）。
//
// 落盘串口径：只有 `Tag` 的中文词面是规格给定的既有契约（§8.3「闭集与常量」表）；`Why` /
// `Policy` / `Cast` 的落盘串规格未给，本文件取变体名的小写形式（与 `Axis` 落盘串同形）。
kernel_schema::wire_closed_set!(Why {
    Major => "major",
    Death => "death",
    Quota => "quota",
    Tail => "tail",
});

// `Tag` 的中文词面是既有契约（§8.3「闭集与常量」表）：落盘串由闭集宏的字面给出，
// 本文件不写第二份 `#[serde(rename)]` 表。
kernel_schema::wire_closed_set!(Tag {
    MainShot => "主镜",
    Narration => "旁白",
    Consequence => "后果",
    Discovery => "发现",
    Death => "死亡",
});

// 事件侧策略闭集：**只有** `First` / `Best`（§8.3「三策略接线」：每个 eid 至多入选一次，
// `Lru` 无义）。事件侧传 `Lru` 在类型层不可写出，故本枚举不设第三变体。
kernel_schema::wire_closed_set!(Policy {
    First => "first",
    Best => "best",
});

kernel_schema::wire_closed_set!(Cast {
    First => "first",
    Best => "best",
    Lru => "lru",
});

/// 导演层判据常量：`is_major` 行的显著度下限（唯一定义点；§1.6 与 §8.3 的表只按名引用）。
///
/// 导演层判据常量：窗口的最小回合跨度（唯一定义点）。
///
/// 导演层判据常量：窗口的最大回合跨度（唯一定义点）。
pub use kernel_schema::tuning::{MAJOR_FLOOR, MAX_TURNS, MIN_TURNS};

/// 显著度基值：穷尽 `match` 六个 `Axis` 变体，漏一个变体编译期即红。
///
/// 基值取自 §11.11.7 的签名块；单调链（§8.3 规则 3）由这组数直接成立：
/// `Death 1.00 > Remove 0.85 > MAJOR_FLOOR 0.80 > Finding 0.65 > Ledger 0.35 > Speech 0.25 > Act 0.20`。
#[must_use]
pub const fn salience_base(kind: Axis) -> f32 {
    match kind {
        Axis::Death => 1.00,
        Axis::Remove => 0.85,
        Axis::Finding => 0.65,
        Axis::Ledger => 0.35,
        Axis::Speech => 0.25,
        Axis::Act => 0.20,
    }
}

/// 导演配置：三个数值字段的默认值取同名 `const`，`const` 是这三个数的唯一定义处。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Config {
    /// 事件侧策略（入选 / 强调时使用）。
    pub policy: Policy,
    /// 角色侧策略（镜头人物轮转时使用）。
    pub cast_policy: Cast,
    /// `is_major` 行的显著度下限；缺省 [`MAJOR_FLOOR`]。
    pub major_floor: f32,
    /// 窗口的最大回合跨度；缺省 [`MAX_TURNS`]。
    pub max_turns: u8,
    /// 窗口的最小回合跨度（短尾合并判据）；缺省 [`MIN_TURNS`]。
    pub min_turns: u8,
}

impl Config {
    /// 默认值取同名 `const`：字段初值不再另写字面，同一组数只有一个定义处。
    #[must_use]
    pub fn with_defaults(policy: Policy, cast_policy: Cast) -> Self {
        Self {
            policy,
            cast_policy,
            major_floor: MAJOR_FLOOR,
            max_turns: MAX_TURNS,
            min_turns: MIN_TURNS,
        }
    }
}

/// 角色条目：`emphasis_cast` / `aggregate_cast` 的产出类型。
///
/// 与 [`Beat`] 的事件行区分——字段自持，不复用 `Beat`（§11.11.6 唯一定义点在本模块）。
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// 角色名。
    pub who: String,
    /// 该角色在本窗口的显著度（取其在窗口内的最大值）。
    pub salience: f32,
}

/// 导演事件行（13 字段，§8.3「`Beat` 的 13 字段」）。
///
/// `r#where` 是 raw identifier：字段名 `where` 是 Rust 关键字，用 raw identifier 保住原字段名。
#[derive(Clone, Debug, PartialEq)]
pub struct Beat {
    /// 事件号（与 `Edge.src` / `Edge.dst` 同一 id 空间）。
    pub eid: i64,
    /// 事件种类闭集（六变体）。
    pub kind: Axis,
    /// 显著度。**本字段是投影的输出槽**：`direct` 按 §8.3 规则 3 的公式回填。
    pub salience: f32,
    /// 同回合内的次序（排序键 `(turn, rank, eid)` 的第二项，§8.3 章节断点判据第 1 条）。
    pub rank: u32,
    /// 事件主体。
    pub who: String,
    /// 发生地。
    pub r#where: String,
    /// 回合号。
    pub turn: u32,
    /// 钟点（`f64`，与 `narrative_core::adapter_worldsim::View` 的 `hour` 同宽）。
    pub hour: Option<f64>,
    /// 事件文本。
    pub text: String,
    /// 因果来源事件号。**不进显著度公式**（§8.3 规则 3）。
    pub cause_eid: Option<i64>,
    /// 是否重大事件。派生源在上游（§8.3 规则 4），导演层只读不造。
    pub is_major: bool,
    /// 是否死亡行。
    pub death: bool,
    /// 导演标签。**本字段是投影的输出槽**：`direct` 按「强调优先、其余按 kind」回填。
    pub tag: Tag,
}

/// 章节窗口（9 字段，§8.3「`Window` 的 9 字段」）。
#[derive(Clone, Debug, PartialEq)]
pub struct Window {
    /// 章号（本 `Cut` 内从 1 起）。
    pub no: u32,
    /// 起始回合。
    pub start_turn: u32,
    /// 结束回合（含）。
    pub end_turn: u32,
    /// 收束理由（`Death` > `Major` > `Quota` > `Tail`）。
    pub end_reason: Why,
    /// 本窗事件（已按 `(turn, rank, eid)` 排序并回填 `salience` / `tag`）。
    pub events: Vec<Beat>,
    /// 镜头人物（`aggregate_cast` 的产出名次，按 `cast_policy` 轮转取至多 3 名）。
    pub cast: Vec<String>,
    /// 强调人物（`emphasis_cast` 的产出，至多 3 条）。
    pub cast_emphasis: Vec<Entry>,
    /// 本窗显著度最大值。
    pub salience_max: f32,
    /// 本窗张力。待定口径：规格未给公式，本处取本窗显著度均值并 `clamp(0.0, 1.0)`。
    pub tension: f32,
}

/// 导演切分产物。
#[derive(Clone, Debug, PartialEq)]
pub struct Cut {
    /// 章节窗口序列（区间严格不重叠、按回合升序）。
    pub windows: Vec<Window>,
    /// 本次投影所用的事件侧策略。
    pub policy: Policy,
    /// 同输入的指纹：同一批事件两次 `direct` 的 `digest` 逐字相等（§8.3「确定性」）。
    pub digest: Digest,
}

/// 判定结果的叙事侧只读投影。
///
/// 本 crate 禁用 `world_mech`，故此处**不是** `world_mech::judge::Verdict`，而是叙事侧自持的
/// 最小投影类型，字段只含 `derive_is_major` 直接消费的两个量（§11.11.6）。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// 判「败」。
    Defeat,
    /// 维持（未判败）。
    Hold,
}

/// 判定结果的叙事侧只读投影（字段面见 [`Kind`] 的说明）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Verdict {
    /// 判定结论。
    pub kind: Kind,
    /// 是否越过超我约束。
    pub superego_violation: bool,
}

/// 回合判定态（叙事侧投影；两变体）。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Voted {
    /// 判定可用。
    Ok,
    /// 判定缺席——`is_major` 不得冒充（§8.3 规则 4）。
    NoJudgement,
}

/// 导演层的唯一错误面。
///
/// 契约表 `01-契约与错误面.md:188` 只登记一个变体：`BadCfg { field, got }`。导演层零 LLM
/// 零 IO，空事件走兜底成文并 `degrade`，**不是**失败面，故本枚举不得再长变体。
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// 配置不成形：字段值与合法域不符。
    #[error("bad director config: {field}={got}")]
    BadCfg {
        /// 不成形的字段名。
        field: &'static str,
        /// 该字段的实际取值（文本形态）。
        got: String,
    },
}

/// 一个待物化的窗口区间（私有中间态，不是公开面）。
#[derive(Clone, Copy, Debug)]
struct Bounds {
    /// 事件下标（含）。
    start: usize,
    /// 事件下标（含）。
    end: usize,
    /// 已计入的回合数。
    turns: usize,
    /// 收束理由。
    reason: Why,
}

/// 导演投影：零 LLM、零 IO、只读。`Result` + 降级账本。
///
/// 形参里没有 `Path` / `async` / `Port` 泛型参，也不持 IO 句柄；`sink` 是唯一的形参扩展，
/// 只做记账、不做 IO——本函数仍是纯投影（§8.3 / §8.11）。
///
/// 依据 §8.3「空事件」：零事件 ⇒ `Cut { windows: vec![], .. }` 并
/// `sink.degrade(Kind::DirectorNoEvents, ..)`，**走降级不走 `Err`**。账记在调用方给的
/// `sink` 上，本模块不留空实现吸收（`_plan/error-types.md` E34 第 2 条）。
///
/// # Errors
///
/// [`Error::BadCfg`]：`major_floor` 不是 `0.0..=1.0` 内的有限数，或
/// `max_turns` / `min_turns` 为 0，或 `min_turns > max_turns`。
pub fn direct(events: &[Beat], cfg: &Config, sink: &mut dyn Sink) -> Result<Cut, Error> {
    validate(cfg)?;

    let mut sorted: Vec<&Beat> = events.iter().collect();
    sorted.sort_by_key(|beat| (beat.turn, beat.rank, beat.eid));

    let digest = fingerprint(&sorted, cfg);
    if sorted.is_empty() {
        // 降级出口，不是失败面（§8.11：这十一个 kind 全部是「降级仍可返回」）。
        sink.degrade(
            PortKind::DirectorNoEvents,
            degrade_ctx(),
            "director got zero events",
        );
        return Ok(Cut {
            windows: Vec::new(),
            policy: cfg.policy,
            digest,
        });
    }

    let groups = groups(&sorted);
    let layout = plan(&sorted, &groups, cfg);
    let windows = materialize(&sorted, &layout, cfg);

    Ok(Cut {
        windows,
        policy: cfg.policy,
        digest,
    })
}

/// 强调角色：入选者按显著度取前 3，`tag = Tag::MainShot`（标签由 [`direct`] 回填到事件行）。
///
/// 选取口径：按 `(salience 降序, turn 升序, eid 升序)` 稳定取前 3 个**不重名的角色**。
/// `policy` 的语义：`Best` 按显著度（默认口径）；`First` 按时序取前 3（`(turn, eid)` 升序）。
/// 事件侧只有这两个变体，`Lru` 在类型层不可写出（§8.3「三策略接线」）。
#[must_use]
pub fn emphasis_cast(selected: &[Beat], policy: Policy) -> Vec<Entry> {
    let mut ordered: Vec<&Beat> = selected.iter().collect();
    match policy {
        Policy::Best => ordered.sort_by(|a, b| {
            b.salience
                .total_cmp(&a.salience)
                .then(a.turn.cmp(&b.turn))
                .then(a.eid.cmp(&b.eid))
        }),
        Policy::First => ordered.sort_by_key(|beat| (beat.turn, beat.eid)),
    }

    let mut out: Vec<Entry> = Vec::with_capacity(FACES);
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    for beat in ordered {
        if out.len() >= FACES {
            break;
        }
        if !seen.insert(beat.who.as_str()) {
            continue;
        }
        out.push(Entry {
            who: beat.who.clone(),
            salience: beat.salience,
        });
    }
    out
}

/// `is_major` 的派生源：`Voted::NoJudgement` ⇒ `false`；
/// `Voted::Ok` ⇒ `verdict.is_some_and(|v| v.kind == Kind::Defeat || v.superego_violation)`。
///
/// 判定缺席时 `is_major` 不得冒充（§8.3 规则 4）——这条派生链是 `is_major` 唯一的生产者。
#[must_use]
pub fn derive_is_major(verdict: Option<&Verdict>, judge_state: Voted) -> bool {
    match judge_state {
        Voted::NoJudgement => false,
        Voted::Ok => verdict.is_some_and(|v| v.kind == Kind::Defeat || v.superego_violation),
    }
}

/// 镜头人物轮转：取「名字 → 最大显著度」的映射，按 `policy` 反复选取取至多 3 名。
///
/// `Best` 每轮取显著度最高者；`First` 每轮取首次出现最早者；`Lru` 每轮取**最后一次出现
/// 最早**者（最久未被镜头带到的人优先）。三者都在每轮选中后把该名从候选集移除，故是
/// 「反复选取」而不是一次性排序。同分按名字升序打破并列，结果确定。
#[must_use]
pub fn aggregate_cast(events: &[Beat], policy: Cast) -> Vec<Entry> {
    let mut rows: Vec<Row> = Vec::new();
    for beat in events {
        let at = (beat.turn, beat.eid);
        match rows.iter_mut().find(|row| row.who == beat.who) {
            Some(row) => {
                row.salience = row.salience.max(beat.salience);
                row.first = row.first.min(at);
                row.last = row.last.max(at);
            }
            None => rows.push(Row {
                who: beat.who.clone(),
                salience: beat.salience,
                first: at,
                last: at,
            }),
        }
    }

    let mut out: Vec<Entry> = Vec::with_capacity(FACES);
    while out.len() < FACES && !rows.is_empty() {
        let pick = match policy {
            Cast::Best => (0..rows.len())
                .min_by(|&a, &b| {
                    rows[b]
                        .salience
                        .total_cmp(&rows[a].salience)
                        .then(rows[a].who.cmp(&rows[b].who))
                })
                .unwrap_or(0),
            Cast::First => (0..rows.len())
                .min_by(|&a, &b| {
                    rows[a]
                        .first
                        .cmp(&rows[b].first)
                        .then(rows[a].who.cmp(&rows[b].who))
                })
                .unwrap_or(0),
            Cast::Lru => (0..rows.len())
                .min_by(|&a, &b| {
                    rows[a]
                        .last
                        .cmp(&rows[b].last)
                        .then(rows[a].who.cmp(&rows[b].who))
                })
                .unwrap_or(0),
        };
        let row = rows.remove(pick);
        out.push(Entry {
            who: row.who,
            salience: row.salience,
        });
    }
    out
}

/// 镜头人物的一行聚合（私有中间态）：名字、最大显著度、首次与最后一次出现的时序键。
#[derive(Clone, Debug)]
struct Row {
    /// 角色名。
    who: String,
    /// 该名在窗口内的最大显著度。
    salience: f32,
    /// 首次出现的时序键 `(turn, eid)`。
    first: (u32, i64),
    /// 最后一次出现的时序键 `(turn, eid)`。
    last: (u32, i64),
}

/// 配置校验：`BadCfg` 的唯一生产者。
fn validate(cfg: &Config) -> Result<(), Error> {
    if !cfg.major_floor.is_finite() || !(0.0..=1.0).contains(&cfg.major_floor) {
        let mut got = String::new();
        let _ = write!(got, "{:.6}", cfg.major_floor);
        return Err(Error::BadCfg {
            field: "major_floor",
            got,
        });
    }
    if cfg.max_turns == 0 {
        return Err(Error::BadCfg {
            field: "max_turns",
            got: "0".to_string(),
        });
    }
    if cfg.min_turns == 0 {
        return Err(Error::BadCfg {
            field: "min_turns",
            got: "0".to_string(),
        });
    }
    if cfg.min_turns > cfg.max_turns {
        let mut got = String::new();
        let _ = write!(got, "{}>{}", cfg.min_turns, cfg.max_turns);
        return Err(Error::BadCfg {
            field: "min_turns",
            got,
        });
    }
    Ok(())
}

/// 显著度公式（§8.3 规则 3，逐字）：`salience_base(kind)`，`is_major` 为真时取
/// `max(major_floor)`，结果 `clamp(0.0, 1.0)`。`cause_eid` 与依赖不进公式。
///
/// 只有这两个量参与计算——死亡行的显著度由 `Axis::Death` 的基值（1.00）给出，
/// 不另开一条分支。
fn salience_of(beat: &Beat, major_floor: f32) -> f32 {
    let base = salience_base(beat.kind);
    let value = if beat.is_major {
        base.max(major_floor)
    } else {
        base
    };
    value.clamp(0.0, 1.0)
}

/// 非强调行的标签映射（§8.3「强调」段末：其余按 kind 给 `Narration` / `Consequence` /
/// `Discovery` / `Death`）。
fn tag_of(beat: &Beat) -> Tag {
    if beat.death || beat.kind == Axis::Death {
        Tag::Death
    } else if beat.kind == Axis::Finding {
        Tag::Discovery
    } else if beat.is_major {
        Tag::Consequence
    } else {
        Tag::Narration
    }
}

/// 回合分组：把已排序的事件切成连续的回合段（每段 `(首下标, 末下标)`，含）。
///
/// 相邻判定一律走 `<[T]>::array_windows::<2>()`，不写下标 `i + 1`。
fn groups(sorted: &[&Beat]) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    let mut start = 0usize;
    for (idx, pair) in sorted.array_windows::<2>().enumerate() {
        if pair[0].turn != pair[1].turn {
            out.push((start, idx));
            start = idx + 1;
        }
    }
    if !sorted.is_empty() {
        out.push((start, sorted.len() - 1));
    }
    out
}

/// 回合分组 → 窗口区间计划（含短尾合并）。
///
/// 收束口径（§8.3「章节断点判据」1–5 条）：
///
/// - 只在**回合边界**收束，同一回合的事件永不分落两窗（第 3 条）；
/// - `pending` 在窗内累加，取强度序 `Death > Major` 的最大者（第 2、5 条）；命中 `Death`
///   后本窗立即在边界收束，`Major` 不再压过它；
/// - 跨度 ≥ `max_turns` 收束为 `Quota`，事件流末尾收束为 `Tail`（第 4 条）；`Major` 只标记
///   理由、不单独提前收束——这样「同窗的 `Death` 覆盖 `Major`」才可能发生（§11.11.7 验收
///   第 3 条）；`Finding` 不作断点信号（第 5 条：它只贡献显著度）。
fn plan(sorted: &[&Beat], groups: &[(usize, usize)], cfg: &Config) -> Vec<Bounds> {
    let max_turns = usize::from(cfg.max_turns);
    let min_turns = usize::from(cfg.min_turns);
    let mut out: Vec<Bounds> = Vec::new();
    let mut first = 0usize;
    // 本窗已记下的最强断点信号（只可能是 `Death` 或 `Major`）。
    let mut pending: Option<Why> = None;

    for (last, &(from, to)) in groups.iter().enumerate() {
        for beat in &sorted[from..=to] {
            if beat.death || beat.kind == Axis::Death {
                pending = Some(Why::Death);
            } else if beat.is_major && pending != Some(Why::Death) {
                pending = Some(Why::Major);
            }
        }

        let turns = last - first + 1;
        let is_last_group = last + 1 >= groups.len();
        let cutoff = pending == Some(Why::Death) || turns >= max_turns || is_last_group;
        if !cutoff {
            continue;
        }

        let reason = match (pending, is_last_group) {
            (Some(why), _) => why,
            (None, true) => Why::Tail,
            (None, false) => Why::Quota,
        };
        out.push(Bounds {
            start: groups[first].0,
            end: groups[last].1,
            turns,
            reason,
        });
        first = last + 1;
        pending = None;
    }

    merge_short_tail(&mut out, min_turns);
    out
}

/// 短尾合并（§8.3 断点判据第 4 条）：末窗回合跨度 < `min_turns` 且**前一窗**收束理由不是
/// `Death` / `Major` 时，把末窗并进前一窗。
///
/// 合并后的理由取强度序的最大者（`Death > Major > Quota > Tail`）：末窗自带 `Death` /
/// `Major` 时保留它，否则合并窗确实收在事件流末尾，记 `Tail`。
fn merge_short_tail(plan: &mut Vec<Bounds>, min_turns: usize) {
    if plan.len() < 2 {
        return;
    }
    let last = plan.len() - 1;
    let tail = plan[last];
    let before = plan[last - 1];
    if tail.turns >= min_turns || matches!(before.reason, Why::Death | Why::Major) {
        return;
    }
    let reason = match tail.reason {
        Why::Death | Why::Major => tail.reason,
        Why::Quota | Why::Tail => Why::Tail,
    };
    let merged = Bounds {
        start: before.start,
        end: tail.end,
        turns: before.turns + tail.turns,
        reason,
    };
    plan.truncate(last - 1);
    plan.push(merged);
}

/// 区间计划 → 窗口序列（回填显著度、标签、镜头人物与统计量）。
fn materialize(sorted: &[&Beat], plan: &[Bounds], cfg: &Config) -> Vec<Window> {
    let mut windows: Vec<Window> = Vec::with_capacity(plan.len());
    for (idx, bounds) in plan.iter().enumerate() {
        let mut beats: Vec<Beat> = sorted[bounds.start..=bounds.end]
            .iter()
            .map(|beat| Beat::clone(*beat))
            .collect();

        for beat in &mut beats {
            beat.salience = salience_of(beat, cfg.major_floor);
        }

        let emphasis = emphasis_cast(&beats, cfg.policy);
        let highlighted: BTreeSet<&str> = emphasis.iter().map(|entry| entry.who.as_str()).collect();
        for beat in &mut beats {
            beat.tag = if highlighted.contains(beat.who.as_str()) {
                Tag::MainShot
            } else {
                tag_of(beat)
            };
        }

        let cast: Vec<String> = aggregate_cast(&beats, cfg.cast_policy)
            .into_iter()
            .map(|entry| entry.who)
            .collect();

        let mut salience_max = 0.0_f32;
        let mut total = 0.0_f32;
        for beat in &beats {
            salience_max = salience_max.max(beat.salience);
            total += beat.salience;
        }
        let count = beats.len();
        // 窗口非空：`plan` 的每个区间都由至少一个回合段组成。
        let tension = if count == 0 {
            0.0
        } else {
            let mean = total / count_of(count);
            mean.clamp(0.0, 1.0)
        };

        let start_turn = beats.first().map_or(0, |beat| beat.turn);
        let end_turn = beats.last().map_or(start_turn, |beat| beat.turn);
        windows.push(Window {
            no: u32::try_from(idx + 1).unwrap_or(u32::MAX),
            start_turn,
            end_turn,
            end_reason: bounds.reason,
            events: beats,
            cast,
            cast_emphasis: emphasis,
            salience_max,
            tension,
        });
    }
    windows
}

/// `usize` → `f32` 的转换（窗口事件数远小于 `u16::MAX`；口径集中在此处，避免在公式里散写
/// `as`）。
fn count_of(n: usize) -> f32 {
    let wide = u16::try_from(n).unwrap_or(u16::MAX);
    f32::from(wide)
}

/// 同输入指纹：排序后的事件行 + 参数，格式固定，故两次调用逐字相等。
fn fingerprint(sorted: &[&Beat], cfg: &Config) -> Digest {
    let mut text = String::with_capacity(64 + sorted.len() * 96);
    let _ = writeln!(
        text,
        "cfg|{p}|{c}|{f:.6}|{max}|{min}",
        p = cfg.policy.as_str(),
        c = cfg.cast_policy.as_str(),
        f = cfg.major_floor,
        max = cfg.max_turns,
        min = cfg.min_turns,
    );
    for beat in sorted {
        let _ = writeln!(
            text,
            "{eid}|{kind}|{turn}|{rank}|{major}|{death}|{sal:.6}|{who}|{place}|{body}",
            eid = beat.eid,
            kind = beat.kind.as_str(),
            turn = beat.turn,
            rank = beat.rank,
            major = beat.is_major,
            death = beat.death,
            sal = salience_of(beat, cfg.major_floor),
            who = beat.who.as_str(),
            place = beat.r#where.as_str(),
            body = beat.text.as_str(),
        );
    }
    Digest::of_text(&text)
}

/// 降级记账的上下文：导演层没有自己的推理位点，复用最接近的叙事位点 `narrator.chapter`。
fn degrade_ctx() -> Ctx<'static> {
    Ctx {
        kind: Model::NarratorChapter,
        domain: Domain::Storygen,
        run_dir: None,
    }
}
