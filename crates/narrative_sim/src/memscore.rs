//! 记忆的打分与查询校验；预建 BM25 索引 [`Index`]。
//!
//! 1. **词法口径只此一处**：二元组切分（`tokens`，私有）与 BM25 打分只在本模块实现，
//!    `story_memory` 的近重复对账与 `retrieval` 的重排都调这里，不另写第二份。
//! 2. **`Index` 四个字段全私有**，只经 `pub fn` 访问器读（§4.0 可见性纪律）；
//!    `df` / `avgdl` / `postings` 在 [`Index::build`] 时预建一次，查询期不重算。
//! 3. **`Id` 取 `kernel_schema::model::Id`**（与 `Edge.src` / `Edge.dst` 同一 id 空间），
//!    本模块不另立 newtype（§11.11.2「`Id` 的落点」）。
//!
//! 数值口径：内部一律 `f64` 累计，只在分数出口收窄到 `f32`（`narrow`，私有）。整数转换
//! 一律 `u32::try_from` / `usize::try_from`，不用 `as` 做算术截断。

use std::collections::{HashMap, HashSet};

use kernel_schema::model::Id;
use kernel_schema::tuning::{
    B, K1, MIN_DL, NARRATIVE_SIM_MEMSCORE_LATIN_WEIGHT, NARRATIVE_SIM_MEMSCORE_ROUND_GRID,
    QUERY_MAX_WEIGHT, TIER_AUTO, TIER_GRAY, W_BM25, W_ENT,
};
use smallvec::SmallVec;

/// 混合打分的单条结果。
///
/// 无 `sem` 通道（无向量 / 嵌入载体）、无 `pass_sem` 布尔（「是否通过」由 [`Score::score`]
/// 与阈值的比较派生）。字段面逐字取 §11.11.2 的签名块：只有 `bm25` / `ent` / `score` 三量。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Score {
    /// BM25 词法分（已按整批 sigmoid 归一到 `0..1`）。
    pub bm25: f32,
    /// 实体命中分：`1.0` = 命中 `entity_hits`，`0.0` = 未命中。
    pub ent: f32,
    /// 合成总分。
    pub score: f32,
}

/// 两档去重的计划（`two_tier_plan` 的产出）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    /// 相似度 `>= TIER_AUTO`：免 LLM 直接合并的下标对。
    pub auto: Vec<(usize, usize)>,
    /// 相似度落在 `[TIER_GRAY, TIER_AUTO)`：送 LLM 判定的下标对（临界区）。
    pub ask: Vec<(usize, usize)>,
    /// 相似度 `< TIER_GRAY`：各自保留的**对数**（不是下标）。
    pub keep: usize,
    /// 送判占比 = `ask.len() / 去重后的对数`（无对时为 `0.0`）。
    pub gray_ratio: f32,
}

/// BM25 倒排索引：纯 Rust，不引 SQLite / FTS5（§11.11.2 用途段）。
///
/// 四个字段全私有，只经 [`Index::df`] / [`Index::avgdl`] / [`Index::postings`] /
/// [`Index::text`] 读。建一次、每回合只查不重算。
#[derive(Clone, Debug, Default)]
pub struct Index {
    /// 词 → 含该词的文档数。
    df: HashMap<String, u32>,
    /// 平均文档长度（token 数）。
    avgdl: f32,
    /// 词 → 命中文档的序号（升序；序号口径见 [`Index::build`]：按 id 升序分配）。
    postings: HashMap<String, SmallVec<[u32; 8]>>,
    /// 文档 id → 原文。`Id` 取 `kernel_schema::model::Id`（与 `Edge.src` / `Edge.dst`
    /// 同一 id 空间）。
    docs: HashMap<Id, String>,
}

impl Index {
    /// 建索引。入参带 id：`(Id, &str)` 成对给出，索引自己记住「哪个 id 对应哪段原文」。
    ///
    /// 文档序号按 **id 升序**分配（内部序列表返回同一顺序），因此 `postings` 里的
    /// `u32` 序号可确定地还原成 `Id`——不依赖 `HashMap` 的迭代顺序。
    ///
    /// 重复 `Id`：后出现的原文覆盖先出现的（`HashMap` 的 insert 语义），序号表按去重后的
    /// id 集合分配。
    #[must_use]
    pub fn build(docs: &[(Id, &str)]) -> Self {
        let mut by_id: HashMap<Id, &str> = HashMap::with_capacity(docs.len());
        for (id, text) in docs {
            by_id.insert(*id, *text);
        }

        let mut ids: Vec<Id> = by_id.keys().copied().collect();
        ids.sort_unstable();

        let mut df: HashMap<String, u32> = HashMap::new();
        let mut postings: HashMap<String, SmallVec<[u32; 8]>> = HashMap::new();
        let mut total_dl: f64 = 0.0;

        for (ordinal, id) in ids.iter().enumerate() {
            let Some(text) = by_id.get(id).copied() else {
                continue;
            };
            let (tf, dl) = term_counts(text);
            total_dl += f64::from(u32::try_from(dl).unwrap_or(u32::MAX));
            let ordinal = u32::try_from(ordinal).unwrap_or(u32::MAX);
            for term in tf.keys() {
                let df_entry = df.entry(term.clone()).or_insert(0);
                *df_entry = df_entry.saturating_add(1);
                postings.entry(term.clone()).or_default().push(ordinal);
            }
        }

        let doc_count = u32::try_from(ids.len()).unwrap_or(u32::MAX);
        let avgdl = if doc_count == 0 {
            0.0
        } else {
            narrow(total_dl / f64::from(doc_count))
        };
        let texts: HashMap<Id, String> = by_id
            .into_iter()
            .map(|(id, text)| (id, text.to_owned()))
            .collect();

        Index {
            df,
            avgdl,
            postings,
            docs: texts,
        }
    }

    /// 词 → 含该词的文档数（`df` 的访问器；索引里没有该词时 `None`）。
    #[must_use]
    pub fn df(&self, term: &str) -> Option<u32> {
        self.df.get(term).copied()
    }

    /// 平均文档长度（`avgdl` 的访问器）。
    #[must_use]
    pub fn avgdl(&self) -> f32 {
        self.avgdl
    }

    /// 词 → 命中文档的序号（`postings` 的访问器；升序，序号口径同 [`Index::text`] 的
    /// `docs` 表——序号由 id 升序分配，见 [`Index::build`]）。
    #[must_use]
    pub fn postings(&self, term: &str) -> Option<&[u32]> {
        self.postings.get(term).map(|list| list.as_slice())
    }

    /// 按 id 取回建索引时给的那段原文（逐字相等）。
    #[must_use]
    pub fn text(&self, id: Id) -> Option<&str> {
        self.docs.get(&id).map(String::as_str)
    }

    /// 全部文档 id，**按 id 升序**：这是 `postings` 序号的口径（序号 = 本序列表的下标）。
    fn ordered_ids(&self) -> Vec<Id> {
        let mut ids: Vec<Id> = self.docs.keys().copied().collect();
        ids.sort_unstable();
        ids
    }

    /// 文档数（`docs` 的基数；内部口径，供 BM25 的 `N`）。
    fn doc_count(&self) -> usize {
        self.docs.len()
    }

    /// 检索：按 BM25 降序取前 `top_k`。
    ///
    /// 查询切不出检索词（空串 / 纯标点）时返回**空结果**——不返回全池同分（§8.4 降级
    /// 纪律：空值 + 调用方降级记账，不返回默认表）。
    /// 并列分的次序按 id 升序固定，同输入两次调用逐位相等。
    #[must_use]
    pub fn search(&self, query: &str, top_k: usize) -> Vec<(Id, f32)> {
        if top_k == 0 || self.docs.is_empty() {
            return Vec::new();
        }
        let terms = unique_terms(query);
        if terms.is_empty() {
            return Vec::new();
        }

        let ids = self.ordered_ids();
        let avgdl = f64::from(self.avgdl).max(MIN_DL);
        let mut scored: Vec<(Id, f64)> = Vec::new();

        for ordinal in self.candidates(&terms) {
            let Ok(index) = usize::try_from(ordinal) else {
                continue;
            };
            let Some(id) = ids.get(index).copied() else {
                continue;
            };
            let Some(text) = self.text(id) else {
                continue;
            };
            let score = self.bm25_of(text, &terms, avgdl);
            if score > 0.0 {
                scored.push((id, score));
            }
        }

        scored.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        scored.truncate(top_k);
        scored
            .into_iter()
            .map(|(id, score)| (id, narrow(score)))
            .collect()
    }

    /// 查询词在 `postings` 里的候选文档序号并集（升序、无重复）。
    ///
    /// 候选只含「至少命中一个查询词」的文档：`df == 0` 的词不贡献候选，因此一个词都
    /// 不命中的查询直接得到空集，而不是给全池零分。
    fn candidates(&self, terms: &[String]) -> Vec<u32> {
        let mut union: Vec<u32> = Vec::new();
        for term in terms {
            if let Some(list) = self.postings.get(term) {
                union.extend_from_slice(list);
            }
        }
        union.sort_unstable();
        union.dedup();
        union
    }

    /// 单文档的 BM25 分（内部口径，`f64`）。
    ///
    /// 查询长度校正：除以**去重后的查询词数**（长查询天然命中更多词，不校正等于奖励
    /// 啰嗦的问法；口径取自既有实现 `storygen/sim/memscore.py:87`）。
    fn bm25_of(&self, text: &str, terms: &[String], avgdl: f64) -> f64 {
        let (tf, dl) = term_counts(text);
        if tf.is_empty() {
            return 0.0;
        }
        let len = f64::from(u32::try_from(dl).unwrap_or(u32::MAX)).max(1.0);
        let docs_total = self.doc_count();
        let mut total = 0.0;
        for term in terms {
            let Some(&frequency) = tf.get(term) else {
                continue;
            };
            let posting_df = self.df.get(term).copied().unwrap_or(0);
            let df = f64::from(posting_df);
            if df <= 0.0 {
                continue;
            }
            let n = f64::from(u32::try_from(docs_total).unwrap_or(u32::MAX));
            let idf = (1.0 + (n - df + 0.5) / (df + 0.5)).ln();
            let f = f64::from(frequency);
            let denominator = f + K1 * (1.0 - B + B * len / avgdl);
            if denominator <= 0.0 {
                continue;
            }
            total += idf * (f * (K1 + 1.0)) / denominator;
        }
        let term_count = u32::try_from(terms.len()).unwrap_or(u32::MAX);
        if term_count == 0 {
            0.0
        } else {
            total / f64::from(term_count)
        }
    }

    /// 单文档对一组**已切好的查询词**的原始 BM25 分。
    ///
    /// [`hybrid_scores`] 与 [`Index::search`] 走同一套词法口径：切词只在 [`tokens`] 一处、
    /// 打分只在 [`Index::bm25_of`] 一处，这里只补「按 id 取原文 + 取索引自带的 `avgdl`」。
    fn bm25_terms(&self, id: Id, terms: &[String]) -> f64 {
        let Some(text) = self.text(id) else {
            return 0.0;
        };
        let avgdl = f64::from(self.avgdl).max(MIN_DL);
        self.bm25_of(text, terms, avgdl)
    }
}

/// 切词：拉丁字母串、数字串各算一个词；连续 CJK 段取相邻二元组。
///
/// 与既有实现（`storygen/sim/memscore.py:55`）的差异是本模块**有意的行为变更**：
/// 那里把整串里所有 CJK 字先拼起来再取二元组，于是「你好。世界」会切出跨标点的
/// 伪二元组「好世」；本处只在**连续 CJK 段内**取相邻二元组。相邻元素遍历一律
/// `<[char]>::array_windows::<2>()`，不手写下标。
fn tokens(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut latin = String::new();
    let mut digits = String::new();
    let mut cjk: Vec<char> = Vec::new();

    for c in text.chars() {
        if c.is_ascii_alphabetic() {
            flush(&mut digits, &mut out);
            flush_cjk(&mut cjk, &mut out);
            latin.push(c.to_ascii_lowercase());
        } else if c.is_ascii_digit() {
            flush(&mut latin, &mut out);
            flush_cjk(&mut cjk, &mut out);
            digits.push(c);
        } else if is_cjk(c) {
            flush(&mut latin, &mut out);
            flush(&mut digits, &mut out);
            cjk.push(c);
        } else {
            flush(&mut latin, &mut out);
            flush(&mut digits, &mut out);
            flush_cjk(&mut cjk, &mut out);
        }
    }
    flush(&mut latin, &mut out);
    flush(&mut digits, &mut out);
    flush_cjk(&mut cjk, &mut out);
    out
}

/// 查询切词后的去重词表（保序）。
fn unique_terms(query: &str) -> Vec<String> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut out: Vec<String> = Vec::new();
    for term in tokens(query) {
        if seen.insert(term.clone()) {
            out.push(term);
        }
    }
    out
}

/// 单文档的词频表与长度（token 数）。
fn term_counts(text: &str) -> (HashMap<String, u32>, usize) {
    let tokens = tokens(text);
    let mut tf: HashMap<String, u32> = HashMap::with_capacity(tokens.len());
    for term in &tokens {
        let entry = tf.entry(term.clone()).or_insert(0);
        *entry = entry.saturating_add(1);
    }
    (tf, tokens.len())
}

/// 是否为 CJK 统一表意文字（`U+4E00..=U+9FFF`，与既有实现的正则区间同口径）。
fn is_cjk(c: char) -> bool {
    ('\u{4e00}'..='\u{9fff}').contains(&c)
}

/// 把累积的拉丁 / 数字串移出（空串不产出词）。
fn flush(buffer: &mut String, out: &mut Vec<String>) {
    if !buffer.is_empty() {
        out.push(core::mem::take(buffer));
    }
}

/// 把连续 CJK 段展开成相邻二元组后清空。
fn flush_cjk(chars: &mut Vec<char>, out: &mut Vec<String>) {
    for window in chars.array_windows::<2>() {
        out.push(window.iter().collect());
    }
    chars.clear();
}

/// 查询的宽字符权重：一个 CJK 字计 `1.0`，一个 ASCII 词 / 数字串计 `0.5`，取整到 `0.5`。
///
/// 为什么不用字符数判长度：同样字符数，中文承载的信息量远大于英文；反过来 30 个英文
/// 词的问法比 30 个汉字「更贵」。取整到 `0.5` 是刻意的粗粒度（既有实现
/// `storygen/sim/memscore.py:32` 的口径；本处修正了它对「与 CJK 粘连的拉丁串整体丢弃」
/// 的缺陷——计数按整串扫描，不依赖空白切分）。
#[must_use]
pub fn query_weight(query: &str) -> f32 {
    let mut cjk_count: u32 = 0;
    let mut latin_runs: u32 = 0;
    let mut digit_runs: u32 = 0;
    let mut in_latin = false;
    let mut in_digits = false;

    for c in query.chars() {
        if is_cjk(c) {
            cjk_count = cjk_count.saturating_add(1);
            in_latin = false;
            in_digits = false;
        } else if c.is_ascii_alphabetic() {
            if !in_latin {
                latin_runs = latin_runs.saturating_add(1);
                in_latin = true;
            }
            in_digits = false;
        } else if c.is_ascii_digit() {
            if !in_digits {
                digit_runs = digit_runs.saturating_add(1);
                in_digits = true;
            }
            in_latin = false;
        } else {
            in_latin = false;
            in_digits = false;
        }
    }

    let words = latin_runs.saturating_add(digit_runs);
    let raw = f64::from(cjk_count) + NARRATIVE_SIM_MEMSCORE_LATIN_WEIGHT * f64::from(words);
    narrow((raw * NARRATIVE_SIM_MEMSCORE_ROUND_GRID).round() / NARRATIVE_SIM_MEMSCORE_ROUND_GRID)
}

/// 查询校验：合格返回 `true`。
///
/// 三条拒绝口径：去空白后为空、切不出检索词（纯标点 / 纯空白）、宽字符权重超上限。
#[must_use]
pub fn validate_query(query: &str) -> bool {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return false;
    }
    if unique_terms(trimmed).is_empty() {
        return false;
    }
    query_weight(trimmed) <= QUERY_MAX_WEIGHT
}

/// 两档去重计划：`>= TIER_AUTO` 直接合 / `[TIER_GRAY, TIER_AUTO)` 送 LLM / 更低各自留。
///
/// `pairs` = `(i, j, sim)`。重复的 `(i, j)` 只保留**最大** `sim`（照既有实现会原样
/// 收下重复对，下游照此执行会重复合并同一对）；`gray_ratio` 的分母用去重后的对数。
#[must_use]
pub fn two_tier_plan(pairs: &[(usize, usize, f32)]) -> Plan {
    let mut merged: HashMap<(usize, usize), f64> = HashMap::new();
    for (left, right, similarity) in pairs {
        let key = (*left, *right);
        let value = f64::from(*similarity);
        merged
            .entry(key)
            .and_modify(|current| {
                if value > *current {
                    *current = value;
                }
            })
            .or_insert(value);
    }

    let mut keys: Vec<(usize, usize)> = merged.keys().copied().collect();
    keys.sort_unstable();

    let mut plan = Plan::default();
    for key in keys {
        let Some(&similarity) = merged.get(&key) else {
            continue;
        };
        if similarity >= TIER_AUTO {
            plan.auto.push(key);
        } else if similarity >= TIER_GRAY {
            plan.ask.push(key);
        } else {
            plan.keep = plan.keep.saturating_add(1);
        }
    }

    let total = plan
        .auto
        .len()
        .saturating_add(plan.ask.len())
        .saturating_add(plan.keep);
    plan.gray_ratio = if total == 0 {
        0.0
    } else {
        let asked = u32::try_from(plan.ask.len()).unwrap_or(u32::MAX);
        let all = u32::try_from(total).unwrap_or(u32::MAX);
        narrow((f64::from(asked) / f64::from(all) * 1000.0).round() / 1000.0)
    };
    plan
}

/// 混合打分：词法分（整批 sigmoid 归一）+ 实体命中，按 `score` 降序。
#[must_use]
pub fn hybrid_scores(index: &Index, query: &str, entity_hits: &[Id]) -> Vec<Score> {
    let ids = index.ordered_ids();
    if ids.is_empty() {
        return Vec::new();
    }
    let terms = unique_terms(query);
    let raw: Vec<f64> = if terms.is_empty() {
        vec![0.0; ids.len()]
    } else {
        ids.iter().map(|id| index.bm25_terms(*id, &terms)).collect()
    };
    let normalized = sigmoid_norm(&raw);
    let hits: HashSet<Id> = entity_hits.iter().copied().collect();

    let mut ranked: Vec<(Id, Score)> = ids
        .iter()
        .zip(normalized)
        .map(|(id, bm25)| {
            let ent: f64 = if hits.contains(id) { 1.0 } else { 0.0 };
            let score = W_BM25 * bm25 + W_ENT * ent;
            (
                *id,
                Score {
                    bm25: narrow(bm25),
                    ent: narrow(ent),
                    score: narrow(score),
                },
            )
        })
        .collect();

    ranked.sort_by(|a, b| {
        b.1.score
            .total_cmp(&a.1.score)
            .then_with(|| b.1.ent.total_cmp(&a.1.ent))
            .then_with(|| b.1.bm25.total_cmp(&a.1.bm25))
            .then_with(|| a.0.cmp(&b.0))
    });
    ranked.into_iter().map(|(_, score)| score).collect()
}

/// 整批 sigmoid 归一：中心取批均值、尺度取批标准差（单条自己归一会失去批内区分度）。
///
/// 标准差为 `0` 时退化为 `|mu| * 0.25 + 1e-6`，避免全同分时除零。
fn sigmoid_norm(values: &[f64]) -> Vec<f64> {
    if values.is_empty() {
        return Vec::new();
    }
    let count = f64::from(u32::try_from(values.len()).unwrap_or(u32::MAX));
    let mean = values.iter().sum::<f64>() / count;
    let variance = values
        .iter()
        .map(|value| (value - mean) * (value - mean))
        .sum::<f64>()
        / count;
    let deviation = variance.sqrt();
    let scale = if deviation > 0.0 {
        deviation
    } else {
        mean.abs() * 0.25 + 1e-6
    };
    values
        .iter()
        .map(|value| 1.0 / (1.0 + (-(value - mean) / scale).exp()))
        .collect()
}

/// `f64` → `f32` 的收窄（分数出口唯一处）。
///
/// 1.99 的 `f32` 没有 `TryFrom<f64>`（实测 `rustc 1.99.1` 报
/// `the trait bound f32: TryFrom<f64> is not satisfied`），标准库没有无损替代，故此处
/// 用 `as` 收窄；内部累计一律 `f64`，误差只在出口出现一次。
fn narrow(value: f64) -> f32 {
    value as f32
}

#[cfg(test)]
mod tests {
    use super::{Index, Score, query_weight, term_counts, tokens, two_tier_plan, validate_query};
    use kernel_schema::model::{Edge, Id};

    /// 建索引用的固定语料（id 故意乱序，验证序号口径按 id 升序）。
    fn corpus() -> Vec<(Id, &'static str)> {
        vec![
            (Id::new(3), "第三回合 城门 关闭"),
            (Id::new(1), "第一回合 甲 欠 乙 credit"),
            (Id::new(2), "第二回合 甲 还 乙 credit"),
            (Id::new(7), "港口的灯 熄灭了"),
        ]
    }

    /// 暴力打分：逐文档独立算 BM25（不走 `postings` 的候选集），用于与 `search` 对拍。
    fn brute_force(index: &Index, query: &str) -> Vec<(Id, f32)> {
        let terms = super::unique_terms(query);
        let avgdl = f64::from(index.avgdl()).max(super::MIN_DL);
        let n = f64::from(u32::try_from(index.doc_count()).unwrap_or(u32::MAX));
        let term_count = f64::from(u32::try_from(terms.len()).unwrap_or(u32::MAX));
        let mut out: Vec<(Id, f32)> = Vec::new();
        for id in index.ordered_ids() {
            let Some(text) = index.text(id) else {
                continue;
            };
            let (tf, dl) = term_counts(text);
            let len = f64::from(u32::try_from(dl).unwrap_or(u32::MAX)).max(1.0);
            let mut total = 0.0_f64;
            for term in &terms {
                let Some(&frequency) = tf.get(term) else {
                    continue;
                };
                let df = f64::from(index.df(term).unwrap_or(0));
                if df <= 0.0 {
                    continue;
                }
                let idf = (1.0 + (n - df + 0.5) / (df + 0.5)).ln();
                let f = f64::from(frequency);
                total += idf * (f * (super::K1 + 1.0))
                    / (f + super::K1 * (1.0 - super::B + super::B * len / avgdl));
            }
            let score = if term_count == 0.0 {
                0.0
            } else {
                total / term_count
            };
            if score > 0.0 {
                out.push((id, super::narrow(score)));
            }
        }
        out.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        out
    }

    #[test]
    fn tokens_split_latin_runs_and_cjk_bigrams() {
        // 拉丁串与 CJK 段各自成词：拉丁串整体一个词，连续 CJK 段取相邻二元组。
        assert_eq!(
            tokens("你好hello世界"),
            vec!["你好".to_string(), "hello".to_string(), "世界".to_string()]
        );
        assert_eq!(
            tokens("甲乙丙"),
            vec!["甲乙".to_string(), "乙丙".to_string()]
        );
        // CJK 段在标点处断开，不产出跨标点的伪二元组（有意的行为变更，见模块文档）。
        assert_eq!(
            tokens("你好。世界"),
            vec!["你好".to_string(), "世界".to_string()]
        );
        assert_eq!(tokens("AB12"), vec!["ab".to_string(), "12".to_string()]);
        assert!(tokens("？？？").is_empty());
    }

    #[test]
    fn search_matches_brute_force_position_by_position() {
        let index = Index::build(&corpus());
        let query = "甲 乙 credit";
        let actual = index.search(query, 4);
        let expected = brute_force(&index, query);
        assert_eq!(actual.len(), expected.len());
        for (left, right) in actual.iter().zip(expected.iter()) {
            assert_eq!(left.0, right.0, "排序逐位一致");
            assert_eq!(left.1.to_bits(), right.1.to_bits(), "分数逐位一致");
        }
        // top_k 截断后仍逐位一致。
        let truncated: Vec<(Id, f32)> = actual.iter().copied().take(2).collect();
        assert_eq!(index.search(query, 2), truncated);
    }

    #[test]
    fn every_hit_can_be_read_back_verbatim() {
        let docs = corpus();
        let index = Index::build(&docs);
        let hits = index.search("回合 credit", 10);
        assert!(!hits.is_empty());
        for (id, _) in hits {
            let expected: Option<&str> = docs
                .iter()
                .find(|(doc_id, _)| *doc_id == id)
                .map(|(_, text)| *text);
            assert_eq!(index.text(id), expected, "命中 id 查回的原文逐字相等");
        }
        assert_eq!(index.text(Id::new(999)), None);
    }

    #[test]
    fn id_shares_the_edge_id_space() {
        assert_eq!(Id::new(7).get(), 7);
        let edge = Edge {
            src: Id::new(7).get(),
            dst: Id::new(8).get(),
            rel: "about".to_string(),
            conf: 0.5,
        };
        assert_eq!(Id::new(edge.src).get(), 7);
    }

    #[test]
    fn query_without_terms_returns_empty_result() {
        let index = Index::build(&corpus());
        assert!(index.search("？？？", 5).is_empty());
        assert!(index.search("", 5).is_empty());
        assert!(index.search("甲", 0).is_empty());
        // 一个词都不命中的查询同样返回空集，而不是给全池零分。
        assert!(index.search("丙丁戊", 5).is_empty());
    }

    #[test]
    fn query_weight_counts_wide_characters() {
        assert_eq!(query_weight("你好世界"), 4.0);
        assert_eq!(query_weight("hello world foo"), 1.5);
        assert_eq!(query_weight("你好 hello 世界"), 4.5);
        assert_eq!(query_weight(""), 0.0);
    }

    #[test]
    fn validate_query_rejects_empty_and_termless() {
        assert!(!validate_query(""));
        assert!(!validate_query("   "));
        assert!(!validate_query("？？？"));
        let long: String = "汉".repeat(400);
        assert!(validate_query(&long));
        let too_long: String = "汉".repeat(401);
        assert!(!validate_query(&too_long));
    }

    #[test]
    fn two_tier_plan_dedupes_pairs_and_keeps_max_similarity() {
        let plan = two_tier_plan(&[(0, 1, 0.95), (0, 1, 0.75), (2, 3, 0.80), (4, 5, 0.10)]);
        assert_eq!(plan.auto, vec![(0, 1)]);
        assert_eq!(plan.ask, vec![(2, 3)]);
        assert_eq!(plan.keep, 1);
        assert_eq!(
            plan.auto.len() + plan.ask.len() + plan.keep,
            3,
            "去重后的对数"
        );
        assert!((plan.gray_ratio - 0.333).abs() < 1e-6);

        let empty = two_tier_plan(&[]);
        assert_eq!(empty, super::Plan::default());
    }

    #[test]
    fn hybrid_scores_have_no_semantic_channel_and_rank_entity_hits() {
        let index = Index::build(&corpus());
        let scores: Vec<Score> = super::hybrid_scores(&index, "credit", &[Id::new(3)]);
        assert_eq!(scores.len(), index.doc_count());
        // 实体命中项：命中者的 ent 为 1.0，且总分被它拉高。
        assert!(scores.iter().any(|score| score.ent > 0.0));
        // 逐字段：score = W_BM25 * bm25 + W_ENT * ent，无第三项（无 sem 通道）。
        for score in &scores {
            let expected =
                super::W_BM25 * f64::from(score.bm25) + super::W_ENT * f64::from(score.ent);
            assert!((f64::from(score.score) - expected).abs() < 1e-5);
        }
        // 同输入两次逐项相等（确定性）。
        assert_eq!(
            scores,
            super::hybrid_scores(&index, "credit", &[Id::new(3)])
        );
        let _: Vec<Score> = scores;
    }

    #[test]
    fn index_accessors_expose_the_prebuilt_tables() {
        let index = Index::build(&corpus());
        assert!(index.avgdl() > 0.0);
        let df = index.df("credit").unwrap_or(0);
        assert_eq!(df, 2, "两篇文档含 credit");
        let postings = index.postings("credit").unwrap_or(&[]);
        assert_eq!(postings.len(), usize::try_from(df).unwrap_or(0));
        assert_eq!(index.df("不存在的词"), None);
        let empty = Index::build(&[]);
        assert_eq!(empty.avgdl(), 0.0);
        assert!(empty.search("credit", 3).is_empty());
    }
}
