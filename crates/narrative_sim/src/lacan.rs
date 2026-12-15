//! 拉康三界、创伤核与初级过程的两件纯规则（凝缩 / 移置）。
//!
//! 层级：S6（sim 子包）。零 LLM、零 IO 在本模块是**签名事实**：四个函数都没有端口泛型参、
//! 没有 `async`、没有 `Path`，因此凝缩 / 移置不可能在编译期接上任何 LLM 端口。
//!
//! 具象化意象（LLM 位点 `lacan.primary_image`，即 `Model::LacanPrimaryImage`）走
//! `narrative_core::tasks::overrides::run_task(..)`，任务注册表是 `IndexMap<Model, Handler>`，
//! 漏登记一个 kind 由 `assert_eq!(table.len(), Model::ALL.len())` 在测试期抓住。该位点**不在
//! 本模块的函数面上**（规格的函数签名只列四件纯规则），故本模块不 `use` `run_task`、不自建
//! `Model` 闭集、也不另建任务注册表。
//!
//! 错误面：§3.2.1 表二无 `lacan` 行 ⇒ 四个函数都不返回 `Result`。

use std::fmt::Write as _;

use kernel_schema::tuning::{KEY_WIDTH, MIN_MATERIAL, PIECE_WIDTH, SHIFT_LIMIT};

/// 移置的段界：标点即「直指段」与「谓述段」的分界（空白另由 `char::is_whitespace` 判）。
const SEGMENT_ENDS: &[char] = &[
    '，', '。', '；', '：', '、', ',', '.', ';', ':', '!', '?', '！', '？', '\n',
];

/// 谓述起点的虚词（**闭类**：语法虚词，枚举得完，不是内容词表）。
const PREDICATE_MARKS: &[char] = &[
    '在', '把', '将', '向', '从', '给', '对', '和', '与', '跟', '被', '让', '使', '于', '为', '的',
    '了', '是',
];

/// 拉康三界。
///
/// 三界各是一个条目表：象征界（语言已确立、可直叙）、想象界（误认层、带标注的存疑表述）、
/// 实在界（未能象征化的剩余，即创伤核的原料）。字段面逐字取规格 §3 的类型面。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Orders {
    /// 象征界条目。
    pub symbolic: Vec<String>,
    /// 想象界条目。
    pub imaginary: Vec<String>,
    /// 实在界条目。
    pub real: Vec<String>,
}

/// 三界分捡：把条目按**记法**分到象征 / 想象 / 实在三界。
///
/// 判定序（先标注、后关系、余者归实在），三条都是结构规则，不含内容词表：
///
/// 1. 带标注——圆括注（`(` / `（`）或冒号（`:` / `：`）⇒ **想象界**：对应 python 的
///    `(存疑)` 与 `移情:` 两种记法（`storygen/sim/lacan.py:39-40`、`:58-59`），标注即
///    「叙述者不可当真」的标记；
/// 2. 带关系记法——`->` / `→` 箭头或 `[...]` 位势方括号 ⇒ **象征界**：对应 python 的
///    `subject-predicate->object` 与 `位势[...]`（`storygen/sim/lacan.py:34-49`）；
/// 3. 其余 ⇒ **实在界**：抵抗象征化的剩余。
///
/// 空白条目（trim 后为空）跳过，不占任何一界。
pub fn build_three_orders(items: &[String]) -> Orders {
    let mut orders = Orders::default();
    for raw in items {
        let item = raw.trim();
        if item.is_empty() {
            continue;
        }
        if is_annotated(item) {
            orders.imaginary.push(String::from(item));
        } else if is_relation(item) {
            orders.symbolic.push(String::from(item));
        } else {
            orders.real.push(String::from(item));
        }
    }
    orders
}

/// 创伤核：实在界的条目即「抗拒象征化」的暗核原料。
///
/// 回退链（同 python `secret > 无意识首条 > 核心冲突`，`storygen/sim/lacan.py:63-83`）：
/// 实在界非空 ⇒ 实在界（保序去重）；实在界为空 ⇒ 想象界首条（最接近暗核的带标注表述）；
/// 两界皆空 ⇒ 空表。
pub fn trauma_kernel(orders: &Orders) -> Vec<String> {
    let kernel = dedup(&orders.real);
    if let Some(first) = orders.imaginary.first()
        && kernel.is_empty()
    {
        return vec![first.clone()];
    }
    kernel
}

/// 凝缩（纯规则，零 LLM）：多条素材压成一条关键词核。
///
/// 逐条按输入序：trim 后不足 `MIN_MATERIAL` 个字符的素材丢弃；取首 `KEY_WIDTH` 个字符
/// 作去重键（键已出现即跳过，保序去重）；取首 `PIECE_WIDTH` 个字符作片段，用 `、` 拼接
/// 进同一个 `String`（不产生中间 `String`）。
pub fn condense(items: &[String]) -> String {
    let mut keys: Vec<String> = Vec::new();
    let mut out = String::new();
    for raw in items {
        let text = raw.trim();
        if text.chars().count() < MIN_MATERIAL {
            continue;
        }
        let key: String = text.chars().take(KEY_WIDTH).collect();
        if keys.contains(&key) {
            continue;
        }
        keys.push(key);
        let piece: String = text.chars().take(PIECE_WIDTH).collect();
        if !out.is_empty() {
            out.push('、');
        }
        let _ = write!(out, "{piece}");
    }
    out
}

/// 移置（纯规则，零 LLM）：情感从真对象移到安全载体——句面不再点名真对象。
///
/// 规则（结构判定，不含内容词表）：
///
/// 1. `item` trim 后为空 ⇒ 返回空串；
/// 2. 「直指段」= 句首到**首个虚词 / 标点 / 空白**之前的那一段（`PREDICATE_MARKS` /
///    `SEGMENT_ENDS`）；无分隔符时整句都是直指段；
/// 3. `onto` 非空且直指段非空 ⇒ 用 `onto` 顶替直指段，剩余部分原样保留；否则原样保留；
/// 4. 结果按 `SHIFT_LIMIT` 个字符截断（python `t[:60]`，`storygen/sim/lacan.py:116`）。
pub fn displace(item: &str, onto: &str) -> String {
    let text = item.trim();
    if text.is_empty() {
        return String::new();
    }
    let mut head_end = text.len();
    for (idx, ch) in text.char_indices() {
        if ch.is_whitespace() || SEGMENT_ENDS.contains(&ch) || PREDICATE_MARKS.contains(&ch) {
            head_end = idx;
            break;
        }
    }
    let head = &text[..head_end];
    let rest = &text[head_end..];
    let mut out = String::with_capacity(text.len());
    if onto.is_empty() || head.is_empty() {
        let _ = write!(out, "{text}");
    } else {
        let _ = write!(out, "{onto}{rest}");
    }
    if out.chars().count() > SHIFT_LIMIT {
        out = out.chars().take(SHIFT_LIMIT).collect();
    }
    out
}

/// 标注记法：圆括注或冒号（「存疑」「移情」两族记法的结构形式）。
fn is_annotated(item: &str) -> bool {
    item.contains('(') || item.contains('（') || item.contains(':') || item.contains('：')
}

/// 关系记法：箭头（`subject-predicate->object`）或方括号（位势记法）。
fn is_relation(item: &str) -> bool {
    item.contains("->") || item.contains('→') || item.contains('[') || item.contains('［')
}

/// 保序去重（条目数是个位数，线性查重即可，不引索引结构）。
fn dedup(items: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(items.len());
    for item in items {
        if !out.contains(item) {
            out.push(item.clone());
        }
    }
    out
}
