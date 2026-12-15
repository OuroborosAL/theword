//! 去 AI 味规则信号（零词表公式闸）：四路纯公式信号 + 一个综合输出名。
//!
//! 五条硬口径：
//!
//! 本模块是纯计算：零 IO、零 `async`、零 `Path`、零模块级 `static`（只读数据一律 `const`）；
//! 计数换算只经 `amount` 一个位点，不做浮点收窄、不用 `as` 截断。

use std::collections::HashMap;

// 本模块只 `use`，不得就地定义。定义点与文档正文见 `kernel_schema::tuning`。
use kernel_schema::tuning::{
    BURSTINESS_MIN_SENTS, NGRAM, NGRAM_MAX_REPORTED, NGRAM_MIN_COUNT, NOVEL_PROSE_SIGNALS_FACTOR,
    NOVEL_PROSE_SIGNALS_PARA_MIN, NOVEL_PROSE_SIGNALS_PER_K, NOVEL_PROSE_SIGNALS_SENT_MIN,
    NOVEL_PROSE_SIGNALS_SPAN, REPEAT_CAP, REPEAT_PER_ITEM, SEVERITY_CAP, WIDTH_FLOOR,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// 输出键面闭集：键数随信号集收紧，逐条为下五项。
///
/// 前四项是四路纯公式信号，第五项 `ai_taste_risk` 是 [`analyze`] 的综合输出名
/// （`05-涌现叙事与小说构造.md:442`）。
pub const PROSE_SIGNAL_KEYS: [&str; 5] = [
    "burstiness_cv",
    "repeated_ngrams",
    "dialogue_ratio",
    "punct_tic_rate",
    "ai_taste_risk",
];

/// 四路纯公式信号 + 一个综合输出名。不可判的项是 `None`，
/// 不返回 NaN 或哨兵值——不可判与「判为 0」不同义
/// （`05-涌现叙事与小说构造.md:442`）。
///
/// serde 派生的理由：验收汇总面的 `Report.prose` 直接收本类型（`novel.md:963`），
/// 故它须可 `Serialize` / `Deserialize`；`#[serde(default)]` 让只写部分键的报文按
/// 「不可判」解出，而不是整份拒绝。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Signals {
    /// 句长变异系数（CV = 标准差 / 均值）：人类文本节奏起伏大，AI 偏均匀。
    ///
    /// 句长样本少于 `BURSTINESS_MIN_SENTS` 句时**不可判**（`None`），不罚分
    /// （参照实现 `storygen/prose_signals.py:44-52`）。
    pub burstiness_cv: Option<f32>,
    /// 复读 n-gram 的**种数**（同一种 8-gram 出现 ≥2 次才算复读，最多计 5 种）。
    ///
    /// 口径取参照实现 `storygen/prose_signals.py:78-86`（`min_count=2`、`most_common(8)`
    /// 过滤后取前 5）；净文本不足 `2 × 8` 字时不可判（`None`）。
    pub repeated_ngrams: Option<f32>,
    /// 对话占比 = 以「`「`」或「`“`」起头的段数 / 段总数。
    ///
    /// 段 = 去首尾空白后 ≥2 字的行（`storygen/stylechain.py:59-60` 的口径）；
    /// 无段可数时不可判（`None`）。
    pub dialogue_ratio: Option<f32>,
    /// 节奏标点频率（`punct_tic_rate`）= 省略号 `……` 与破折号 `——` 的合计千字频率。
    ///
    /// 只数这两种**可计算的节奏标点**，不涉任何词表；空文本不可判（`None`）。
    pub punct_tic_rate: Option<f32>,
    /// 综合风险分（0~1）：各信号带外严重度加权 + 复读恒计。
    ///
    /// 四路信号全部不可判时本项也 `None`（「无从判」而不是「判为 0」）。
    /// 升级出口 [`needs_llm_pass`] 只读本字段（`05-涌现叙事与小说构造.md:444`）。
    pub ai_taste_risk: Option<f32>,
}

/// 语料分位带面：按 [`PROSE_SIGNAL_KEYS`] 之名索引的原始 JSON（`novel.md:571`）。
///
/// 带面以 `serde_json::Value` 承载而不另立结构化 schema：键面由 [`PROSE_SIGNAL_KEYS`]
/// 这一处常量闭集把守，读侧只经 [`human_band`] 一个入口取值——「一张表 + 一个闸」。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bands {
    /// 带面载体，形如 `{ "<键名>": { "p5": <下界>, "p95": <上界> }, ... }`。
    ///
    /// 缺键 / 缺 `p5` / 缺 `p95` / 非有限数 / 上下界倒置，一律由 [`human_band`] 归一为
    /// `None`（该信号回退固定阈值），不 panic。
    pub value: Value,
}

/// 单个信号的人类分位带：`[lo, hi]` 内视为人味，带外按带宽归一算严重度。
///
/// 落盘键名沿用参照实现 `storygen/prose_signals.py:110-121` 的 `p5` / `p95`
/// （语料分位文件即此格式），字段名则收成本 crate 的区间统一口径 `lo` / `hi`
/// （与 `novel::stylechain::Range` 同名同义）。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Band {
    /// 下界（语料 p5）。
    #[serde(rename = "p5")]
    pub lo: f32,
    /// 上界（语料 p95）。
    #[serde(rename = "p95")]
    pub hi: f32,
}

/// 句子切分的分隔字符集（参照实现 `storygen/prose_signals.py:41` 的 `[。！？!?…\n]`）。
const SENT_END: [char; 7] = ['。', '！', '？', '!', '?', '…', '\n'];

/// 省略号字面（数出现次数用，不是词表）。
const ELLIPSIS: &str = "……";

/// 破折号字面（同上）。
const DASH: &str = "——";

/// 回退判据的方向：低向（越小越可疑）与高向（越大越可疑）。
#[derive(Debug, Clone, Copy)]
enum Side {
    /// 值低于回退阈值即可疑（例如节奏过匀、对话过少）。
    Low,
    /// 值高于回退阈值即可疑（例如节奏标点过密）。
    High,
}

/// 综合风险分的**唯一**权重表行。
///
/// 一行同时承载两种情形，由带面 `Option` 决定哪一列生效（`05-涌现叙事与小说构造.md:444`）：
///
/// - **有带**：`min(cap, 带外严重度 × scale)`——带内为 0，带外按带宽归一线性折算；
/// - **无带**（语料文件缺失，或该键缺带）：按 `side` + `edge` 的固定回退判据，
///   命中即计 `fallback` 分。
///
/// 回退阈值（`edge` / `fallback`）是**配置字段**，运行期不读任何文件；本模块以 `const` 承载
/// 默认值，装配期整体替换带面即可（`05-涌现叙事与小说构造.md:444` 的「回退阈值是配置字段」）。
#[derive(Debug, Clone, Copy)]
struct Weight {
    /// 该行对应的信号键（必属 [`PROSE_SIGNAL_KEYS`]）。
    key: &'static str,
    /// 本项对综合分的封顶。
    cap: f32,
    /// 带外严重度到风险分的折算系数（有带时生效）。
    scale: f32,
    /// 回退判据的方向（无带时生效）。
    side: Side,
    /// 回退判据的阈值（无带时生效）。
    edge: f32,
    /// 回退判据命中时的固定得分（无带时生效）。
    fallback: f32,
}

/// 三路带面信号的权重表：`cap` 合计 0.8，与复读恒计的 `REPEAT_CAP` 一起落在 0~1。
///
/// 权重取值照参照实现 `storygen/prose_signals.py:129-138`（CV 权重最大 0.40、次者 0.20、
/// 复读 0.20）；参照实现里另有「套话密度 0.30」与「连词密度 0.20」两行，**本闸零词表**
/// 故两行不落 Rust 面（`05-涌现叙事与小说构造.md:442`），空出的权重分给本闸真正可算的
/// 对话占比与节奏标点频率各 0.20——这是本模块的落定口径，规格只钉「同一张表」与「复读恒计」。
///
/// 复读项不进本表：参照实现里它「与分布无关，恒计」（`storygen/prose_signals.py:139`），
/// 没有「有带 / 无带」两种口径可分，故以两条常量表达，而不是在表里塞一行永远走默认臂的权重。
const WEIGHTS: [Weight; 3] = [
    Weight {
        key: "burstiness_cv",
        cap: 0.40,
        scale: 0.35,
        side: Side::Low,
        edge: 0.15,
        fallback: 0.25,
    },
    Weight {
        key: "dialogue_ratio",
        cap: 0.20,
        scale: 0.20,
        side: Side::Low,
        edge: 0.05,
        fallback: 0.10,
    },
    Weight {
        key: "punct_tic_rate",
        cap: 0.20,
        scale: 0.20,
        side: Side::High,
        edge: 12.0,
        fallback: 0.10,
    },
];

/// 全量信号 + 综合风险分（`05-涌现叙事与小说构造.md:442` 的 `analyze`）。
///
/// `bands` 为 `None` 即「无语料分位带」，综合分逐行走 `WEIGHTS` 的回退列；
/// 带面存在但某键缺带时，只该键回退，其余键照常按带外严重度算——两套分支是同一张表的
/// 两列，不是两套权重。
pub fn analyze(text: &str, bands: Option<&Bands>) -> Signals {
    let signals = Signals {
        burstiness_cv: burstiness_cv(text),
        repeated_ngrams: repeated(text),
        dialogue_ratio: dialogue_ratio(text),
        punct_tic_rate: punct_tic_rate(text),
        ai_taste_risk: None,
    };
    let ai_taste_risk = combined(&signals, bands);
    Signals {
        ai_taste_risk,
        ..signals
    }
}

/// 取某信号键的人类分位带（`novel.md:566-567`）。
///
/// 四种返回 `None` 的情形：键不在 [`PROSE_SIGNAL_KEYS`] 内（带面不得引入表外键）、
/// 键缺带、带面畸形（缺 `p5` / 缺 `p95` / 非有限数 / 上下界倒置）。`None` 即该信号
/// 回退固定阈值——语料文件缺失是正常分支，不是失败面（`05-涌现叙事与小说构造.md:444`）。
pub fn human_band(bands: &Bands, key: &str) -> Option<Band> {
    if !PROSE_SIGNAL_KEYS.contains(&key) {
        return None;
    }
    let entry = bands.value.get(key)?;
    let band: Band = serde_json::from_value(entry.clone()).ok()?;
    if !band.lo.is_finite() || !band.hi.is_finite() || band.lo > band.hi {
        return None;
    }
    Some(band)
}

/// 「什么时候才值得花一次 LLM」的唯一出口（`05-涌现叙事与小说构造.md:444`）。
///
/// **只读** `ai_taste_risk`：其余四路信号再极端也不参与这里的判定，且本函数不新增键。
/// `ai_taste_risk` 为 `None`（无从判）时返回 `false`——不可判不等于命中。
pub fn needs_llm_pass(verdict: &Signals, min_risk: f32) -> bool {
    let Some(risk) = verdict.ai_taste_risk else {
        return false;
    };
    risk >= min_risk
}

/// 句长变异系数；句长样本少于 `BURSTINESS_MIN_SENTS` 句即不可判（`None`）。
fn burstiness_cv(text: &str) -> Option<f32> {
    let lens: Vec<f32> = sentences(text).into_iter().map(chars).collect();
    if lens.len() < BURSTINESS_MIN_SENTS {
        return None;
    }
    let n = amount(lens.len());
    let mean = lens.iter().sum::<f32>() / n;
    if mean <= 0.0 {
        // 均值非正：样本量够，只是句长全为空——参照实现给 0.0 而非「不可判」。
        return Some(0.0);
    }
    let var = lens
        .iter()
        .map(|len| {
            let delta = len - mean;
            delta * delta
        })
        .sum::<f32>()
        / n;
    Some(var.sqrt() / mean)
}

/// 复读 n-gram 的种数；净文本不足 `2 × NGRAM` 字即不可判（`None`）。
fn repeated(text: &str) -> Option<f32> {
    let clean: Vec<char> = text.chars().filter(|c| !c.is_whitespace()).collect();
    if clean.len() < NGRAM * 2 {
        return None;
    }
    let mut seen: HashMap<[char; NGRAM], usize> = HashMap::new();
    for window in clean.array_windows::<NGRAM>() {
        *seen.entry(*window).or_insert(0) += 1;
    }
    let kinds = seen
        .values()
        .filter(|hits| **hits >= NGRAM_MIN_COUNT)
        .count()
        .min(NGRAM_MAX_REPORTED);
    // 种数 ≤ 5，`u8` 足够；不用 `as` 截断。
    Some(f32::from(u8::try_from(kinds).unwrap_or(u8::MAX)))
}

/// 对话占比 = 对话起头段数 / 段总数；无段可数即不可判（`None`）。
fn dialogue_ratio(text: &str) -> Option<f32> {
    let lines: Vec<&str> = text
        .split('\n')
        .map(str::trim)
        .filter(|line| line.chars().count() >= NOVEL_PROSE_SIGNALS_PARA_MIN)
        .collect();
    if lines.is_empty() {
        return None;
    }
    let dialogue = lines
        .iter()
        .filter(|line| line.starts_with('「') || line.starts_with('“'))
        .count();
    Some(amount(dialogue) / amount(lines.len()))
}

/// 省略号与破折号的千字频率；空文本不可判（`None`）。
fn punct_tic_rate(text: &str) -> Option<f32> {
    let chars = text.chars().count();
    if chars == 0 {
        return None;
    }
    let hits = text.matches(ELLIPSIS).count() + text.matches(DASH).count();
    Some(amount(hits) * NOVEL_PROSE_SIGNALS_PER_K / amount(chars))
}

/// 综合风险分；四路信号全不可判时返回 `None`。
fn combined(signals: &Signals, bands: Option<&Bands>) -> Option<f32> {
    let mut total = 0.0_f32;
    let mut judged = false;
    let values = [
        signals.burstiness_cv,
        signals.dialogue_ratio,
        signals.punct_tic_rate,
    ];
    for (weight, value) in WEIGHTS.iter().zip(values) {
        let Some(value) = value else {
            continue;
        };
        judged = true;
        let add = match bands.and_then(|chart| human_band(chart, weight.key)) {
            Some(band) => outlier(value, band) * weight.scale,
            None => weight.rescue(value),
        };
        total += add.min(weight.cap);
    }
    if let Some(kinds) = signals.repeated_ngrams {
        judged = true;
        total += (kinds * REPEAT_PER_ITEM).min(REPEAT_CAP);
    }
    if judged {
        Some(total.clamp(0.0, 1.0))
    } else {
        None
    }
}

impl Weight {
    /// 无带时的回退判据：方向 + 阈值命中即计 `fallback` 分，否则 0。
    fn rescue(&self, value: f32) -> f32 {
        let hit = match self.side {
            Side::Low => value < self.edge,
            Side::High => value > self.edge,
        };
        if hit { self.fallback } else { 0.0 }
    }
}

/// 带外严重度：0 = 带内，>0 = 带外（按带宽归一，封顶 `SEVERITY_CAP`）。
fn outlier(value: f32, band: Band) -> f32 {
    let width = (band.hi - band.lo).max(WIDTH_FLOOR);
    if value < band.lo {
        ((band.lo - value) / width).min(SEVERITY_CAP)
    } else if value > band.hi {
        ((value - band.hi) / width).min(SEVERITY_CAP)
    } else {
        0.0
    }
}

/// 按 `SENT_END` 切句，去首尾空白后保留 ≥ `NOVEL_PROSE_SIGNALS_SENT_MIN` 字的片段
/// （参照实现 `storygen/prose_signals.py:41`）。
fn sentences(text: &str) -> Vec<&str> {
    text.split(SENT_END.as_slice())
        .map(str::trim)
        .filter(|piece| piece.chars().count() >= NOVEL_PROSE_SIGNALS_SENT_MIN)
        .collect()
}

/// 字面字数 → `f32`（`amount` 的文本侧包装）。
fn chars(text: &str) -> f32 {
    amount(text.chars().count())
}

/// 计数 → `f32`：`f32` 只实现 `From<u8>` / `From<u16>`，故按 `NOVEL_PROSE_SIGNALS_SPAN` 分高低两段拼接
/// （`n = hi × 65536 + lo`）——既不做浮点收窄，也不用 `as` 截断。
///
/// 两次 `u16::try_from` 在 `n < 2^32` 内恒成功；超出则 `hi` 饱和，计数被夹到一个远超
/// 任何章节长度的上界，比值与差值判定的量级不受影响。
fn amount(n: usize) -> f32 {
    let hi = u16::try_from(n / NOVEL_PROSE_SIGNALS_SPAN).unwrap_or(u16::MAX);
    let lo = u16::try_from(n % NOVEL_PROSE_SIGNALS_SPAN).unwrap_or(u16::MAX);
    f32::from(hi) * NOVEL_PROSE_SIGNALS_FACTOR + f32::from(lo)
}
