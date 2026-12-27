//! 分层记忆相关性打分、排序与摘要压实（纯函数、零 IO、零状态）。
//!
//! 解决「仅倒序截取最近 N 条 `seen_eids`」导致关键旧事件被挤出遗忘的缺口：
//! - [`rank_memories`]：按「新近度 + 重要性（`is_major`）+ 来源权重（`Seen > Heard > Whisper`）
//!   + 地点/人物/关键词命中」综合打分，确定性截取 Top-K；
//! - [`compact_summary`]：将超过工作记忆上限的旧条目去重并压实为有界摘要列表。

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

/// 记忆来源（权重严格满足 `Seen > Heard > Whisper`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemorySource {
    /// 亲眼目击（权重最高）。
    Seen,
    /// 耳闻转述（权重居中）。
    Heard,
    /// 传闻低语（权重最低）。
    Whisper,
}

impl MemorySource {
    /// 来源权重：严格满足 `Seen > Heard > Whisper`。
    #[must_use]
    pub const fn weight(self) -> f64 {
        match self {
            Self::Seen => 3.0,
            Self::Heard => 1.5,
            Self::Whisper => 1.0,
        }
    }

    /// 摘要标签。
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Seen => "亲历",
            Self::Heard => "耳闻",
            Self::Whisper => "传闻",
        }
    }

    /// 排序优先级（越小越优先）。
    const fn rank(self) -> u8 {
        match self {
            Self::Seen => 0,
            Self::Heard => 1,
            Self::Whisper => 2,
        }
    }
}

/// 一条待打分或待压实的记忆候选。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoryCandidate {
    /// 关联事件号（低语无事件号时可为负或 0）。
    pub eid: i64,
    /// 事件/传闻正文。
    pub text: String,
    /// 发生回合号。
    pub turn: i64,
    /// 是否重大事件。
    pub is_major: bool,
    /// 来源通道。
    pub source: MemorySource,
    /// 涉及角色名表。
    #[serde(default)]
    pub actors: Vec<String>,
    /// 发生地点（缺省 `None`）。
    #[serde(default)]
    pub location: Option<String>,
}

/// 记忆检索查询上下文。
#[derive(Clone, Copy, Debug)]
pub struct MemoryQuery<'a> {
    /// 当前回合号（用于新近度衰减）。
    pub current_turn: i64,
    /// 当前地点（命中加分）。
    pub location: Option<&'a str>,
    /// 当前关注/在场角色（每命中一人加分，封顶 3 人）。
    pub actors: &'a [String],
    /// 当前目标/规划关键词（每命中一词加分，封顶 4 词）。
    pub keywords: &'a [String],
    /// 返回 Top-K 上限。
    pub limit: usize,
}

/// 重大事件加分。
const MAJOR_BONUS: f64 = 4.0;
/// 地点命中加分。
const LOCATION_BONUS: f64 = 2.0;
/// 单个角色命中加分。
const ACTOR_BONUS: f64 = 1.5;
/// 角色命中封顶数量。
const MAX_ACTOR_HITS: usize = 3;
/// 单个关键词命中加分。
const KEYWORD_BONUS: f64 = 1.2;
/// 关键词命中封顶数量。
const MAX_KEYWORD_HITS: usize = 4;
/// 新近度衰减系数（`1 / (1 + age * RECENCY_DECAY)`）。
const RECENCY_DECAY: f64 = 0.15;
/// 新近度最大权重。
const RECENCY_WEIGHT: f64 = 2.0;
/// 摘要单条最大字符数。
const SUMMARY_TEXT_MAX_CHARS: usize = 120;

/// 计算单条记忆候选的综合相关性得分（确定性、有限值）。
#[must_use]
pub fn score_candidate(item: &MemoryCandidate, query: &MemoryQuery<'_>) -> f64 {
    let age = query.current_turn.saturating_sub(item.turn).max(0);
    let age_f = u32::try_from(age).map_or(f64::from(u32::MAX), f64::from);
    let recency = RECENCY_WEIGHT / (1.0 + age_f * RECENCY_DECAY);

    let importance = if item.is_major { MAJOR_BONUS } else { 0.0 };
    let source = item.source.weight();

    let location = match (query.location, item.location.as_deref()) {
        (Some(q_loc), Some(i_loc)) if !q_loc.trim().is_empty() && q_loc.trim() == i_loc.trim() => {
            LOCATION_BONUS
        }
        _ => 0.0,
    };

    let actor_hits = query
        .actors
        .iter()
        .filter(|target| {
            let t = target.trim();
            !t.is_empty() && item.actors.iter().any(|a| a.trim() == t)
        })
        .count()
        .min(MAX_ACTOR_HITS);
    let actor_score = f64::from(u8::try_from(actor_hits).unwrap_or(u8::MAX)) * ACTOR_BONUS;

    let keyword_hits = query
        .keywords
        .iter()
        .filter(|kw| {
            let k = kw.trim();
            !k.is_empty() && item.text.contains(k)
        })
        .count()
        .min(MAX_KEYWORD_HITS);
    let keyword_score = f64::from(u8::try_from(keyword_hits).unwrap_or(u8::MAX)) * KEYWORD_BONUS;

    recency + importance + source + location + actor_score + keyword_score
}

/// 按综合相关性降序排序并截取 Top-K（同分按较新回合、较大 `eid` 稳定破平）。
#[must_use]
pub fn rank_memories<'a>(
    items: &'a [MemoryCandidate],
    query: &MemoryQuery<'_>,
) -> Vec<&'a MemoryCandidate> {
    if query.limit == 0 || items.is_empty() {
        return Vec::new();
    }
    let mut scored: Vec<(f64, &'a MemoryCandidate)> = items
        .iter()
        .map(|item| (score_candidate(item, query), item))
        .collect();
    scored.sort_by(|(sa, a), (sb, b)| {
        sb.total_cmp(sa)
            .then_with(|| b.turn.cmp(&a.turn))
            .then_with(|| b.eid.cmp(&a.eid))
    });
    scored
        .into_iter()
        .take(query.limit)
        .map(|(_, item)| item)
        .collect()
}

/// 确定性摘要压实：对溢出旧记忆去重，优先保留重大事件、高权重来源与较新条目，
/// 输出至多 `max_entries` 条紧凑单行摘要，避免静默遗忘。
#[must_use]
pub fn compact_summary(items: &[MemoryCandidate], max_entries: usize) -> Vec<String> {
    if max_entries == 0 || items.is_empty() {
        return Vec::new();
    }
    let mut ordered: Vec<&MemoryCandidate> = items.iter().collect();
    ordered.sort_by(|a, b| {
        b.is_major
            .cmp(&a.is_major)
            .then_with(|| a.source.rank().cmp(&b.source.rank()))
            .then_with(|| b.turn.cmp(&a.turn))
            .then_with(|| b.eid.cmp(&a.eid))
    });

    let mut seen_texts: BTreeSet<String> = BTreeSet::new();
    let mut out = Vec::with_capacity(max_entries.min(ordered.len()));
    for item in ordered {
        let trimmed = item.text.trim();
        if trimmed.is_empty() {
            continue;
        }
        let clipped = clip_chars(trimmed, SUMMARY_TEXT_MAX_CHARS);
        if !seen_texts.insert(clipped.clone()) {
            continue;
        }
        let major_tag = if item.is_major { "[重大]" } else { "" };
        out.push(format!(
            "[T{}]{major_tag}[{}] {clipped}",
            item.turn,
            item.source.label()
        ));
        if out.len() >= max_entries {
            break;
        }
    }
    out
}

/// 按字符数截断文本，超长时附加省略号 `…`。
fn clip_chars(text: &str, max_chars: usize) -> String {
    let mut chars = text.chars();
    let mut out = String::new();
    for _ in 0..max_chars {
        let Some(ch) = chars.next() else {
            return out;
        };
        out.push(ch);
    }
    if chars.next().is_some() {
        out.push('…');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{MemoryCandidate, MemoryQuery, MemorySource, compact_summary, rank_memories};

    fn cand(
        eid: i64,
        text: &str,
        turn: i64,
        is_major: bool,
        source: MemorySource,
        actors: &[&str],
        location: Option<&str>,
    ) -> MemoryCandidate {
        MemoryCandidate {
            eid,
            text: text.to_string(),
            turn,
            is_major,
            source,
            actors: actors.iter().map(|s| (*s).to_string()).collect(),
            location: location.map(str::to_string),
        }
    }

    #[test]
    fn source_weights_strictly_order_seen_heard_whisper() {
        assert!(MemorySource::Seen.weight() > MemorySource::Heard.weight());
        assert!(MemorySource::Heard.weight() > MemorySource::Whisper.weight());
        let items = vec![
            cand(1, "消息", 5, false, MemorySource::Whisper, &[], None),
            cand(2, "消息", 5, false, MemorySource::Heard, &[], None),
            cand(3, "消息", 5, false, MemorySource::Seen, &[], None),
        ];
        let query = MemoryQuery {
            current_turn: 5,
            location: None,
            actors: &[],
            keywords: &[],
            limit: 3,
        };
        let ranked: Vec<i64> = rank_memories(&items, &query)
            .iter()
            .map(|m| m.eid)
            .collect();
        assert_eq!(ranked, vec![3, 2, 1]);
    }

    #[test]
    fn major_and_relevant_old_memory_outranks_recent_filler() {
        let items = vec![
            cand(
                10,
                "甲在集市买了一壶茶",
                10,
                false,
                MemorySource::Seen,
                &["甲"],
                Some("集市"),
            ),
            cand(
                2,
                "乙在码头私下交出账本背叛甲",
                2,
                true,
                MemorySource::Seen,
                &["甲", "乙"],
                Some("码头"),
            ),
        ];
        let actors = vec!["乙".to_string()];
        let keywords = vec!["账本".to_string(), "背叛".to_string()];
        let query = MemoryQuery {
            current_turn: 10,
            location: Some("码头"),
            actors: &actors,
            keywords: &keywords,
            limit: 1,
        };
        let ranked = rank_memories(&items, &query);
        assert_eq!(ranked.len(), 1);
        assert_eq!(ranked[0].eid, 2);
    }

    #[test]
    fn limit_zero_or_empty_items_returns_empty() {
        let items = vec![cand(1, "事件", 1, false, MemorySource::Seen, &[], None)];
        let zero = MemoryQuery {
            current_turn: 1,
            location: None,
            actors: &[],
            keywords: &[],
            limit: 0,
        };
        assert!(rank_memories(&items, &zero).is_empty());
        let nonempty = MemoryQuery { limit: 5, ..zero };
        assert!(rank_memories(&[], &nonempty).is_empty());
    }

    #[test]
    fn compact_summary_dedups_prioritizes_major_and_caps_entries() {
        let items = vec![
            cand(1, "普通闲聊", 1, false, MemorySource::Whisper, &[], None),
            cand(2, "普通闲聊", 2, false, MemorySource::Heard, &[], None),
            cand(
                3,
                "城门失火",
                3,
                true,
                MemorySource::Seen,
                &["甲"],
                Some("城门"),
            ),
            cand(
                4,
                "仓库被盗",
                4,
                false,
                MemorySource::Seen,
                &["乙"],
                Some("仓库"),
            ),
            cand(5, "   ", 5, true, MemorySource::Seen, &[], None),
        ];
        let summary = compact_summary(&items, 2);
        assert_eq!(summary.len(), 2);
        assert_eq!(summary[0], "[T3][重大][亲历] 城门失火");
        assert_eq!(summary[1], "[T4][亲历] 仓库被盗");
        assert!(compact_summary(&items, 0).is_empty());
    }
}
