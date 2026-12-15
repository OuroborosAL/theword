//! 文风闭环：抽取 → 编译剖面 → 走样检测，三步纯机械、零 LLM、零词表。
//!
//! 三条落定口径（与规格同段）：
//!
//! 1. **零词表**：本模块不自算也不引用任何词表；词表式检测（套话、句式模式）不属于本闸，
//!    由文风官的 LLM 判定位点承担（`05-涌现叙事与小说构造.md:565`）。
//! 2. **仅 `ai_taste_risk` 落 error 带算 error**，其余为 warning / info
//!    （`05-涌现叙事与小说构造.md:438`、`:452`）。严重度复用编剧室那一个闭集
//!    `crate::writers_room::Severity`，不另立第三个（同文件 `:417`）——本模块内一律写全模块
//!    路径，不出现裸 `Severity` 名。
//! 3. **剖面不落盘**：剖面是派生产物，落盘由组合根负责，写面统一走
//!    `narrative_core::jsonio` 的原子写（`05-涌现叙事与小说构造.md:448`）；本模块零写调用面。
//!
//! `Kind` 是内部闭集，**不走** `kernel_schema::wire_closed_set!`：宏展开需要落盘串，而规格
//! 未给 `Kind` 任何 wire 字面，且本 crate「剖面不落盘」——没有第二个消费方（同类先例：
//! `decon/src/pipeline/pipeline.rs:56`）。三个 `pub fn` 是本模块的全部公开函数面。

// 本模块只 `use`，不得就地定义。定义点与文档正文见 `kernel_schema::tuning`。
use kernel_schema::tuning::{
    DEFAULT_CAP, MEDIAN_HI, MEDIAN_LO, MIN_SAMPLE, NOVEL_STYLECHAIN_FACTOR,
    NOVEL_STYLECHAIN_PARA_MIN, NOVEL_STYLECHAIN_PER_K, NOVEL_STYLECHAIN_SENT_MIN,
    NOVEL_STYLECHAIN_SPAN, RATE_HI, RATIO_CAP, RATIO_DEFAULT_HI, SLACK,
};

use crate::error::Error;
use crate::prose_signals;

/// 指标分组：区间按此分组，中位类 ±60%，比率类 `[0, 1.5x]`
/// （`05-涌现叙事与小说构造.md:437`）。
///
/// 闭集，不加 `#[non_exhaustive]`：新增分组时每一处 `match` 由编译器报出未处理点。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// 中位类（句长中位 / P90、段长中位）：区间 `[0.6x, 1.6x]`。
    Median,
    /// 比率类（对话占比）：区间 `[0, 1.5x]`，且不以 1 为上界之外的值。
    Ratio,
    /// 频率 / 系数类（省略号与破折号千字频率、burstiness、复读 n-gram、综合风险分）：
    /// 区间 `[0, 1.5x]`。
    Rate,
}

/// 目标区间：`[lo, hi]` 内视为贴合，`target` 是源书自身的特征值。
///
/// 三者都是 `f32`：本模块的指标全部是可计算量（`05-涌现叙事与小说构造.md:562`），
/// 不做整数化、不做四舍五入（见 [`compile_profile`] 的不变量）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Range {
    /// 下界。
    pub lo: f32,
    /// 上界。
    pub hi: f32,
    /// 目标值（源书自身特征）。
    pub target: f32,
}

/// 步 1 的抽取结果：文风特征（`05-涌现叙事与小说构造.md:436`）。
///
/// 字段逐项对应规格那一行的枚举：句长中位 / P90、段长中位、对话占比、省略号与破折号频率、
/// burstiness、复读 n-gram。三项 `Option` 表达「不可判」（源文本样本量不足该指标的判据），
/// 与「判为 0」不同义（与 `crate::prose_signals::Signals` 同一口径）；其余五项在
/// ≥ [`MIN_SAMPLE`] 字的样本上恒可算，故用 `f32` 定值。
///
/// `ai_taste_risk` 不在规格那一行的枚举里，但步 3 的「仅 `ai_taste_risk` 落 error 带算 error」
/// （`05-涌现叙事与小说构造.md:438`）要求剖面里存在该键，故把
/// [`prose_signals::analyze`] 的综合分一并收进抽取结果——这是本模块的落定项，
/// 不引入第四种指标分组（它在剖面里归 [`Kind::Rate`]）。
#[derive(Debug, Clone, PartialEq)]
pub struct Stats {
    /// 句长中位（字／句；句 = 按 `。！？!?` 切分后去首尾空白且 ≥2 字的片段）。
    pub sent_len_median: f32,
    /// 句长 P90（取排序后第 `⌊0.9 × 句数⌋` 位，参照实现 `storygen/stylechain.py:63`）。
    pub sent_len_p90: f32,
    /// 段长中位（字／段；段 = 去首尾空白且 ≥2 字的行）。
    pub para_len_median: f32,
    /// 对话占比 = 以「`「`」或「`“`」起头的段数 / 段总数（参照实现 `:64`）。
    pub dialogue_ratio: f32,
    /// 省略号 `……` 的千字频率（参照实现 `:66`）。
    pub ellipsis_per_k: f32,
    /// 破折号 `——` 的千字频率（参照实现 `:67`）。
    pub dash_per_k: f32,
    /// 句长变异系数；句长样本不足 [`prose_signals`] 的判据句数时为 `None`。
    pub burstiness_cv: Option<f32>,
    /// 复读 n-gram 的种数；净文本不足 `2 × 8` 字时为 `None`。
    pub repeated_ngrams: Option<f32>,
    /// 综合 AI 味风险分（0~1）；四路公式信号全部不可判时为 `None`。
    pub ai_taste_risk: Option<f32>,
}

/// 步 2 的编译结果：按 [`Kind`] 分组的区间集合（`05-涌现叙事与小说构造.md:437`）。
///
/// 分组以 `(指标键, 分组, 区间)` 三元组承载而不另立条目类型：规格只给了
/// `Profile` 一个名字、未给条目名，故不再发明一个公开类型；
/// 三元组的键名与 [`Stats`] 的字段名逐字一致（`detect` 按此键取值）。
/// 序即 [`compile_profile`] 的产出序（中位类 → 比率类 → 频率类），可重复构造、逐字相等。
#[derive(Debug, Clone, PartialEq)]
pub struct Profile {
    /// 指标行：`(键, 分组, 区间)`。
    pub metrics: Vec<(String, Kind, Range)>,
}

/// 步 3 的走样意见：渲染稿对照剖面后的一条偏差记录（`05-涌现叙事与小说构造.md:438`）。
///
/// 严重度取编剧室闭集（全路径 `crate::writers_room::Severity`），不另立第三个严重度：
/// 文风官与事实官 / 人格官共用同一档位语义（`05-涌现叙事与小说构造.md:417`）。
#[derive(Debug, Clone, PartialEq)]
pub struct Opinion {
    /// 走样的指标键（`Stats` 的字段名）。
    pub key: String,
    /// 严重度：仅 `ai_taste_risk` 带外为 `Error`，其余带外为 `Warn`，带内偏靶为 `Info`。
    pub severity: crate::writers_room::Severity,
    /// 人读说明（单次 `format!` 产出整段）。
    pub issue: String,
}

/// 句子切分的分隔字符集（参照实现 `:52` 的 `[。！？!?]+`）。
const SENT_END: [char; 5] = ['。', '！', '？', '!', '?'];

/// 省略号字面（数出现次数用，不是词表）。
const ELLIPSIS: &str = "……";

/// 破折号字面（同上）。
const DASH: &str = "——";

/// 落 error 带的唯一指标键（`05-涌现叙事与小说构造.md:438`、`:452`）。
const RISK_KEY: &str = "ai_taste_risk";

/// 步 1：从样本文本机械抽取文风特征（零 LLM、零词表）。
///
/// `sample_cap` 是**字**数上限（超出部分丢弃，参照实现 `storygen/stylechain.py:50` 的
/// `[:sample_cap]`；按 `char` 截断，不切 UTF-8 字符）。样本短于 [`MIN_SAMPLE`] 字即拒——
/// 抽取空转没有意义。
///
/// 错误出口只有 `crate::error::Error`（`Io` 变体是本 crate 唯一的 IO 承载，
/// `09-能力-小说与解构链.md:130-153-133`）；本模块不读文件，故唯一的 `Err` 是样本过短，
/// 以 `Error::Io(InvalidInput)` 承载——这是本模块的落定口径（规格只钉返回类型），
/// 待集成期若为「样本过短」补专用变体，改此处一处即可。
pub fn extract(text: &str, sample_cap: usize) -> Result<Stats, Error> {
    let sample: String = text.chars().take(sample_cap).collect();
    let chars = sample.chars().count();
    if chars < MIN_SAMPLE {
        return Err(Error::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "文风样本太短（< 200 字），抽取拒绝空转",
        )));
    }

    let sentences: Vec<&str> = sample
        .split(SENT_END.as_slice())
        .map(str::trim)
        .filter(|piece| piece.chars().count() >= NOVEL_STYLECHAIN_SENT_MIN)
        .collect();
    let paragraphs: Vec<&str> = sample
        .split('\n')
        .map(str::trim)
        .filter(|line| line.chars().count() >= NOVEL_STYLECHAIN_PARA_MIN)
        .collect();

    // 句长 / 段长先以整数计数收集、`sort_unstable` 排序，再在取分位点时才换算成 `f32`
    // ——排序键是整数，不依赖浮点 `Ord`（`f32` 未实现 `Ord`），也不做 `as` 截断。
    let mut sent_lens: Vec<usize> = sentences
        .iter()
        .map(|piece| piece.chars().count())
        .collect();
    sent_lens.sort_unstable();
    let mut para_lens: Vec<usize> = paragraphs.iter().map(|line| line.chars().count()).collect();
    para_lens.sort_unstable();

    let dialogue = paragraphs
        .iter()
        .filter(|line| line.starts_with('「') || line.starts_with('“'))
        .count();
    let signals = prose_signals::analyze(&sample, None);

    Ok(Stats {
        sent_len_median: median(&sent_lens),
        sent_len_p90: p90(&sent_lens),
        para_len_median: median(&para_lens),
        dialogue_ratio: if paragraphs.is_empty() {
            0.0
        } else {
            amount(dialogue) / amount(paragraphs.len())
        },
        ellipsis_per_k: per_k(sample.matches(ELLIPSIS).count(), chars),
        dash_per_k: per_k(sample.matches(DASH).count(), chars),
        burstiness_cv: signals.burstiness_cv,
        repeated_ngrams: signals.repeated_ngrams,
        ai_taste_risk: signals.ai_taste_risk,
    })
}

/// 步 2：特征 → 目标区间剖面（零 LLM）。
///
/// 分组区间：中位类 `[0.6x, 1.6x]`，比率类 `[0, 1.5x]`（上界不超过 1），频率类 `[0, 1.5x]`。
/// **不变量**（`05-涌现叙事与小说构造.md:437`「源书自身特征必然落在剖面内，由构造器保证」）：
/// 每条区间的上界都经 `.max(target)` 收口、下界只取 `0.6x` 或 `0`，故 `lo ≤ target ≤ hi`
/// 恒成立——不依赖浮点乘法的舍入方向，也不做四舍五入（四舍五入会把上界舍到目标之下）。
pub fn compile_profile(stats: &Stats) -> Profile {
    let mut metrics = Vec::with_capacity(9);

    for (key, value) in [
        ("sent_len_median", stats.sent_len_median),
        ("sent_len_p90", stats.sent_len_p90),
        ("para_len_median", stats.para_len_median),
    ] {
        if value > 0.0 {
            metrics.push((
                String::from(key),
                Kind::Median,
                Range {
                    lo: value * MEDIAN_LO,
                    hi: (value * MEDIAN_HI).max(value),
                    target: value,
                },
            ));
        }
    }

    let ratio = stats.dialogue_ratio;
    metrics.push((
        String::from("dialogue_ratio"),
        Kind::Ratio,
        Range {
            lo: 0.0,
            hi: if ratio > 0.0 {
                (ratio * RATE_HI)
                    .max(ratio + SLACK)
                    .min(RATIO_CAP)
                    .max(ratio)
            } else {
                RATIO_DEFAULT_HI
            },
            target: ratio,
        },
    ));

    for (key, value) in [
        ("ellipsis_per_k", Some(stats.ellipsis_per_k)),
        ("dash_per_k", Some(stats.dash_per_k)),
        ("burstiness_cv", stats.burstiness_cv),
        ("repeated_ngrams", stats.repeated_ngrams),
        (RISK_KEY, stats.ai_taste_risk),
    ] {
        if let Some(value) = value
            && value.is_finite()
            && value >= 0.0
        {
            metrics.push((
                String::from(key),
                Kind::Rate,
                Range {
                    lo: 0.0,
                    hi: (value * RATE_HI).max(value + SLACK).max(value),
                    target: value,
                },
            ));
        }
    }

    Profile { metrics }
}

/// 步 3：渲染稿对照剖面出走样意见（零 LLM）。
///
/// 三条判定（`05-涌现叙事与小说构造.md:438`、`:452`）：
///
/// - **带外**（`v < lo` 或 `v > hi`）：`ai_taste_risk` 判 `Error`，其余判 `Warn`——
///   「**仅** `ai_taste_risk` 落 error 带算 error」。
/// - **带内但偏靶**（`|v − target| > 半带宽`）：判 `Info`，只作记录性意见。
/// - 短稿（< [`MIN_SAMPLE`] 字）与空剖面一律返回空意见：风格对照需要样本量
///   （参照实现 `storygen/stylechain.py:100-103`）。
///
/// `extract` 在本函数内以默认样本上限重算被测稿的特征；它对本函数不是失败面——
/// 唯一 `Err` 情形（样本过短）已由前面的长度闸拦掉，故按空意见返回。
pub fn detect(prose: &str, profile: &Profile) -> Vec<Opinion> {
    if profile.metrics.is_empty() || prose.chars().count() < MIN_SAMPLE {
        return Vec::new();
    }
    let Ok(stats) = extract(prose, DEFAULT_CAP) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (key, kind, range) in &profile.metrics {
        let Some(value) = value_of(&stats, key) else {
            continue;
        };
        let width = range.hi - range.lo;
        let severity = if value < range.lo || value > range.hi {
            if key == RISK_KEY {
                crate::writers_room::Severity::Error
            } else {
                crate::writers_room::Severity::Warn
            }
        } else if width > 0.0 && (value - range.target).abs() > width / 2.0 {
            crate::writers_room::Severity::Info
        } else {
            continue;
        };
        let issue = format!(
            "文风走样[{key}]: {value:.3} 与源书 {}({:.3}) 区间 [{:.3}, {:.3}] 不合",
            group_name(*kind),
            range.target,
            range.lo,
            range.hi
        );
        out.push(Opinion {
            key: key.clone(),
            severity,
            issue,
        });
    }
    out
}

/// 分组的人读名（进意见说明，不进落盘）。
fn group_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Median => "中位类",
        Kind::Ratio => "比率类",
        Kind::Rate => "频率类",
    }
}

/// 按指标键取 [`Stats`] 的对应值；表外键返回 `None`（剖面不得引入 `Stats`
/// 之外的键）。
fn value_of(stats: &Stats, key: &str) -> Option<f32> {
    match key {
        "sent_len_median" => Some(stats.sent_len_median),
        "sent_len_p90" => Some(stats.sent_len_p90),
        "para_len_median" => Some(stats.para_len_median),
        "dialogue_ratio" => Some(stats.dialogue_ratio),
        "ellipsis_per_k" => Some(stats.ellipsis_per_k),
        "dash_per_k" => Some(stats.dash_per_k),
        "burstiness_cv" => stats.burstiness_cv,
        "repeated_ngrams" => stats.repeated_ngrams,
        RISK_KEY => stats.ai_taste_risk,
        _ => None,
    }
}

/// 排序后取中位（参照实现 `storygen/stylechain.py:62` 的 `a[len(a) // 2]`：取上中位）。
///
/// 输入是**已排序的字数**（整数排序，不依赖浮点 `Ord`），取出分位点时才换算成 `f32`。
fn median(sorted: &[usize]) -> f32 {
    sorted
        .get(sorted.len() / 2)
        .map(|n| amount(*n))
        .unwrap_or(0.0)
}

/// 排序后取 P90（参照实现 `:63` 的 `a[min(len - 1, int(len * 0.9))]`；整数算式 `9n/10`
/// 就是 `⌊0.9n⌋`，不走浮点、不用 `as` 取下标）。
fn p90(sorted: &[usize]) -> f32 {
    let Some(last) = sorted.len().checked_sub(1) else {
        return 0.0;
    };
    let index = (sorted.len() * 9 / 10).min(last);
    sorted.get(index).map(|n| amount(*n)).unwrap_or(0.0)
}

/// 千字频率：`hits × 1000 / 字数`。
fn per_k(hits: usize, chars: usize) -> f32 {
    if chars == 0 {
        return 0.0;
    }
    amount(hits) * NOVEL_STYLECHAIN_PER_K / amount(chars)
}

/// 计数 → `f32`：`f32` 只实现 `From<u8>` / `From<u16>`，故按 `65536` 分高低两段拼接
/// （`n = hi × 65536 + lo`）——不做浮点收窄，也不用 `as` 截断。
///
/// 两次 `u16::try_from` 在 `n < 2^32` 内恒成功；超出则 `hi` 饱和，计数被夹到一个远超任何
/// 章节长度的上界，比值判定的量级不受影响。
fn amount(n: usize) -> f32 {
    let hi = u16::try_from(n / NOVEL_STYLECHAIN_SPAN).unwrap_or(u16::MAX);
    let lo = u16::try_from(n % NOVEL_STYLECHAIN_SPAN).unwrap_or(u16::MAX);
    f32::from(hi) * NOVEL_STYLECHAIN_FACTOR + f32::from(lo)
}
