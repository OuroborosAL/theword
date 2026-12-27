//! 解析原语：置信解析单源 + 文本容错 + JSON 抢救（`llm_client` 的第 1 号模块）。
//!
//! 叶子模块：零 IO、零状态、零账本、零模块级 `static`、零词表（本文件内**不出现任何词条
//! 清单常量**——只产结构与数值，§2.6(d)）。
//!
//! 错误面：本模块**不新立错误枚举**——置信解析的失败以 `default` 表达，抢救的失败以
//! `None` 表达，两个出口都可判别且不 `Err`（规格 §3 `parse.rs` 错误面）。
//!
//! 本模块不定义任何 `pub struct` / `pub enum`：产出的都是值或切片。

use serde_json::Value;

/// 置信解析单源：从 `raw` 解析置信度；解析不出或值非有限时回 `default`。
///
/// 全仓只有这一处解析置信度（§6.2「置信解析单源」）。口径照参照实现
/// `decon/parse.py:47–68`：
///
/// - `0` 就是 `0`——缺省只给「缺失 / 坏值」，不把 `0` 抬成缺省；
/// - 非数值串（坏值）与非有限值（`NaN` / `inf`）一律回缺省，不崩、不静默；
/// - 数值通路**不钳制**到 `[0, 1]`（钳制是判定面的冻结口径，不随本单源外溢）。
///
/// 首尾空白按容错剥掉（`decon/parse.py` 的 `float()` 同样容忍首尾空白）。
pub fn conf_of(raw: &str, default: f64) -> f64 {
    let Ok(value) = raw.trim().parse::<f64>() else {
        // 解析不出（缺失 / 坏值）⇒ 回缺省。
        return default;
    };
    if value.is_finite() { value } else { default }
}

/// 文本容错：剥 markdown 代码围栏（``` / ```json），只留 JSON 本体。
///
/// 围栏不成对时按原样返回（不吞内容）。
///
/// 口径：
///
/// - 围栏可以出现在正文任意位置（LLM 常先给一句正文再给围栏），取**第一处**围栏标记；
/// - 开围栏那一行的信息串（如 `json`）不算正文，正文从开围栏行的下一行起算；
/// - 只有开围栏没有闭围栏（围栏不成对）⇒ 原样返回整段文本，一个字符都不吞；
/// - 整段没有围栏 ⇒ 正文就是整段（只剥首尾空白）。
pub fn strip_fence(text: &str) -> &str {
    // 无围栏 ⇒ 正文即整段（剥首尾空白）。
    let Some(open) = text.find("```") else {
        return text.trim();
    };
    // 开围栏行结束（信息串行）之后的下一行才是正文起处。
    let after = open + 3;
    let Some(rel_newline) = text[after..].find('\n') else {
        // 开围栏后没有换行 ⇒ 没有正文 ⇒ 围栏不成对，原样返回。
        return text;
    };
    let body_start = after + rel_newline + 1;
    // 取最后一个闭围栏：避免 JSON 字符串内部含有字面 ``` 时被提前截断。
    let Some(rel_close) = text[body_start..].rfind("```") else {
        return text;
    };
    text[body_start..body_start + rel_close].trim()
}

/// 提示词骨架行集合：提示词字面的「可复读行」——**非空行**，去首尾空白后
/// **字节长度 ≥ 4**。
///
/// **零词表**：判据只有形态（行边界 + 长度下限），不含任何具体串；
/// 骨架行集合**由提示词字面现算**，不维护平行清单（平行清单必然与提示词漂移）。
pub fn skeleton_lines(prompt: &str) -> Vec<&str> {
    prompt
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && line.len() >= 4)
        .collect()
}

/// 回包是否**整行**复读了提示词的骨架行。
///
/// 判据：回包按行切开，逐行去首尾空白后命中 [`skeleton_lines`] 的集合。
/// 只认**整行命中**——模型改写过、截断过、拼错过的行不算（宁可漏判，不误伤）。
pub fn has_prompt_echo(reply: &str, prompt: &str) -> bool {
    let skeleton = skeleton_lines(prompt);
    if skeleton.is_empty() {
        return false;
    }
    reply
        .lines()
        .map(str::trim)
        .any(|line| !line.is_empty() && skeleton.contains(&line))
}

/// 剥除提示词复读：**只保留 JSON 载荷**——回包里**第一个 `{`** 到
/// **最后一个 `}`** 之间的字节；该字节必须能解析成 JSON，否则返回 `None`。
///
/// **本原语不看提示词**：载荷边界由「本仓提示词字面不含花括号」这一性质
/// 保证——`decon::core::prompts` 用编译期断言钉住它（十二份字面逐份零
/// `{` / `}`）。剥除只动框架，不动载荷内容。
pub fn strip_prompt_echo(reply: &str) -> Option<&str> {
    let start = reply.find('{')?;
    let end = reply.rfind('}')?;
    if end < start {
        return None;
    }
    let payload = &reply[start..=end];
    serde_json::from_str::<Value>(payload).ok().map(|_| payload)
}

/// JSON 抢救原语：从截断文本里抢救出可解析的 JSON 前缀。
///
/// 抢救不出返回 `None`；本模块**不**判断截断是否可接受（判定在 `jsonsafe`）。
///
/// - 根值闭合（正文后面还挂着垃圾或半截）⇒ 交出根值那一段，后缀截掉（同参照实现的
///   「根闭合(后缀垃圾截掉)」口径）；
/// - 根值没闭合（真截断）⇒ 从后往前取最后一个已经闭合的**嵌套完整值**交出
///   （同参照实现「从后往前试切」的取向）；
/// - 括号错配 / 没有 JSON 段 ⇒ `None`（同参照实现的 `salvage_failed` 口径）。
///
/// 交出的片段一定是可解析的 JSON（每次交出前都过一次 `serde_json` 复核），消费方
/// （`jsonsafe`）拿到的不是半截文本。
pub fn salvage_truncated_json(text: &str) -> Option<&str> {
    // JSON 段起点：首个 '{' 或 '['（取两者在前者，同参照实现 `decon/parse.py:388`）。
    let start = [text.find('{'), text.find('[')]
        .into_iter()
        .flatten()
        .min()?;
    let region = &text[start..];

    let cuts = scan(region.as_bytes());

    // 根值闭合 ⇒ 交出根值那一段（后缀截掉）。
    if let Some(end) = cuts.root_end {
        let candidate = &region[..end];
        return serde_json::from_str::<Value>(candidate)
            .ok()
            .map(|_| candidate);
    }

    // 根值没闭合（真截断）⇒ 从后往前取最后一个已经闭合的嵌套完整值。
    for (from, to) in cuts.nested.iter().rev() {
        let candidate = &region[*from..*to];
        if serde_json::from_str::<Value>(candidate).is_ok() {
            return Some(candidate);
        }
    }
    None
}

/// 结构扫描的切点集合（私有中间件，不进公开面）。
#[derive(Default)]
struct Cuts {
    /// 根值闭合处的字节偏移（相对 JSON 段起点，左闭右开）。
    root_end: Option<usize>,
    /// 已经闭合的嵌套完整值的字节跨度（相对 JSON 段起点，左闭右开）。
    nested: Vec<(usize, usize)>,
}

/// 括号栈的一层：值的起点字节偏移 + 期望的闭合字节。
type Frame = (usize, u8);

/// 取开括号对应的闭括号字节。
fn closer_of(open: u8) -> u8 {
    match open {
        b'{' => b'}',
        b'[' => b']',
        _ => 0,
    }
}

/// 结构扫描：在 JSON 段里找「根值闭合处」与「已经闭合的嵌套完整值」。
///
/// 扫描是**成对扫描**：相邻字节对用 `array_windows::<2>()` 取，字符串里的转义判定只看
/// 相邻对（前一个字节是不是有效转义的反斜杠），不手写下标（§9.1 / `RUST-FEATURES.md`）。
///
/// 括号错配 ⇒ 交空结果（不可解析的文本不抢救，同参照实现的 `salvage_failed` 口径）。
fn scan(bytes: &[u8]) -> Cuts {
    let mut cuts = Cuts::default();
    // 段首字节必是 '{' 或 '['（调用方已定位 JSON 段起点）。
    if bytes.is_empty() || !matches!(bytes[0], b'{' | b'[') {
        return cuts;
    }

    let mut stack: Vec<Frame> = Vec::new();
    stack.push((0, closer_of(bytes[0])));
    let mut in_string = false;
    // 以「前一字节」结尾的连续反斜杠计数（奇数 ⇒ 前一字节转义了当前字节）。
    let mut backslash_run: usize = 0;
    // 当前字节在段内的偏移（`array_windows` 的首对里，前一字节是段首字节）。
    let mut idx: usize = 0;

    for window in bytes.array_windows::<2>() {
        let (prev, cur) = (window[0], window[1]);
        idx += 1;

        if in_string {
            // 当前字节被转义 ⇒ 不是字符串的结束引号。
            let escaped = prev == b'\\' && backslash_run % 2 == 1;
            if !escaped && cur == b'"' {
                in_string = false;
            }
        } else {
            match cur {
                b'"' => in_string = true,
                b'{' | b'[' => stack.push((idx, closer_of(cur))),
                b'}' | b']' => {
                    // 括号错配（栈空或对不上）⇒ 不可解析，整段放弃。
                    let Some((from, expect)) = stack.pop() else {
                        return Cuts::default();
                    };
                    if expect != cur {
                        return Cuts::default();
                    }
                    if stack.is_empty() {
                        // 根值闭合 ⇒ 后缀截掉（参照实现同口径）。
                        cuts.root_end = Some(idx + 1);
                        return cuts;
                    }
                    cuts.nested.push((from, idx + 1));
                }
                _ => {}
            }
        }

        // 连续反斜杠计数推进到以当前字节结尾。
        backslash_run = if cur == b'\\' { backslash_run + 1 } else { 0 };
    }
    cuts
}
