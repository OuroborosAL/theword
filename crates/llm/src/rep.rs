//! 复读熔断与思考段剥除：纯字符串面，零 IO、零状态、零账本。
//!
//! 参照实现锚点：`decon/rep.py:24-27`（常量字面）、`decon/rep.py:37-55`
//! （`strip_think`）、`decon/rep.py:53-97`（纯函数 `find_cycle` + 状态机
//! `RepGuard`）。搬运法：算法零改动，只把 Python 的**字符**下标语义原样搬成
//! Rust 的字符下标语义（尾窗 48 **字**、推进步长 512 **字**，都按字不按字节）。
//!
//! 零词表：本模块不持任何词条清单（§2.6(d)）——熔断判据只按字符串形态算。
//!
//! 错误面：本模块**无**独立错误枚举——熔断是值（`Option<String>`）不是失败；
//! 断流保前缀由调用点决定，不 `Err`（§3 `rep.rs` 错误面）。

#![forbid(unsafe_code)]

use core::fmt::Write;

use kernel::schema::tuning::{REP_FIRST_DEFAULT, REP_MIN_COUNT, REP_STEP, REP_WINDOW};

/// 思考段开标签。
const THINK_OPEN: &str = "<think>";

/// 思考段闭标签。
const THINK_CLOSE: &str = "</think>";

/// 复读熔断状态机：单次调用内的检测状态（首检点 / 推进点 / 已熔断）。
///
/// 字段面总纲未固定（附录 §6 第 6 条）⇒ 本实现按**最小面**落定为两个字段：
///
/// - `next_check` —— 下一检查点（字符数）：构造时是首检点，每次未命中的检查后
///   按推进步长后移（首检点 / 推进点合一）；
/// - `tripped` —— 已熔断的尾窗（`Some` 即锁死本状态机，重复调用返回同一结果）。
///
/// 参照实现 `decon/rep.py:80-97`（`RepGuard`）另有第三个字段 `checks`（已检查
/// 次数），该计数在参照实现里是给账本对账用的；本 crate 零账本（§1.6 边界 3），
/// 按最小面不承载它。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Guard {
    /// 下一检查点（字符数）。
    next_check: usize,
    /// 已熔断的尾窗（`Some` ⇒ 本状态机已锁死）。
    tripped: Option<String>,
}

impl Guard {
    /// 构造；`rep_first` 为 `None` ⇒ 用缺省首检点。
    ///
    /// `rep_first` 为 `Some(0)` 时同样落缺省：参照实现 `decon/rep.py:81` 写的是
    /// `rep_first or REP_FIRST_DEFAULT`，`None` 与 `0` 都落缺省首检点。
    pub fn new(rep_first: Option<usize>) -> Self {
        let next_check = match rep_first {
            Some(v) if v > 0 => v,
            _ => REP_FIRST_DEFAULT,
        };
        Guard {
            next_check,
            tripped: None,
        }
    }

    /// 每收到一个增量分片后调用一次；命中复读 ⇒ 返回熔断尾窗并锁死本状态机；
    /// 未命中 ⇒ `None`（并把下一检查点按推进量后移）。
    ///
    /// `check` 自含阈值门（未到检查点直接 `None`，与参照实现「`len(joined) >= nxt`
    /// 才检查」同义）；熔断后不再推进检查点。
    ///
    /// 熔断是**值**（`Option<String>`）不是失败：本模块无独立错误枚举，
    /// 断流保前缀由调用点决定，不 `Err`。
    pub fn check(&mut self, joined: &str) -> Option<String> {
        if let Some(window) = &self.tripped {
            return Some(window.clone());
        }
        let len = joined.chars().count();
        if len < self.next_check {
            return None;
        }
        match find_cycle(joined) {
            Some(window) => {
                self.tripped = Some(window.clone());
                Some(window)
            }
            None => {
                self.next_check = len.saturating_add(REP_STEP);
                None
            }
        }
    }
}

/// 思考段剥除：闭合标签在 ⇒ 剥除全部思考段（前后文保留）；
/// 开标签在而闭合标签不在（响应被截断）⇒ 只留开标签前缀，舍弃开标签起的思考段。
///
/// 全仓唯一定义点（§12.6 判据：全仓 `strip_think` 的定义点命中数 = 1）。
///
/// 参照实现 `decon/rep.py:37-55`（`strip_think`）逐行照搬：
///
/// - 无开标签 ⇒ 原样返回；
/// - 有闭标签 ⇒ 逐段剥除 `<think>…</think>` 连同闭标签后的空白
///   （参照实现的正则 `<think>.*?</think>\s*`，`\s*` 吃闭标签后的空白）；
/// - 只有开标签（响应被截断）⇒ 保留开标签之前的前缀并去空白，整串皆思考段时
///   返回空串（参照实现 B7-1 修掉的旧病：截断思考段垃圾原样喂下游）。
pub fn strip_think(text: &str) -> String {
    // 已是合法 JSON ⇒ 不改写。字符串字段里的 <think> 标签不是思考段包装。
    if serde_json::from_str::<serde_json::Value>(text.trim()).is_ok() {
        return text.to_string();
    }
    if !text.contains(THINK_OPEN) {
        return text.to_string();
    }
    if !text.contains(THINK_CLOSE) {
        // 响应被截断：开标签起的思考段整段舍弃，只留前缀。
        let Some((head, _)) = text.split_once(THINK_OPEN) else {
            return text.to_string();
        };
        return head.trim().to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    loop {
        let Some(open_at) = rest.find(THINK_OPEN) else {
            out.push_str(rest);
            return out;
        };
        out.push_str(&rest[..open_at]);
        let after_open = &rest[open_at + THINK_OPEN.len()..];
        let Some(close_at) = after_open.find(THINK_CLOSE) else {
            // 开标签之后没有闭标签：参照实现的正则同样不吃这一段，原样保留。
            out.push_str(&rest[open_at..]);
            return out;
        };
        let consumed = THINK_OPEN.len() + close_at + THINK_CLOSE.len();
        rest = &rest[open_at + consumed..];
        // 闭标签之后的空白一并剥除（参照实现的 `\s*`）。
        rest = rest.trim_start();
    }
}

/// 复读检测纯函数：命中复读时返回尾窗，否则 `None`。
///
/// 参照实现 `decon/rep.py:53-72`（`find_cycle`）逐行照搬，两级判据：
///
/// 1. 计数预筛——尾窗在全文出现 ≥ `REP_MIN_COUNT` 次；
/// 2. 条目级复核——`d` 为最近两次命中距，末 `d` 段与前一 `d` 段逐字相同
///    （合法批输出的条目 idx 不同 ⇒ 两段必不等 ⇒ 不误杀）。
fn find_cycle(joined: &str) -> Option<String> {
    let chars: Vec<char> = joined.chars().collect();
    let total = chars.len();
    if total == 0 {
        return None;
    }
    let win_len = total.min(REP_WINDOW);
    let window = tail_window(&chars[total - win_len..]);
    if count_occurrences(joined, &window) < REP_MIN_COUNT {
        return None;
    }
    // 最近一次命中的起点（字节偏移换算成字符下标）。
    let i1_byte = joined.rfind(&window)?;
    let i1 = joined[..i1_byte].chars().count();
    if i1 == 0 {
        return None;
    }
    // 前一次命中的起点：只在前缀里找（参照实现 `joined.rfind(w, 0, i1)`）。
    let i2_byte = joined[..i1_byte].rfind(&window)?;
    let i2 = joined[..i2_byte].chars().count();
    let d = i1.checked_sub(i2)?;
    if d == 0 || total < d.saturating_mul(2) {
        return None;
    }
    let last = &chars[total - d..];
    let prev = &chars[total - d * 2..total - d];
    if !halves_equal(prev, last) {
        return None;
    }
    Some(window)
}

/// 造尾窗片段：把尾部字符序列写成字符串。
///
/// 用 `core::fmt::Write` + `write!` 写进已有 `String`，不产生中间字符串。
fn tail_window(tail: &[char]) -> String {
    let mut out = String::with_capacity(tail.len() * 4);
    for c in tail {
        // `String` 的 `fmt::Write` 实现不会失败，故不产生 `Result` 残留。
        let _ = write!(out, "{c}");
    }
    out
}

/// 两段等长字符是否逐字相同（尾窗内相邻段比较）。
///
/// 相邻元素遍历用 `array_windows::<2>()` 取相邻元素对（禁 `xs[i + 1]` 手写下标）。
fn halves_equal(a: &[char], b: &[char]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    if a.len() < 2 {
        return a == b;
    }
    a.array_windows::<2>()
        .zip(b.array_windows::<2>())
        .all(|(x, y)| x[0] == y[0] && x[1] == y[1])
}

/// 数 `needle` 在 `hay` 中的**非重叠**出现次数（参照实现 Python `str.count` 语义）。
fn count_occurrences(hay: &str, needle: &str) -> usize {
    if needle.is_empty() {
        return 0;
    }
    let mut count = 0usize;
    let mut rest = hay;
    while let Some(idx) = rest.find(needle) {
        count += 1;
        // `idx` 是字符边界，`needle.len()` 字节 ⇒ 下一处起点仍在字符边界上。
        rest = &rest[idx + needle.len()..];
    }
    count
}
