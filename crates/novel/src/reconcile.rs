//! 现实原则对账（`novel::reconcile`）：逐句来源锚 + 幻觉率。
//!
//! 三条口径：

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use kernel_schema::consts::{Domain, Model};
use kernel_schema::model::Event;
use kernel_schema::port::{Ctx, Kind, Sink};
// 本模块只 `use`，不得就地定义。定义点与文档正文见 `kernel_schema::tuning`。
use kernel_schema::tuning::{MIN_ANCHOR, NOVEL_RECONCILE_FACTOR, NOVEL_RECONCILE_SPAN};
use narrative_primitives::models::Digest;
use narrative_primitives::textnorm::anchor_span;
use serde::{Deserialize, Serialize};

/// 逐句来源锚：来源事件号 + 候选句上的字节区间。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Anchor {
    /// 来源事件号（候选句声明的 `eid`，且该 `eid` 必在事件集内）。
    pub eid: i64,
    /// 候选句上命中的字节区间。
    pub range: Range<usize>,
}

/// 对账报告。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Report {
    /// 覆盖率 = 被任一候选句锚到的事件数 / 事件总数。
    pub coverage: f32,
    /// 幻觉率 = 无锚候选句数 / 候选句总数（`n_candidates == 0` 时为 `0.0`）。
    pub hallucination_ratio: f32,
    /// 得分 = `coverage - 0.5 * hallucination_ratio`。
    pub score: f32,
    /// 逐句来源锚（每条形如「该候选句锚到该事件的这个字节区间」）。
    pub anchors: Vec<Anchor>,
    /// 未被任何候选句锚到的事件摘要。
    #[serde(with = "digest_wire")]
    pub missing: Vec<Digest>,
    /// 参与判定的候选句总数（带 `eid` 的候选句数）。
    pub n_candidates: u32,
    /// 豁免候选句数（缺 `eid` 前缀，无从对账）。
    pub n_exempt: u32,
}

/// 现实原则对账的错误面。
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// 候选句声明的 `eid` 不在事件集内（防「凭空引用未发生的事件」）。
    #[error("candidate references unknown eid: {eid}")]
    UnknownEid {
        /// 事件集里不存在的候选句 `eid`。
        eid: i64,
    },
    /// 事件集为空：没有事实基准，对账无从谈起（fail-closed，不返回「全绿」）。
    #[error("event set is empty")]
    EmptyEvents,
}

/// [`Report::missing`] 的过桥件：`Vec<narrative_primitives::models::Digest>` ↔ 同形 serde 记录表。
///
/// 落盘面就是字段面本身（`eid` + `digest`），指纹串由 L1 的
/// `kernel_schema::model::Digest`（`#[serde(try_from = "String", into = "String")]`）承担，
/// 本模块不另立第二份指纹字面。
mod digest_wire {
    use narrative_primitives::models::Digest;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    /// 与 [`Digest`] 同形的 serde 记录（只有这一处桥接，字段不多不少）。
    #[derive(Serialize, Deserialize)]
    struct Wire {
        /// 事件号。
        eid: i64,
        /// 内容指纹（L1 唯一处）。
        digest: kernel_schema::model::Digest,
    }

    /// 写出为记录表。
    pub(super) fn serialize<S: Serializer>(rows: &[Digest], out: S) -> Result<S::Ok, S::Error> {
        let wire: Vec<Wire> = rows
            .iter()
            .map(|row| Wire {
                eid: row.eid,
                digest: row.digest,
            })
            .collect();
        wire.serialize(out)
    }

    /// 读回为 [`Digest`] 表。
    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        input: D,
    ) -> Result<Vec<Digest>, D::Error> {
        let wire = Vec::<Wire>::deserialize(input)?;
        Ok(wire
            .into_iter()
            .map(|row| Digest {
                eid: row.eid,
                digest: row.digest,
            })
            .collect())
    }
}

/// 候选句的 `eid` 与句文本之间的分隔符（见模块文档的待定口径）。
const SEP: char = '\t';

/// 词法上限：`usize` → `u32` 的换算（溢出取上界，不 `as` 截断）。
fn count(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

/// 比值：`den == 0` 时按 `0.0`（空域不产生除零、也不产生 NaN）。
fn ratio(num: u32, den: u32) -> f32 {
    if den == 0 {
        0.0
    } else {
        widen(num) / widen(den)
    }
}

/// 计数 → `f32` 的唯一换算（**不经 `as`**：总纲 §9.1）。
///
/// `f32` 只实现 `From<u8>` / `From<u16>`，没有 `From<u32>`（实测 `rustc 1.99.1` 报
/// `the trait bound f32: From<u32> is not satisfied`），故按半字两段拼接
/// （`n = hi × 65536 + lo`）再加宽——与 `crate::prose_signals` 的同一处置同源，
/// 既不截断也不用 `as` 收窄。
fn widen(n: u32) -> f32 {
    let hi = u16::try_from(n / NOVEL_RECONCILE_SPAN).unwrap_or(u16::MAX);
    let lo = u16::try_from(n % NOVEL_RECONCILE_SPAN).unwrap_or(u16::MAX);
    f32::from(hi) * NOVEL_RECONCILE_FACTOR + f32::from(lo)
}

/// 把算术 / 偏移推出的字节下标夹回 UTF-8 字符边界（起点 `str::floor_char_boundary` 向下、
/// 终点 `str::ceil_char_boundary` 向上；禁手写回退循环：`08-能力-底座与叙事侧.md:1777`、
/// `RUST-FEATURES`）。
fn clamp(text: &str, span: Range<usize>) -> Range<usize> {
    let start = text.floor_char_boundary(span.start.min(text.len()));
    let end = text.ceil_char_boundary(span.end.min(text.len()));
    start.min(end)..end
}

/// 拆分候选句：`"<eid>\t<句文本>"` → `(eid, 句文本)`；无分隔符或 `eid` 非十进制即 `None`。
fn split_candidate(raw: &str) -> Option<(i64, &str)> {
    let (head, tail) = raw.split_once(SEP)?;
    let eid: i64 = head.trim().parse().ok()?;
    Some((eid, tail))
}

/// 现实原则对账：逐句来源锚 + 覆盖率 + 幻觉率 + 得分。
///
/// 每次调用都向 `sink` 记一笔「判官缺席」降级：LLM 判官臂在签名里不存在（模块文档第 3 条），
/// 确定性臂是唯一实现，其存在本身要出声。
///
/// # Errors
///
/// [`Error::EmptyEvents`]（事件集为空）与 [`Error::UnknownEid`]（候选句引用了
/// 事件集里没有的 `eid`）。
pub fn reconcile(
    candidates: &[String],
    events: &[Event],
    sink: &mut dyn Sink,
) -> Result<Report, Error> {
    if events.is_empty() {
        return Err(Error::EmptyEvents);
    }
    let ctx = Ctx {
        kind: Model::ReconcileJudge,
        domain: Domain::Storygen,
        run_dir: None,
    };
    sink.degrade(
        Kind::NarratorChannelAbsent,
        ctx,
        "对账判官缺席：走确定性降级臂（anchor_span 单源定位）",
    );

    let mut by_eid: BTreeMap<i64, &Event> = BTreeMap::new();
    for event in events {
        by_eid.insert(event.eid, event);
    }

    let mut anchors: Vec<Anchor> = Vec::new();
    let mut n_candidates: u32 = 0;
    let mut n_exempt: u32 = 0;
    let mut n_unanchored: u32 = 0;

    for raw in candidates {
        let Some((eid, sentence)) = split_candidate(raw) else {
            n_exempt = n_exempt.saturating_add(1);
            sink.degrade(
                Kind::AdapterMissingKey,
                ctx,
                "候选句缺 eid 前缀：无从对账，计入豁免",
            );
            continue;
        };
        let Some(event) = by_eid.get(&eid) else {
            return Err(Error::UnknownEid { eid });
        };
        n_candidates = n_candidates.saturating_add(1);
        let Some(span) = anchor_span(sentence, &event.text, MIN_ANCHOR) else {
            n_unanchored = n_unanchored.saturating_add(1);
            continue;
        };
        anchors.push(Anchor {
            eid,
            range: clamp(sentence, span),
        });
    }

    let mut covered: BTreeSet<i64> = BTreeSet::new();
    for anchor in &anchors {
        covered.insert(anchor.eid);
    }

    let mut missing: Vec<Digest> = Vec::new();
    for event in events {
        if !covered.contains(&event.eid) {
            missing.push(Digest {
                eid: event.eid,
                digest: kernel_schema::model::Digest::of_text(&event.text),
            });
        }
    }

    let coverage = ratio(count(covered.len()), count(events.len()));
    let hallucination_ratio = ratio(n_unanchored, n_candidates);
    let score = coverage - 0.5 * hallucination_ratio;

    Ok(Report {
        coverage,
        hallucination_ratio,
        score,
        anchors,
        missing,
        n_candidates,
        n_exempt,
    })
}
