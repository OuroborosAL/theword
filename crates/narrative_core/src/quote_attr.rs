//! 引语归属三件套（说话人归属）与同一说话人判定：**纯函数、零 LLM**。
//!
//! 纪律：
//!
//! - **零 LLM**：本件是纯函数，签名里没有端口入参，规则路不发任何请求
//!   （参照实现 `storygen/quote_attr.py:230` 的 `rules_only` 路径）。LLM 路（说话人批判）
//!   在 `crate::tasks::overrides::attribute_speakers_batch`，本件与它**无 crate 内依赖**
//!   （S3 不被 S2 依赖，`00-实施总纲.md:453-454`），两侧只共享「归属」这一语义。
//! - **`Method` 是全仓唯一定义点**：`rg -n 'Method' rewrite/crates/` 的定义点恰一处。
//!   闭集用 `kernel_schema::wire_closed_set!` 从**一张表**展开（工作区闭集统一口径），
//!   规格要求的 `ALL`（变体序 = 归属路序 = 表序）与 `as_str`（落盘串逐字）出自同一张表；
//!   该宏另附 `WIRE` 与 `TryFrom<&str>`（同一张表展开，不另抄一份落盘串）。
//! - **错误面为空**：本件不新立错误枚举；**未定归属不是错误**——它不进返回值
//!   （返回向量里只有已归属的引语，`Ownership::item` 给出它对应哪一条引语）。
//! - 文本匹配一律经 `narrative_primitives::textnorm::norm_index`（不写第二份规范化）；
//!   相邻引语的邻接扫描一律走 `array_windows::<2>()`（不手写下标）。
//!
//! 归属路与优先级（参照实现 `storygen/quote_attr.py:230-408`）：
//!
//! 1. [`Method::Candidate`]（候选窗口唯一）：窗口内候选恰一人 ⇒ 置信 0.9；
//! 2. [`Method::Pattern`]（说话人模式）：引出引语的动词主语恰一人 ⇒ 置信 0.85；
//! 3. [`Method::Qa`]（问答轮替）：上一句是问句、候选中恰有一人不是上一说话人 ⇒ 置信 0.8；
//! 4. [`Method::Same`]（同说话人互证）：候选含上一说话人且跨度内 ⇒ 置信 0.8；
//! 5. [`Method::Global`]（代词全局推断）：一段连续对白里已定说话人恰一人，
//!    其中含第一人称又未归属的引语归他 ⇒ 置信 0.7；
//! 6. [`Method::Llm`]：LLM 路，**不在本件**（在 `crate::tasks::overrides`）。
//!
//! - 窗口半径 / 跨度阈值（参照实现的 `WINDOW_CHARS` / `SAME_SPEAKER_GAP` / `QA_GAP`，
//!   参照实现里是环境变量可调的运行期参数，规格未给 Rust 侧的取值面）在 Rust 侧固化为
//!   常量（数值单源在 `kernel_schema::tuning`，本件只 `use`）。
//! - 参照实现的代词全局推断跑在主循环之前，其「已定说话人」来自上游预归属；Rust 侧
//!   没有上游预归属入参，故本件把它放在最后：先用本轮规则（候选 / 模式 / 问答 / 互证）
//!   产出说话人，再对仍未归属的第一人称引语做全局推断。
//! - 参照实现的第一人称词表（`storygen/textlexicon.py:49` 的 `FIRST_PERSON`）与说话动词表
//!   （`storygen/quote_attr.py:107` 的 `SPEECH_VERBS`）来自 Python 侧的词表模块；Rust
//!   工作区没有对应的词表 crate，故这两张判据表在本件内联（**不进公开面**）。

use kernel_schema::tuning::{
    BEAT_CHARS, BEAT_GAP_CHARS, CONF_CANDIDATE, CONF_GLOBAL, CONF_PATTERN, CONF_QA, CONF_SAME,
    HEAD_CHARS, NARRATIVE_CORE_WINDOW_CHARS, QA_GAP, SAME_SPEAKER_GAP, VERB_GAP,
};
use serde::{Deserialize, Serialize};

use narrative_primitives::textnorm::norm_index;

// 窗口半径 / 跨度阈值 / 归属置信度：数值单源在 `kernel_schema::tuning`

/// 说话动词表（判据表，不进公开面）。
///
/// 取自参照实现 `storygen/quote_attr.py:107-108` 的 `SPEECH_VERBS`（词面逐字照搬）。
const SPEECH_VERBS: [&str; 21] = [
    "说道",
    "问道",
    "答道",
    "笑道",
    "喝道",
    "叹道",
    "低声道",
    "轻声道",
    "怒道",
    "说",
    "道",
    "问",
    "答",
    "喊",
    "叫",
    "喝",
    "答话",
    "回话",
    "自语",
    "嘟囔",
    "怒吼",
];

/// 句读收尾字符（判据表，不进公开面）。
///
/// 取自参照实现 `storygen/quote_attr.py:117` 的 `_SENT_END`。
const SENT_END: [char; 11] = ['。', '！', '？', '!', '?', '\n', '”', '』', '」', '"', '\''];

/// 宾格标记（判据表，不进公开面）：「看着**乙**说」「冲向**丙**」里的趋向/注视标记。
///
/// 取自参照实现 `storygen/quote_attr.py:115` 的 `_OBJ_MARK` / `_OBJ_MARK_ANY`。
const OBJ_MARKS: [char; 4] = ['向', '着', '对', '给'];

/// 第一人称代词表（判据表，不进公开面）。
///
/// 取自参照实现 `storygen/textlexicon.py:49` 的 `FIRST_PERSON`（词面逐字照搬）。
const FIRST_PERSON: [&str; 6] = ["我", "我们", "咱们", "咱", "俺", "俺们"];

// 说话人归属方法的闭集：**全仓唯一定义点**。
//
// 六变体对应参照实现的六条归属路径（`storygen/quote_attr.py:224`、`:289`、`:295`、
// `:305`、`:314`、`:399`），落盘串取参照实现的既有串名。变体序 = 归属路序。
//
// 由 `kernel_schema::wire_closed_set!` 从一张表展开：`ALL` 与 `as_str` 出自同一张表，
// 落盘串不在闭集外另抄一份。
kernel_schema::wire_closed_set!(Method {
    Pattern => "speaker_pattern",
    Global => "global_pronoun",
    Qa => "qa_alternation",
    Same => "same_speaker",
    Candidate => "candidate_window",
    Llm => "llm",
});

/// 一段引语：正文 + 它在原文里的字节下标。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Quote {
    /// 引语正文。
    pub text: String,
    /// 引语在原文中的**字节**下标（`text` 的起点）。
    pub offset: usize,
}

/// 一条引语的说话人归属结论。
#[derive(Clone, Debug, PartialEq)]
pub struct Ownership {
    /// 对应的引语下标（[`Quote`] 在入参切片里的下标）。
    pub item: usize,
    /// 说话人姓名。
    pub speaker: String,
    /// 置信度（规则路按归属路取固定值，见模块文档的归属路表）。
    pub confidence: f64,
    /// 归属路。
    pub method: Method,
}

/// 同一说话人判定结论。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Verdict {
    /// 两条归属是否同指一个说话人。
    pub same: bool,
    /// 判定所依据的归属路（取 `a` 的归属路）。
    pub method: Method,
}

/// 原文的字符视图：字符下标 ↔ 字节下标互转，按字符区间切片。
///
/// 本件的窗口 / 跨度阈值都是「字数」口径（参照实现按字符计），而 [`Quote::offset`]
/// 是字节下标，故中间要过一层字符视图。
struct Chars<'a> {
    /// 原文。
    text: &'a str,
    /// 每个字符的字节下标 + 末尾哨兵（`text.len()`）。
    bounds: Vec<usize>,
}

impl<'a> Chars<'a> {
    /// 建视图：字符起点表 + 末尾哨兵。
    fn new(text: &'a str) -> Self {
        let mut bounds: Vec<usize> = text.char_indices().map(|(index, _)| index).collect();
        bounds.push(text.len());
        Self { text, bounds }
    }

    /// 字符数。
    fn len(&self) -> usize {
        self.bounds.len().saturating_sub(1)
    }

    /// 字符区间切片（越界自动夹到文本内）。
    fn slice(&self, start: usize, end: usize) -> &'a str {
        let last = self.len();
        let start = start.min(last);
        let end = end.min(last).max(start);
        &self.text[self.bounds[start]..self.bounds[end]]
    }

    /// 字节下标 → 字符下标（字节落在字符中间时取该字符的下标）。
    fn index_of(&self, byte: usize) -> usize {
        self.bounds
            .partition_point(|&bound| bound < byte)
            .min(self.len())
    }
}

/// 一个人的全部出现位置（原文字符下标）。
struct Hits {
    /// 人名（原文形态）。
    name: String,
    /// 人名的字符数（原文）。
    len: usize,
    /// 出现位置（原文字符下标，升序）。
    positions: Vec<usize>,
}

/// 一次提及（人名在原文里的一次出现）。
struct Mention {
    /// 人名。
    name: String,
    /// 是否落在引语内（引语内的人名是被谈论者，不是说话人）。
    in_quote: bool,
    /// 是否是「引出本引语」的动词主语。
    is_speaker: bool,
}

/// 一条引语的上下文（提及、候选、归属）。
struct Context {
    /// 引语在入参切片里的下标。
    index: usize,
    /// 引语起点的字符下标。
    start: usize,
    /// 引语终点的字符下标（半开）。
    end: usize,
    /// 窗口内的全部提及。
    mentions: Vec<Mention>,
    /// 候选说话人（窗口内提及 ∩ 非引语内 ∧ 引语内没被谈论过的人）。
    candidates: Vec<String>,
    /// 引语是否以问号收尾。
    question: bool,
    /// 引语内是否出现第一人称代词。
    first_person: bool,
}

/// 一条引语的归属结果。
#[derive(Clone, Debug)]
struct Assigned {
    /// 说话人姓名。
    speaker: String,
    /// 置信度。
    confidence: f64,
    /// 归属路。
    method: Method,
}

/// 规则路归属：说话人模式、候选窗口、代词全局推断、同说话人互证、问答轮替。
///
/// **零 LLM**：本函数不发任何请求，签名里也没有端口入参（LLM 路在
/// `crate::tasks::overrides::attribute_speakers_batch`）。
///
/// 返回值里**只有已归属的引语**：未定归属不是错误，也不进返回值（返回空向量即
/// 「这一批没有一条能定归属」）。`Ownership::item` 给出它对应入参里的哪一条引语。
///
/// 纯函数：同一组入参两次调用逐字段相等（不读环境变量、不读全局状态、不读时钟）。
#[must_use]
pub fn attribute_quotes(items: &[Quote], persons: &[String], text: &str) -> Vec<Ownership> {
    let chars = Chars::new(text);
    let hits = person_hits(persons, text, &chars);
    let mut ctxs: Vec<Context> = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        ctxs.push(build_ctx(index, item, &hits, &chars, persons));
    }
    // 文档序（稳定）：链式规则与代词全局推断都按文档序走。
    let mut order: Vec<usize> = (0..ctxs.len()).collect();
    order.sort_by_key(|&index| (ctxs[index].start, index));
    let mut assigned: Vec<Option<Assigned>> = vec![None; ctxs.len()];
    assign_by_window(&ctxs, &mut assigned);
    assign_by_chain(&ctxs, &order, &mut assigned);
    assign_by_pronoun(&ctxs, &order, &mut assigned);
    let mut out: Vec<Ownership> = Vec::new();
    for (index, ctx) in ctxs.iter().enumerate() {
        let Some(hit) = &assigned[index] else {
            continue;
        };
        out.push(Ownership {
            item: ctx.index,
            speaker: hit.speaker.clone(),
            confidence: hit.confidence,
            method: hit.method,
        });
    }
    out
}

/// 同一说话人判定：两条归属是不是同一个人说的。
///
/// 判定面：说话人姓名逐字相同且非空 ⇒ [`Verdict::same`] 为真；任一侧未归属
/// （说话人为空）⇒ 判否（没有信息就不给结论，不猜）。
///
/// [`Verdict::method`] 取 `a` 的归属路（判定所依据的证据面）；本函数是纯函数，
/// 同一对入参两次调用返回值逐字段相等。
#[must_use]
pub fn same_speaker(a: &Ownership, b: &Ownership) -> Verdict {
    Verdict {
        same: !a.speaker.is_empty() && a.speaker == b.speaker,
        method: a.method,
    }
}

/// 建一条引语的上下文：窗口内的提及、候选、问句与第一人称标记。
fn build_ctx(
    index: usize,
    item: &Quote,
    hits: &[Hits],
    chars: &Chars<'_>,
    persons: &[String],
) -> Context {
    let start = chars.index_of(item.offset);
    let end = start + item.text.chars().count();
    let low = start.saturating_sub(NARRATIVE_CORE_WINDOW_CHARS);
    let high = chars.len().min(end + NARRATIVE_CORE_WINDOW_CHARS);
    let mut mentions: Vec<Mention> = Vec::new();
    for hit in hits {
        for &pos in &hit.positions {
            if pos < low || pos >= high {
                continue;
            }
            let in_quote = pos >= start && pos < end;
            let is_speaker =
                !in_quote && by_speaker_pattern(chars, pos, hit.len, start, end, persons);
            mentions.push(Mention {
                name: hit.name.clone(),
                in_quote,
                is_speaker,
            });
        }
    }
    // 引语内被谈论的人整人排除（参照实现 `storygen/quote_attr.py:94-99`）：
    // 引语里被谈起的名字更可能是被谈论者而不是说话人，这是刻意的保守偏置。
    let talked: Vec<String> = mentions
        .iter()
        .filter(|mention| mention.in_quote)
        .map(|mention| mention.name.clone())
        .collect();
    let mut candidates: Vec<String> = Vec::new();
    for mention in &mentions {
        if mention.in_quote || talked.iter().any(|name| name == &mention.name) {
            continue;
        }
        if candidates.iter().any(|name| name == &mention.name) {
            continue;
        }
        candidates.push(mention.name.clone());
    }
    Context {
        index,
        start,
        end,
        mentions,
        candidates,
        question: ends_with_question(&item.text),
        first_person: is_first_person(&item.text),
    }
}

/// 硬规则归属：候选窗口唯一 ⇒ 候选路；引出引语的动词主语唯一 ⇒ 说话人模式路。
///
/// 判据取自参照实现 `storygen/quote_attr.py:286-296`（候选唯一在前、模式唯一在后）。
fn assign_by_window(ctxs: &[Context], assigned: &mut [Option<Assigned>]) {
    for (index, ctx) in ctxs.iter().enumerate() {
        if ctx.candidates.len() == 1 {
            assigned[index] = Some(Assigned {
                speaker: ctx.candidates[0].clone(),
                confidence: CONF_CANDIDATE,
                method: Method::Candidate,
            });
            continue;
        }
        let speakers: Vec<&str> = ctx
            .mentions
            .iter()
            .filter(|mention| mention.is_speaker)
            .map(|mention| mention.name.as_str())
            .collect();
        if speakers.len() == 1 {
            assigned[index] = Some(Assigned {
                speaker: speakers[0].to_string(),
                confidence: CONF_PATTERN,
                method: Method::Pattern,
            });
        }
    }
}

/// 链式归属：问答轮替与同说话人互证。
///
/// 判据取自参照实现 `storygen/quote_attr.py:297-315`：链上只记**已归属**的引语
/// （未归属的引语只推进「上一句是不是问句」，不推进「上一说话人」）。
fn assign_by_chain(ctxs: &[Context], order: &[usize], assigned: &mut [Option<Assigned>]) {
    let mut last_speaker: Option<String> = None;
    let mut last_end: usize = 0;
    let mut prev_question = false;
    for &index in order {
        let ctx = &ctxs[index];
        if assigned[index].is_none() {
            let gap = ctx.start.saturating_sub(last_end);
            let other_count = ctx
                .candidates
                .iter()
                .filter(|name| Some(name.as_str()) != last_speaker.as_deref())
                .count();
            let qa_ok = prev_question
                && last_speaker.is_some()
                && !ctx.candidates.is_empty()
                && gap <= QA_GAP
                && other_count == 1;
            if qa_ok {
                let speaker = ctx
                    .candidates
                    .iter()
                    .find(|name| Some(name.as_str()) != last_speaker.as_deref())
                    .cloned()
                    .unwrap_or_default();
                assigned[index] = Some(Assigned {
                    speaker,
                    confidence: CONF_QA,
                    method: Method::Qa,
                });
            } else {
                let same_ok = last_speaker.is_some()
                    && ctx
                        .candidates
                        .iter()
                        .any(|name| Some(name.as_str()) == last_speaker.as_deref())
                    && gap <= SAME_SPEAKER_GAP
                    && !ctx.mentions.iter().any(|mention| {
                        mention.is_speaker && Some(mention.name.as_str()) != last_speaker.as_deref()
                    });
                if same_ok {
                    assigned[index] = Some(Assigned {
                        speaker: last_speaker.clone().unwrap_or_default(),
                        confidence: CONF_SAME,
                        method: Method::Same,
                    });
                }
            }
        }
        // 链更新：已归属的引语推进「上一说话人」；未归属的只推进「上一句是不是问句」。
        if let Some(hit) = &assigned[index] {
            last_speaker = Some(hit.speaker.clone());
            last_end = ctx.end;
        }
        prev_question = ctx.question;
    }
}

/// 代词全局推断：一段连续对白里已定说话人恰一人时，含第一人称的未归属引语归他。
///
/// 判据取自参照实现 `storygen/quote_attr.py:201-227` 的 `global_pronoun_inference`
/// （一段对白 = 相邻引语间隔 ≤ [`SAME_SPEAKER_GAP`]）。
fn assign_by_pronoun(ctxs: &[Context], order: &[usize], assigned: &mut [Option<Assigned>]) {
    if order.is_empty() {
        return;
    }
    let mut burst_start = 0usize;
    for (position, window) in order.array_windows::<2>().enumerate() {
        let (left, right) = (window[0], window[1]);
        let gap = ctxs[right].start.saturating_sub(ctxs[left].end);
        if gap > SAME_SPEAKER_GAP {
            apply_pronoun_burst(ctxs, &order[burst_start..=position], assigned);
            burst_start = position + 1;
        }
    }
    apply_pronoun_burst(ctxs, &order[burst_start..], assigned);
}

/// 把一段对白里未归属的第一人称引语归给该段唯一的已定说话人。
fn apply_pronoun_burst(ctxs: &[Context], burst: &[usize], assigned: &mut [Option<Assigned>]) {
    let mut named: Vec<String> = Vec::new();
    for &index in burst {
        if let Some(hit) = &assigned[index]
            && !named.contains(&hit.speaker)
        {
            named.push(hit.speaker.clone());
        }
    }
    if named.len() != 1 {
        return;
    }
    let speaker = named[0].clone();
    for &index in burst {
        if assigned[index].is_none() && ctxs[index].first_person {
            assigned[index] = Some(Assigned {
                speaker: speaker.clone(),
                confidence: CONF_GLOBAL,
                method: Method::Global,
            });
        }
    }
}

/// 人名在原文里的全部出现位置（字符下标）。
///
/// 匹配经 `norm_index` 规范化（标点 / 空白不参与），故「张 三」与「张三」同形；
/// 这是本件唯一的文本匹配实现（不写第二份规范化）。
fn person_hits(persons: &[String], text: &str, chars: &Chars<'_>) -> Vec<Hits> {
    let (norm_text, norm_offsets) = norm_index(text);
    let norm_chars: Vec<char> = norm_text.chars().collect();
    let mut out: Vec<Hits> = Vec::new();
    for person in persons {
        let name = person.as_str();
        // 参照实现 `storygen/quote_attr.py:175`：空名与单字名不作提及（漏判方向安全）。
        if name.chars().count() < 2 {
            continue;
        }
        if out.iter().any(|hit| hit.name == name) {
            continue;
        }
        let norm_name: Vec<char> = norm_index(name).0.chars().collect();
        if norm_name.is_empty() {
            continue;
        }
        let mut positions: Vec<usize> = Vec::new();
        for (start, window) in norm_chars.windows(norm_name.len()).enumerate() {
            if window != norm_name.as_slice() {
                continue;
            }
            let Some(byte) = norm_offsets.get(start).copied() else {
                continue;
            };
            positions.push(chars.index_of(byte));
        }
        out.push(Hits {
            name: name.to_string(),
            len: name.chars().count(),
            positions,
        });
    }
    out
}

/// 这个提及是不是「引出本引语」的动词主语（说话人模式判据）。
///
/// 判据取自参照实现 `storygen/quote_attr.py:120-158` 的 `_by_speaker_pattern`：
///
/// - **句首主语**：名字前是句读 / 换行 / 收尾，且名字后紧跟说话动词（`甲说：「…」`）；
/// - **后置主语**：`「…」甲说`（引语结束后紧接名字 + 动词）；
/// - **动作小拍容错**：名字与动词之间夹 ≤ 6 字的动作小拍（`李四拱手答道`）；
/// - **宾格排除**：名字前 4 字里出现 `看着` / `望着` / `对着` 等宾格标记一律不算。
fn by_speaker_pattern(
    chars: &Chars<'_>,
    pos: usize,
    name_len: usize,
    qs: usize,
    qe: usize,
    persons: &[String],
) -> bool {
    let name_end = pos + name_len;
    let tail = chars.slice(name_end, name_end + HEAD_CHARS);
    let mut verb_end = name_end;
    if !SPEECH_VERBS.iter().any(|verb| tail.starts_with(*verb)) {
        // 动作小拍容错：名字与动词之间夹一小拍动作（参照实现 `:138-151`）。
        let beat = chars.slice(name_end, name_end + BEAT_CHARS);
        let mut best: Option<(usize, &str)> = None;
        for verb in SPEECH_VERBS {
            let Some(byte) = beat.find(verb) else {
                continue;
            };
            let char_index = beat[..byte].chars().count();
            best = Some(match best {
                None => (char_index, verb),
                Some((index, _current)) if char_index < index => (char_index, verb),
                Some((index, current))
                    if char_index == index && verb.chars().count() > current.chars().count() =>
                {
                    (char_index, verb)
                }
                Some(current) => current,
            });
        }
        let Some((verb_index, verb)) = best else {
            return false;
        };
        let gap_text = chars.slice(name_end, name_end + verb_index);
        if gap_text.is_empty() || gap_text.chars().count() > BEAT_GAP_CHARS {
            return false;
        }
        if contains_obj_mark(gap_text) {
            return false;
        }
        if persons
            .iter()
            .any(|person| !person.is_empty() && gap_text.contains(person.as_str()))
        {
            return false;
        }
        if gap_text.chars().any(|ch| SENT_END.contains(&ch)) {
            return false;
        }
        verb_end = name_end + verb_index + verb.chars().count();
    }
    let before = chars.slice(pos.saturating_sub(HEAD_CHARS), pos);
    if has_obj_mark_tail(before) {
        return false;
    }
    let head_ok = before
        .chars()
        .next_back()
        .is_none_or(|ch| SENT_END.contains(&ch) || ch == ',');
    let after_quote = pos >= qe && pos - qe <= VERB_GAP;
    let before_quote = head_ok && qs >= verb_end && qs - verb_end <= VERB_GAP;
    before_quote || after_quote
}

/// 文本里是否出现「汉字 + 宾格标记」（`看着乙` / `冲向丙`）。
fn contains_obj_mark(text: &str) -> bool {
    text.chars()
        .zip(text.chars().skip(1))
        .any(|(prev, next)| is_cjk(prev) && OBJ_MARKS.contains(&next))
}

/// 文本是否以「汉字 + 宾格标记」收尾（名字紧跟在宾格标记之后 ⇒ 是宾语不是主语）。
fn has_obj_mark_tail(text: &str) -> bool {
    let mut chars = text.chars().rev();
    let Some(mark) = chars.next() else {
        return false;
    };
    if !OBJ_MARKS.contains(&mark) {
        return false;
    }
    chars.next().is_some_and(is_cjk)
}

/// CJK 统一表意文字区段（U+4E00..=U+9FFF）。
fn is_cjk(ch: char) -> bool {
    ('\u{4e00}'..='\u{9fff}').contains(&ch)
}

/// 引语是否以问号收尾（尾随的收尾引号与空白不算内容）。
fn ends_with_question(text: &str) -> bool {
    let core = text.trim_end_matches(|ch: char| {
        ch.is_whitespace()
            || matches!(
                ch,
                '」' | '”' | '』' | ')' | '）' | '］' | '】' | '"' | '\''
            )
    });
    core.ends_with('?') || core.ends_with('？')
}

/// 引语内是否出现第一人称代词。
fn is_first_person(text: &str) -> bool {
    FIRST_PERSON.iter().any(|word| text.contains(*word))
}
