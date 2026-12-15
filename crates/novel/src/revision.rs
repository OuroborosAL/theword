//! 九道闸修订：LLM 有权改写正文的唯一场合，也是最容易被劣化产出的场合。
//!
//! 闸的排布（参照实现模块文档的九条对应表，`storygen/revision.py:1-18`）：
//!
//! | 闸 | 口径 | 本件落点 |
//! |---|---|---|
//! | 1 闭式检测先行 | 有检测信号才调修订 | **调用方职责**，不在本层（本函数恒调一次回调） |
//! | 2 锚点必要求 | 结构化产出缺锚点键即回原文 | [`Result::NoAnchor`] |
//! | 3 长度比护栏 ×1.25 | 结果超原文 ×`max_ratio` 判幻觉 | [`Result::TooLong`] |
//! | 4 删减帽 >90% | 删太多判损坏 | [`Result::OverRemoved`] |
//! | 5 结果 == 原文 | 不动（无版本事件） | [`Result::Identical`] |
//! | 6 版本栈 | 采纳 = 一次版本事件，由调用方落账 | [`Outcome::adopted`] |
//! | 7 remove 优先于 rewrite | 修订指令默认携带指令常量 | [`Policy::instruction`] |
//! | 8 对照集截止 | 对照集不得含被改文本自身 | **调用方职责**，不在本层 |
//! | 9 取消 / 异常保留原文 | 任何异常一律回原文，绝不产出半成品 | [`Result::Failed`] |
//!
//! 两处口径差（本件按参照实现与契约表落，均在此登记）：
//!
//! 本模块零 IO、零 LLM（回调是调用方注入的泛型 `Fn`，不是 `Box<dyn Fn>`）、零模块级 `static`。

use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind};

// 本模块只 `use`，不得就地定义。定义点与文档正文见 `kernel_schema::tuning`。
use kernel_schema::tuning::{
    NOVEL_REVISION_FACTOR, NOVEL_REVISION_HI_PCT, NOVEL_REVISION_LO_FLOOR, NOVEL_REVISION_LO_PCT,
    NOVEL_REVISION_PCT_DEN, NOVEL_REVISION_SPAN,
};

/// 修订指令的唯一定义点（参照实现 `storygen/revision.py:24-27` 逐字）。
///
/// 「remove 优先于 rewrite」是闸 7：换说法的改写会重新引入它本要修的问题。
/// 本 crate 只此一处定义（判据：`pub const` 定义行唯一，见 `tests/revision.rs` 的
/// `gate7_directive_has_a_single_definition`），修订指令一律经
/// [`Policy::instruction`] 携带，不在别处复制字面。
pub const REVISION_DIRECTIVE: &str = "[修订纪律] 优先**删除**重复/冗余句而不是改写复述——换说法的改写会重新引入你要修的问题; \
     只做要求的修改, 未涉及的部分逐字保留。";

/// 长度档：参照实现的 `cap_tokens_and_instructions` 一档与「不限长」一档
/// （`storygen/revision.py:49` 的 `mode` 形参；`novel.md:760` 只取这两档）。
///
/// 闭集两变体，不加 `#[non_exhaustive]`：新增档时每处 `match` 由编译器报出。
///
/// 不套 `kernel_schema::wire_closed_set!`：该宏需一张「变体 → 落盘串」表，而本闭集是
/// **纯内部判别值**，规格未给任何 wire 字面（`novel.md:760` 只写「闭集」）；同类先例
/// 见 `novel::stylechain::Kind` 与 `decon/src/pipeline/pipeline.rs:56` 的同款说明。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// 人话长度指令（区间随 `max_new` 派生），写完即止。
    #[default]
    Capped,
    /// 不设长度指令（参照实现的 `uncapped` 一档）。
    Uncapped,
}

impl Mode {
    /// 该档的长度指令文本；不限长档返回空串（参照实现 `storygen/revision.py:53-54`）。
    ///
    /// 区间口径取参照实现：下界 `max(80, max_new × 0.45)`、上界 `max_new × 0.9`；
    /// 拼装走 `format!` 单次产出（`String` 写入不可失败，故无错误面）。
    #[must_use]
    pub fn instruction(self, max_new: usize) -> String {
        match self {
            Self::Uncapped => String::new(),
            Self::Capped => {
                let lo = (max_new.saturating_mul(NOVEL_REVISION_LO_PCT) / NOVEL_REVISION_PCT_DEN)
                    .max(NOVEL_REVISION_LO_FLOOR);
                let hi = max_new.saturating_mul(NOVEL_REVISION_HI_PCT) / NOVEL_REVISION_PCT_DEN;
                format!("[长度] 正文控制在约 {lo}-{hi} 字, 写完即止, 不要中途总结或收束。")
            }
        }
    }
}

/// 护栏参数：长度比 ×1.25、删减帽 >90%、长度档（`novel.md:769`、`:775`）。
///
/// 两个护栏数值**只在本类型上承载**（[`Self::MAX_RATIO`] / [`Self::REMOVE_CAP`]），
/// 不散落在函数体里（`novel.md:775` 的落定段）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Policy {
    /// 长度比护栏：结果超过 原文 × 该值 即判幻觉。
    pub max_ratio: f32,
    /// 删减帽：结果保留率低于 `1 - 该值` 即判损坏。
    pub remove_cap: f32,
    /// 长度指令档（闸 7 的指令面按此档生成）。
    pub length: Mode,
}

impl Policy {
    /// 长度比护栏默认值（参照实现 `storygen/revision.py:21` 的 `MAX_RATIO = 1.25`）。
    pub const MAX_RATIO: f32 = kernel_schema::tuning::MAX_RATIO;
    /// 删减帽默认值（参照实现 `storygen/revision.py:22` 的 `REMOVE_CAP = 0.90`）。
    pub const REMOVE_CAP: f32 = kernel_schema::tuning::REMOVE_CAP;

    /// 修订指令：闸 7 的携带面 = [`REVISION_DIRECTIVE`] + 本档的长度指令。
    ///
    /// 规格要求「长度指令按 `enum Mode` 生成、不散落字面」（`novel.md:760`），
    /// 故本方法是长度字面的唯一拼装处；`max_new` 是本轮的生成上限（token）。
    #[must_use]
    pub fn instruction(&self, max_new: usize) -> String {
        let mut out = String::with_capacity(REVISION_DIRECTIVE.len() + 96);
        out.push_str(REVISION_DIRECTIVE);
        out.push('\n');
        out.push_str(&self.length.instruction(max_new));
        out
    }
}

impl Default for Policy {
    /// 两个护栏取默认值、长度档取 [`Mode::Capped`]。
    fn default() -> Self {
        Self {
            max_ratio: Self::MAX_RATIO,
            remove_cap: Self::REMOVE_CAP,
            length: Mode::Capped,
        }
    }
}

/// 修订候选：回调交回的待过闸产出（`novel.md:769` 的形参型）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    /// 结构化产出里锚点键的正文；`None` = 缺锚点键（闸 2 判 [`Result::NoAnchor`]）。
    pub anchor: Option<String>,
}

/// 修订候选不成形：本模块的错误面**只有一个变体**（`01-契约与错误面.md:195`）。
///
/// 经 `crate::error::Error::Revision(#[from] crate::revision::Error)` 承载（`01-契约与错误面.md:156`）。
/// 闸拒**不是**失败面——它落 [`Result`] 的对应变体（同表「可恢复」列）。
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// 候选结构不成形：`field` 是不成形的字段名（`&'static str`，不承载自由文本）。
    #[error("修订候选不成形: {field}")]
    BadCandidate {
        /// 不成形的字段名。
        field: &'static str,
    },
}

/// 一道闸的结论：闭集六变体（`05-涌现叙事与小说构造.md:501` 逐字）。
///
/// 新增闸种时每一处 `match` 由编译器报出未处理点（`02-crate与目标文件.md:612`）；
/// 不加 `#[non_exhaustive]`。不套 `kernel_schema::wire_closed_set!`：六个变体各带不同的
/// 载荷面（`usize` / `f32` / `String`），宏只展开「无载荷变体 → 落盘串」的形态；
/// 且规格未给 `Result` 任何 wire 字面（`05-涌现叙事与小说构造.md:504`）。
#[derive(Clone, Debug, PartialEq)]
pub enum Result {
    /// 闸 2：结构化产出缺锚点键。
    NoAnchor,
    /// 闸 2 的文本态：去首尾空白后正文为空。
    Empty,
    /// 闸 3：结果长度越过 `cap`（= 原文长度 × 长度比护栏）。
    TooLong {
        /// 结果长度（按 `chars()` 计的字符数）。
        got: usize,
        /// 允许的上限（`usize` 截断，向下取整）。
        cap: usize,
    },
    /// 闸 4：保留率低于 `floor`（= 1 − 删减帽）。
    OverRemoved {
        /// 结果相对原文的保留率。
        got: f32,
        /// 允许的最低保留率。
        floor: f32,
    },
    /// 闸 5：结果与原文逐字相同（无版本事件）。
    Identical,
    /// 闸 9：回调异常 / 取消 / 硬失败——保留原文，绝不产出半成品。
    Failed {
        /// 异常的可读说明。
        why: String,
    },
}

/// 九道闸的产出：最终文本 + 是否采纳 + 闸记录（`05-涌现叙事与小说构造.md:500`）。
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    /// 最终采用的文本：未采纳时是原文。
    pub text: String,
    /// 是否采纳了候选（采纳即一次版本事件，由调用方落账——闸 6）。
    pub adopted: bool,
    /// 已执行到结论处的判决闸结论（见模块文档的口径差 1）。
    pub gates: Vec<Result>,
}

/// 九道闸包装：回调产出候选，过闸后才采用（`novel.md:886-769` 逐字签名）。
///
/// 签名里回调的返回型写作 `core::result::Result<..>`：规格的逐字块写的是裸 `Result<..>`，
/// 而本模块的闭集闸结论恰好也叫 [`Result`]（同名遮蔽了 `std` 的 `Result`），故这里显式写
/// `core::result::Result` 才与规格的**语义**一致（候选或错误，不是闸结论）。这是纯拼写消歧，
/// 不改规格的类型面。
///
/// 语义：
/// - 回调**恰被调用一次**（闸 1「有检测信号才调修订」是调用方职责，本函数不重复判定）；
/// - 缺锚点 / 空 / 超长 / 删穿 / 与原文相同，一律回原文且 `adopted == false`；
/// - 回调抛异常（`panic!`）或返回 `Err` 时**保留原文**、不冒泡 panic（闸 9），
///   异常经 `std::panic::catch_unwind` 捕获（safe API，不触 `unsafe_code`）；
/// - 回调是泛型 `Fn`，不装箱（禁 `Box<dyn Fn>`）。
pub fn guarded_revise<R: Fn(&str) -> core::result::Result<Candidate, crate::error::Error>>(
    original: &str,
    revise: R,
    policy: &Policy,
) -> Outcome {
    let original_len = original.chars().count();

    // 闸 9 的前半：异常先兜住——回调的任何异常都不许冒到调用方。
    let produced = catch_unwind(AssertUnwindSafe(|| revise(original)));
    let candidate = match produced {
        Ok(Ok(candidate)) => candidate,
        Ok(Err(error)) => {
            return reject(
                original,
                Result::Failed {
                    why: error.to_string(),
                },
            );
        }
        Err(payload) => {
            return reject(
                original,
                Result::Failed {
                    why: panic_text(payload),
                },
            );
        }
    };

    // 闸 2：锚点必要求。
    let Some(raw) = candidate.anchor else {
        return reject(original, Result::NoAnchor);
    };
    let candidate_text = raw.trim();
    if candidate_text.is_empty() {
        return reject(original, Result::Empty);
    }
    let candidate_len = candidate_text.chars().count();

    // 闸 3：长度比护栏。
    let cap = whole(ratio_of(original_len) * policy.max_ratio);
    if candidate_len > cap {
        return reject(
            original,
            Result::TooLong {
                got: candidate_len,
                cap,
            },
        );
    }

    // 闸 4：删减帽（保留率低于 1 − 删减帽即判损坏）；原文为空时不判。
    if original_len > 0 {
        let got = ratio_of(candidate_len) / ratio_of(original_len);
        let floor = 1.0 - policy.remove_cap;
        if got < floor {
            return reject(original, Result::OverRemoved { got, floor });
        }
    }

    // 闸 5：结果与原文逐字相同 ⇒ 不动。
    if candidate_text == original.trim() {
        return reject(original, Result::Identical);
    }

    // 闸 6：采纳 = 一次版本事件（由调用方据 `adopted` 落账）。
    Outcome {
        text: candidate_text.to_string(),
        adopted: true,
        gates: Vec::new(),
    }
}

/// 拒收：原文照旧 + 记下该闸结论。
fn reject(original: &str, gate: Result) -> Outcome {
    Outcome {
        text: original.to_string(),
        adopted: false,
        gates: vec![gate],
    }
}

/// 取 panic 载荷的可读说明；载荷既非 `&str` 也非 `String` 时给固定说明。
fn panic_text(payload: Box<dyn Any + Send>) -> String {
    if let Some(text) = payload.downcast_ref::<&str>() {
        return (*text).to_string();
    }
    if let Some(text) = payload.downcast_ref::<String>() {
        return text.clone();
    }
    String::from("修订回调异常")
}

/// 长度计数 → 浮点（**不经 `as f32`**：总纲 §9.1 的硬约束；`usize` →`u32` 用
/// `u32::try_from` 收窄，`u32` → `f32` 经 `widen` 加宽）。超出 `u32` 的计数按
/// `u32::MAX` 参与算术——字符数达到 40 亿级不是本模块的实际量程。
fn ratio_of(chars: usize) -> f32 {
    match u32::try_from(chars) {
        Ok(count) => widen(count),
        Err(_) => widen(u32::MAX),
    }
}

/// 计数 → `f32` 的唯一换算（**不经 `as`**：总纲 §9.1）。
///
/// `f32` 只实现 `From<u8>` / `From<u16>`，没有 `From<u32>`（实测 `rustc 1.99.1` 报
/// `the trait bound f32: From<u32> is not satisfied`），故按半字两段拼接
/// （`n = hi × 65536 + lo`）再加宽——与 `crate::prose_signals` 的同一处置同源，
/// 既不截断也不用 `as` 收窄。
fn widen(n: u32) -> f32 {
    let hi = u16::try_from(n / NOVEL_REVISION_SPAN).unwrap_or(u16::MAX);
    let lo = u16::try_from(n % NOVEL_REVISION_SPAN).unwrap_or(u16::MAX);
    f32::from(hi) * NOVEL_REVISION_FACTOR + f32::from(lo)
}

/// 非负浮点数向下取整成 `usize`，**不经 `as`**（总纲 §9.1 禁 `as` 截断）。
///
/// 路径：`floor` → 十进制渲染 → `parse`；负值 / 非有限值 / 溢出 `usize` 时落到
/// `usize::MAX`（等价于「不设长度帽」，与参照实现「护栏宁可放过」同向）。
fn whole(value: f32) -> usize {
    let floored = value.floor();
    if !floored.is_finite() || floored < 0.0 {
        return usize::MAX;
    }
    let text = format!("{floored:.0}");
    text.parse::<usize>().unwrap_or(usize::MAX)
}
