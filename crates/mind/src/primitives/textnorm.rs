//! 文本规范化与索引映射；句级来源锚（纯函数、零 IO、零状态）。
//!
//! 参照实现：`storygen/textnorm.py:13-25`（`norm_index` 只留字母 / 数字 / CJK）、
//! `:39-58`（`relaxed_find` 的门槛 `max(2, min_len // 2)`）、`:186-196`
//! （内容派生的稳定 id）。
//!
//! 夹边机制（`08-能力-底座与叙事侧.md:1777`）：凡由算术 / 偏移推出的字节下标，
//! 在用来切 `&str` 之前一律经 `str::floor_char_boundary`（向下）夹一次。

use core::fmt::Write as _;
use std::collections::HashMap;
use std::ops::Range;

use sha2::{Digest as _, Sha256};

// `kernel::schema::tuning`；本模块只 `use`，不就地定义。
use kernel::schema::tuning::{
    NARRATIVE_PRIMITIVES_TEXTNORM_HALF_DIV, NARRATIVE_PRIMITIVES_TEXTNORM_MIN_CHARS,
};

/// 稳定 id ↔ 整数序号的映射（给模型的永远是整数序号，真 id 只活在进程内；
/// 回程按序号查表还原，落定依据：`02-crate与目标文件.md:532`「`Map`」+
/// 参照实现 `storygen/textnorm.py:146-180`）。
#[derive(Clone, Debug)]
pub struct Map {
    /// 序 → 真 id（调用方按序建行）。
    uuids: Vec<String>,
    /// 真 id → 序（对外只给序号）。
    to_public: HashMap<String, String>,
    /// 序 → 真 id（回程还原）。
    to_uuid: HashMap<String, String>,
}

impl Map {
    /// 按序建表；`r#where` 是归因标签（查表失败要留痕，不给默认值）。
    ///
    /// 本 crate 零 IO、零日志、零账本，归因标签没有落点，故只随入参接收、不进状态面
    /// （`02-crate与目标文件.md:239`）。
    #[must_use]
    pub fn new(uuids: Vec<String>, r#where: &str) -> Self {
        // 归因标签：查表失败要留痕的标签位（本 crate 无日志面，标签不进状态）。
        let _ = r#where; // 已申报 §11.16.9 #10
        let mut to_public: HashMap<String, String> = HashMap::with_capacity(uuids.len());
        let mut to_uuid: HashMap<String, String> = HashMap::with_capacity(uuids.len());
        for (index, uuid) in uuids.iter().enumerate() {
            let public_id = index.to_string();
            to_public.insert(uuid.clone(), public_id.clone());
            to_uuid.insert(public_id, uuid.clone());
        }
        Self {
            uuids,
            to_public,
            to_uuid,
        }
    }

    /// 真 id → 序号；未登记 → `None`（不返回第一条、不按下标猜）。
    #[must_use]
    pub fn public(&self, uuid: &str) -> Option<String> {
        self.to_public.get(uuid).cloned()
    }

    /// 序号 → 真 id；未登记 / 非整数 → `None`（幻觉 id 在这一层被拦下）。
    #[must_use]
    pub fn resolve(&self, public_id: &str) -> Option<String> {
        let uuid = self.to_uuid.get(public_id)?;
        // 序号必须落在登记表内（表被截断时同样不给值）。
        let index: usize = public_id.parse().ok()?;
        if index >= self.uuids.len() {
            return None;
        }
        Some(uuid.clone())
    }
}

/// 文本规范化 + 索引映射：只保留字母 / 数字 / CJK 字符，
/// 返回 (规范串, 每个规范字符在原串中的字节下标表)。
///
/// 定义点唯一（`11-验收判据.md:184`）。
#[must_use]
pub fn norm_index(s: &str) -> (String, Vec<usize>) {
    let mut out = String::with_capacity(s.len());
    let mut offsets: Vec<usize> = Vec::new();
    for (offset, ch) in s.char_indices() {
        if ch.is_alphanumeric() || is_cjk(ch) {
            out.push(ch);
            offsets.push(offset);
        }
    }
    (out, offsets)
}

/// 规范化包含判定：`needle`（规范化后）在 `haystack`（规范化后）中首次出现的
/// 原串字节下标；未命中或门槛不足 → `None`。本件是全仓唯一实现。
///
/// 门槛口径取参照实现 `storygen/textnorm.py:47` 的 `max(2, min_len // 2)` 个实质字
/// （`min_len = 4` 时实际放行 2 字引文，1 字一律拦下）。
#[must_use]
pub fn relaxed_find(haystack: &str, needle: &str, min_len: usize) -> Option<usize> {
    let (norm_hay, offsets) = norm_index(haystack);
    let (norm_needle, _) = norm_index(needle);
    if norm_needle.chars().count() < threshold(min_len) {
        return None;
    }
    let pos = norm_hay.find(norm_needle.as_str())?;
    let index = norm_hay[..pos].chars().count();
    offsets.get(index).copied()
}

/// 内容派生的稳定 id（32 位十六进制）：同内容 → 同 id，与调用顺序 / 位置无关。
///
/// 摘要用 `sha2`（第三方白名单只有 `sha2`，`02-crate与目标文件.md:237`）；
/// 各段之间用 `0x1f` 分隔（防 `("ab","c")` 与 `("a","bc")` 相撞）。
#[must_use]
pub fn stable_id(parts: &[&str]) -> String {
    let mut hasher = Sha256::new();
    for part in parts {
        hasher.update(part.as_bytes());
        hasher.update([0x1f]);
    }
    let digest = hasher.finalize();
    let mut out = String::with_capacity(32);
    for byte in digest.iter().take(16) {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

/// 句级来源锚：在 `haystack` 中定位 `needle`，返回其原文字节区间；
/// `min_len` 为命中片段的最小长度门槛，未命中返回 `None`。
///
/// 返回的字节区间两端都落在 UTF-8 字符边界上（`&haystack[range]` 可直接切），
/// 夹边机制见 `08-能力-底座与叙事侧.md:1777`。
#[must_use]
pub fn anchor_span(haystack: &str, needle: &str, min_len: usize) -> Option<Range<usize>> {
    let (norm_hay, offsets) = norm_index(haystack);
    let (norm_needle, _) = norm_index(needle);
    let count = norm_needle.chars().count();
    if count < threshold(min_len) {
        return None;
    }
    let pos = norm_hay.find(norm_needle.as_str())?;
    let index = norm_hay[..pos].chars().count();
    let start = *offsets.get(index)?;
    let last = *offsets.get(index + count - 1)?;
    let end = haystack
        .get(last..)
        .and_then(|rest| rest.chars().next())
        .map_or(last, |ch| last + ch.len_utf8());
    let start = haystack.floor_char_boundary(start);
    let end = haystack.floor_char_boundary(end);
    Some(start..end)
}

/// 命中片段的最小长度门槛：实质字数须 ≥ `max(2, min_len / 2)`。
fn threshold(min_len: usize) -> usize {
    usize::max(
        NARRATIVE_PRIMITIVES_TEXTNORM_MIN_CHARS,
        min_len / NARRATIVE_PRIMITIVES_TEXTNORM_HALF_DIV,
    )
}

/// CJK 统一表意文字区段（U+4E00..=U+9FFF）。
fn is_cjk(ch: char) -> bool {
    ('\u{4e00}'..='\u{9fff}').contains(&ch)
}

#[cfg(test)]
mod tests {
    #![expect(clippy::unwrap_used, reason = "测试")]

    use super::{Map, anchor_span, norm_index, relaxed_find, stable_id};

    #[test]
    fn normalization_keeps_alnum_and_cjk_only() {
        let (norm, offsets) = norm_index("柳娘，在客栈。abc 12");
        assert_eq!(norm, "柳娘在客栈abc12");
        assert_eq!(offsets.len(), norm.chars().count());
    }

    #[test]
    fn offsets_map_back_to_original_bytes() {
        let original = "柳娘，在客栈。abc 12";
        let (norm, offsets) = norm_index(original);
        for (index, offset) in offsets.iter().enumerate() {
            let ch = original[*offset..].chars().next().unwrap();
            assert_eq!(ch, norm.chars().nth(index).unwrap());
        }
    }

    #[test]
    fn relaxed_find_returns_original_byte_position_or_none() {
        let hay = "柳娘在客栈擦刀";
        assert_eq!(relaxed_find(hay, "柳娘在", 4), Some(0));
        assert_eq!(relaxed_find(hay, "客栈擦刀", 4), Some(9));
        assert_eq!(relaxed_find(hay, "没有的词", 4), None);
        // 一个实质字低于门槛（max(2, min_len / 2)）。
        assert_eq!(relaxed_find(hay, "柳", 4), None);
    }

    #[test]
    fn unregistered_ids_have_no_value() {
        let map = Map::new(vec!["u-1".to_string(), "u-2".to_string()], "novel");
        assert_eq!(map.public("u-2"), Some("1".to_string()));
        assert_eq!(map.resolve("0"), Some("u-1".to_string()));
        assert_eq!(map.public("u-9"), None);
        assert_eq!(map.resolve("9"), None);
        assert_eq!(map.resolve("不是序号"), None);
    }

    #[test]
    fn stable_id_is_content_derived() {
        let first = stable_id(&["柳娘", "客栈"]);
        let second = stable_id(&["柳娘", "客栈"]);
        assert_eq!(first, second);
        assert_eq!(first.len(), 32);
        assert_ne!(first, stable_id(&["柳娘", "酒馆"]));
    }

    #[test]
    fn anchor_span_sits_on_char_boundaries() {
        let hay = "柳娘在客栈擦刀，她抬头看了一眼。";
        let span = anchor_span(hay, "客栈擦刀", 4).unwrap();
        assert!(hay.is_char_boundary(span.start));
        assert!(hay.is_char_boundary(span.end));
        assert_eq!(&hay[span.clone()], "客栈擦刀");
    }
}
