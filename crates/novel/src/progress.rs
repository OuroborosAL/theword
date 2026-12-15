//! 章节级进度持久化与断点续写：append-only 的 canonical JSONL 行 + 追加记录的闸面。
//!
//! 三条结构纪律：
//!
//! 1. **写调用面恒为空**：本模块只有一处 `Read` 面（[`load_progress`] 收注入的
//!    `R: std::io::Read`），从不碰 `std::fs`；落盘由组合根经 `narrative_core::jsonio` 的
//!    原子写完成（`novel.md:1070`、`02-crate与目标文件.md:581`、`:265`）。判据见
//!    `novel.md:939`：本文件对 `std::fs` 的写类调用命中 0（grep 判据由集成阶段执行）。
//! 2. **追加语义**：进度行是 append-only 的 canonical JSONL，断点续写据此跳章
//!    （`09-能力-小说与解构链.md:334`）；本模块只追加、不改写既有行（[`record_progress`]）。
//! 3. **错误面是模块级**：[`Error`]（`novel::progress::Error`）不进 crate 级 `crate::error::Error`——crate 级 `Error` 的七个 `#[from]`
//!    变体是闭集（`01-契约与错误面.md:156`），其中没有 `Progress` 项，模块级错误类型不另立
//!    第二个 crate 级根（`01-契约与错误面.md:158` 的规则 3）。

use std::io::Read;

use kernel_schema::Digest;
use narrative_sim::narrator::Draft;
use serde::{Deserialize, Serialize};

use crate::chapter_gate::Outcome;

kernel_schema::wire_closed_set!(Progress {
    Planned => "planned",
    Drafted => "drafted",
    Gated => "gated",
    Committed => "committed",
});

/// 一行进度：一章一条，字段闭集五项（`novel.md:910-919`，逐字抄自
/// `09-能力-小说与解构链.md:292-298`）。
///
/// 两枚摘要都是 L1 的 [`Digest`]（全项目唯一指纹 newtype，`01-契约与错误面.md:472`），
/// 本模块不另立第二份指纹类型。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Row {
    /// 章号（`Draft::window_no` 的取值）。
    pub chapter_no: u32,
    /// 章 id（由章号派生的 `chapter.<n>`，与 `crate::chapter_gate` 同一口径）。
    pub chapter_id: String,
    /// 该章窗口素材的摘要（`Draft::cut_digest`）：断点续写据此判「这一章已经成过文」。
    pub cut_digest: Digest,
    /// 该章正文的指纹（`Digest::of_text(&Draft::body)`）。
    pub body_fp: Digest,
    /// 该章当前所处的阶段（[`Progress`]）。
    pub state: Progress,
}

/// 进度行的模块级错误面：三个变体，逐条可判别（`novel.md:1066`）。
///
/// 闭集，不加 `#[non_exhaustive]`：新增变体时每一处 `match` 由编译器报出未处理点。
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// 同章号二次 `record`：该章号已在进度行里，本模块不改写既有行（append-only）。
    #[error("chapter already recorded")]
    DuplicateChapter,
    /// 章号相对最后一行倒退：进度是只进不退的账，倒序只会出现在坏输入里。
    #[error("chapter number goes backwards relative to the last row")]
    ChapterBackwards,
    /// 行不可读：`line == 0` 表示整份输入的读 / 严格 UTF-8 解码失败；`line >= 1` 表示第 N 行
    /// （从 1 起）的 JSON 解析失败——禁容错吞行，解析失败即 `Err`（`novel.md:1066`）。
    #[error("progress row cannot be parsed at line {line}")]
    BadRow {
        /// 出错行的行号（从 1 起）；`0` 表示读面整体失败、无法定位到行。
        line: u64,
    },
}

/// 载入进度行：逐行 parse canonical JSONL，路径由调用方解析后注入（`novel.md:925`、`:934`）。
///
/// 严格读取：读失败与 UTF-8 解码失败落 `BadRow { line: 0 }`，第 N 行解析失败落
/// `BadRow { line: N }`（行号从 1 起）。空行不是合法 JSON，同样按 `BadRow` 报出——本模块
/// 不静默跳过任何一行（「禁容错吞行：解析失败即 Err」）。
///
/// # Errors
///
/// 任一行的读 / 解码 / 解析失败即 [`Error::BadRow`]。
pub fn load_progress<R: Read>(mut r: R) -> Result<Vec<Row>, Error> {
    let mut buf = Vec::new();
    r.read_to_end(&mut buf)
        .map_err(|_| Error::BadRow { line: 0 })?;
    let Ok(text) = String::from_utf8(buf) else {
        return Err(Error::BadRow { line: 0 });
    };
    let mut rows: Vec<Row> = Vec::new();
    for (index, line) in text.lines().enumerate() {
        // 行号从 1 起；`usize → u64` 用 `try_from` 收窄（禁 `as`）。
        let line_no = u64::try_from(index).map_or(u64::MAX, |offset| offset.saturating_add(1));
        let row: Row = serde_json::from_str(line).map_err(|_| Error::BadRow { line: line_no })?;
        rows.push(row);
    }
    Ok(rows)
}

/// 追加一行进度：`chapter` 成文一次、`gates` 是这一次的闸结论集。
///
/// 判定顺序固定：先查同章号（⇒ [`Error::DuplicateChapter`]），再查章号相对最后一行
/// 倒退（⇒ [`Error::ChapterBackwards`]），都通过才追加。
///
/// 阶段取定（规格未逐字给映射，按 `05-涌现叙事与小说构造.md:389` 的 `commit` 语义最小落定）：
/// `gates` 为空 ⇒ `Drafted`（只有草稿、尚未过闸）；含 `Rejected` ⇒ `Drafted`（草稿在、未入账，
/// 与 `commit` 的「任一闸 `Rejected` 即不入账」同源）；全部 `Passed` ⇒ `Committed`；
/// 其余（含 `NeedsDecision` / `NotExecuted` 而无 `Rejected`）⇒ `Gated`（过闸面但未定 / 有闸未执行）。
/// `Planned` 是计划期状态，`record_progress` 收的是已成的 `Draft`，故不产该状态。
///
/// # Errors
///
/// - [`Error::DuplicateChapter`]：`rows` 里已有同章号。
/// - [`Error::ChapterBackwards`]：章号小于最后一行的章号。
pub fn record_progress(
    rows: &mut Vec<Row>,
    chapter: &Draft,
    gates: &[Outcome],
) -> Result<(), Error> {
    let chapter_no = chapter.window_no;
    if rows.iter().any(|row| row.chapter_no == chapter_no) {
        return Err(Error::DuplicateChapter);
    }
    if let Some(last) = rows.last()
        && chapter_no < last.chapter_no
    {
        return Err(Error::ChapterBackwards);
    }
    rows.push(row_of(chapter, gates));
    Ok(())
}

/// 由草稿与闸结论造一行（追加面唯一构造点）。
fn row_of(chapter: &Draft, gates: &[Outcome]) -> Row {
    Row {
        chapter_no: chapter.window_no,
        chapter_id: chapter_id(chapter.window_no),
        cut_digest: chapter.cut_digest,
        body_fp: Digest::of_text(&chapter.body),
        state: state_of(gates),
    }
}

/// 章 id 的唯一派生点：`chapter.<window_no>`，与 `crate::chapter_gate` 的提交闸同一口径
/// （`novel.md:440`：章 id 由 `window_no` 派生，且不得为此给 `Draft` 加字段）。
fn chapter_id(chapter_no: u32) -> String {
    format!("chapter.{chapter_no}")
}

/// 阶段判定：四态穷尽 `match`，不落第二个闸结论类型（见 [`record_progress`] 的取定段）。
fn state_of(gates: &[Outcome]) -> Progress {
    if gates.is_empty() {
        return Progress::Drafted;
    }
    let mut rejected = false;
    let mut clean = true;
    for gate in gates {
        match gate {
            Outcome::Passed => {}
            Outcome::Rejected(_) => {
                rejected = true;
                clean = false;
            }
            Outcome::NeedsDecision(_) | Outcome::NotExecuted(_) => clean = false,
        }
    }
    if rejected {
        Progress::Drafted
    } else if clean {
        Progress::Committed
    } else {
        Progress::Gated
    }
}
