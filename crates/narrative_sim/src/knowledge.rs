//! 知识包与限制器：`Item` / `Removed` / `Base` / `Kid`。
//!
//! 知识压缩预算取 `narrative_core::config::KB_CHAR_BUDGET` 这一处常量（§8.4 降级与缺失
//! 纪律：不读环境变量、不写第二份字面）。知识面拿不到内容时返回空 `Vec` 并走降级记账，
//! 不返回 `Result`（§3.2.1 表二无 `knowledge` 错误类型）。

use std::fmt::Write as _;

use kernel_schema::consts::{Domain, Model};
use kernel_schema::port::{Ctx, Kind, Sink};
use kernel_schema::tuning::{BETA, NARRATIVE_SIM_KNOWLEDGE_COMPRESS_WEIGHT};
use narrative_core::config::KB_CHAR_BUDGET;
use narrative_primitives::models::Book;
use serde::{Deserialize, Serialize};

/// 句界标点：`truncate_at_sentence` 的唯一判定表（不写第二份）。
const SENTENCE_ENDS: &[char] = &['。', '！', '？', '!', '?', '.', ';', '；', '\n'];

/// 知识条目。`kid` 由构造期单调计数器分配并随 serde 往返
/// （`next_kid: u32`），不用 `len(items)` 复原。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Item {
    /// 条目 id（由 [`Base::append`] 分配，入参值被覆盖）。
    pub kid: Kid,
    /// 条目正文。
    pub text: String,
    /// 触发键（命中任一即视为匹配）。
    pub keys: Vec<String>,
    /// 被触发次数。
    pub activations: u32,
    /// 基础权重（`0..=1`）。
    pub weight: f32,
    /// 是否已下线（下线条目不参与匹配与压缩）。
    pub removed: bool,
}

/// 被移除的角色卡（`Removed`）：卡片下线后仍可查到的旁证。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Removed {
    /// 角色名。
    pub agent: String,
    /// 下线原因。
    pub reason: String,
    /// 下线回合。
    pub round: i64,
}

/// 知识包。知识可见性矩阵、`kid` 分配、句界截断三件事各自只有一套实现（§8.4 不变量 6）。
///
/// 三个字段全私有，只给 `pub fn`（§4.0 可见性纪律）；serde 往返是 `next_kid` 的唯一
/// 携带方式（§8.4 不变量 2），往返后新增条目不撞号。
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Base {
    /// 条目表（唯一写入口是本模块的 `pub fn`）。
    items: Vec<Item>,
    /// 下一个待分配的 `kid`（单调递增，不因删除回退）。
    next_kid: u32,
    /// 已下线角色卡（旁证）。
    removed_cards: Vec<Removed>,
}

/// 知识条目的 id（单调计数器分配）。
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
pub struct Kid(pub u32);

impl Base {
    /// 新增条目：`kid` 一律由 `next_kid` 重新分配（入参 `item.kid` 被覆盖），返回落库后的
    /// `kid`。这是 `kid` 分配的唯一实现（§8.4 不变量 6）。
    pub fn append(&mut self, mut item: Item) -> Kid {
        let kid = Kid(self.next_kid);
        self.next_kid = self.next_kid.saturating_add(1);
        item.kid = kid;
        self.items.push(item);
        kid
    }

    /// 删除条目（§8.4 不变量 2 的删除路径）：`next_kid` 不回退，故删后新增不撞号、
    /// 不静默覆盖。返回是否真的删到条目。
    pub fn remove(&mut self, kid: Kid) -> bool {
        let before = self.items.len();
        self.items.retain(|item| item.kid != kid);
        self.items.len() != before
    }

    /// 压缩到 [`KB_CHAR_BUDGET`] 以内：超预算时按条目顺序补足预算，溢出的条目在句界截断
    /// 并降权，最后记一笔降级账。预算内不做任何改动（零降级记账）。
    pub fn compact(&mut self, sink: &mut dyn Sink) {
        let total: usize = self
            .items
            .iter()
            .filter(|item| !item.removed)
            .map(|item| item.text.chars().count())
            .sum();
        if total <= KB_CHAR_BUDGET {
            return;
        }
        let mut remaining = KB_CHAR_BUDGET;
        let mut compressed = 0usize;
        for item in self.items.iter_mut().filter(|item| !item.removed) {
            let chars = item.text.chars().count();
            if chars <= remaining {
                remaining -= chars;
                continue;
            }
            item.text = cut_at_sentence(&item.text, remaining);
            item.weight = (item.weight * NARRATIVE_SIM_KNOWLEDGE_COMPRESS_WEIGHT).clamp(0.0, 1.0);
            remaining = remaining.saturating_sub(item.text.chars().count());
            compressed = compressed.saturating_add(1);
        }
        let mut note = String::with_capacity(64);
        // `write!` 进已有 String：不产生中间 String（RUST-FEATURES）。
        let _ = write!(note, "knowledge compact: {compressed} item(s) truncated");
        let ctx = Ctx {
            kind: Model::KnowledgeCompress,
            domain: Domain::Storygen,
            run_dir: None,
        };
        sink.degrade(Kind::MaterialPackTailTruncated, ctx, &note);
    }

    /// 在句界截断一条目的正文（`max_chars` 之前最后一个句界处切；找不到就硬截），原地写回
    /// 并返回截断后的正文。`kid` 不存在时返回空串（不 panic、不返回默认表）。
    pub fn truncate_at_sentence(&mut self, kid: Kid, max_chars: usize) -> String {
        let Some(item) = self.items.iter_mut().find(|item| item.kid == kid) else {
            return String::new();
        };
        item.text = cut_at_sentence(&item.text, max_chars);
        item.text.clone()
    }

    /// 有效权重：`weight × (1 + BETA × activations)`，钳制到 `0..=1`；未知 `kid` 返回 `0.0`。
    pub fn effective_weight(&self, kid: Kid) -> f32 {
        let Some(item) = self.items.iter().find(|item| item.kid == kid) else {
            return 0.0;
        };
        let activations = u16::try_from(item.activations).map_or(f32::from(u16::MAX), f32::from);
        (item.weight * (1.0 + BETA * activations)).clamp(0.0, 1.0)
    }

    /// 强化一条目：权重加 `amount`（钳制到 `0..=1`），激活次数加一。未知 `kid` 无动作。
    pub fn reinforce(&mut self, kid: Kid, amount: f32) {
        let Some(item) = self.items.iter_mut().find(|item| item.kid == kid) else {
            return;
        };
        item.weight = (item.weight + amount).clamp(0.0, 1.0);
        item.activations = item.activations.saturating_add(1);
    }

    /// 按键匹配：条目任一 `key` 出现在 `text` 中即命中；排序键为（命中键数降序、
    /// 有效权重降序、`kid` 升序），取前 `depth` 条。`min_activations` 是激活次数下限。
    pub fn match_keys(
        &self,
        text: &str,
        depth: usize,
        min_activations: u32,
        cooldown_rounds: i64,
        current_round: i64,
    ) -> Vec<Kid> {
        let cooling = cooldown_rounds > 0 && current_round <= cooldown_rounds;
        let mut scored: Vec<(usize, f32, Kid)> = Vec::new();
        for item in &self.items {
            if item.removed || item.activations < min_activations {
                continue;
            }
            if cooling && item.activations > 0 {
                continue;
            }
            let hits = item
                .keys
                .iter()
                .filter(|key| !key.is_empty() && text.contains(key.as_str()))
                .count();
            if hits == 0 {
                continue;
            }
            scored.push((hits, self.effective_weight(item.kid), item.kid));
        }
        scored.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.total_cmp(&a.1)).then(a.2.cmp(&b.2)));
        scored
            .into_iter()
            .take(depth)
            .map(|(_, _, kid)| kid)
            .collect()
    }

    /// 从书派生知识：每个角色一条、每个事件一条，同文条目已存在则不重复追加
    /// （`kid` 分配仍走 [`Base::append`] 的唯一实现）。
    ///
    /// `Book` 的落点口径：§3 只写 `&Book` 未指来源；本 crate 的 `intents::Book` 是待办本
    /// （语义不合），故取 `narrative_primitives::models::Book`（解构 ⇄ 推演共用的
    /// 「一本书的完整骨架」，§8.4 允许依赖 `narrative_primitives`）。
    pub fn derive_from_book(&mut self, book: &Book) -> Vec<Kid> {
        let mut kids = Vec::new();
        for character in &book.dissection.characters {
            if self.has_text(&character.name) {
                continue;
            }
            let mut keys = character.aliases.clone();
            keys.push(character.name.clone());
            kids.push(self.append(Item {
                kid: Kid(0),
                text: character.name.clone(),
                keys,
                activations: 0,
                weight: 0.6,
                removed: false,
            }));
        }
        for event in &book.dissection.events {
            if event.text.trim().is_empty() || self.has_text(&event.text) {
                continue;
            }
            kids.push(self.append(Item {
                kid: Kid(0),
                text: event.text.clone(),
                keys: event.participants.clone(),
                activations: 0,
                weight: 0.5,
                removed: false,
            }));
        }
        kids
    }

    /// 空白检测：返回正文为空（或全空白）的未下线条目。
    pub fn detect_blanks(&self) -> Vec<Kid> {
        self.items
            .iter()
            .filter(|item| !item.removed && item.text.trim().is_empty())
            .map(|item| item.kid)
            .collect()
    }

    /// 填补空白：仅当条目存在且正文为空时写入，返回是否填补成功（不覆盖已有正文）。
    pub fn fill(&mut self, kid: Kid, text: &str) -> bool {
        let Some(item) = self.items.iter_mut().find(|item| item.kid == kid) else {
            return false;
        };
        if !item.text.trim().is_empty() {
            return false;
        }
        item.text = text.to_string();
        item.activations = item.activations.saturating_add(1);
        true
    }

    /// 前道补齐：逐行追加尚未存在的知识条目（同一正文只保留一条），返回新增的 `kid`。
    pub fn frontfill(&mut self, text: &str) -> Vec<Kid> {
        let mut kids = Vec::new();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || self.has_text(line) {
                continue;
            }
            let mut keys: Vec<String> = line.split_whitespace().map(str::to_string).collect();
            if keys.is_empty() {
                keys.push(line.to_string());
            }
            kids.push(self.append(Item {
                kid: Kid(0),
                text: line.to_string(),
                keys,
                activations: 0,
                weight: 0.5,
                removed: false,
            }));
        }
        kids
    }

    /// 条目只读视图（`Base` 字段私有，读面经此方法；跨 crate 消费者走
    /// `narrative_sim::knowledge::Base::items` 路径）。
    pub fn items(&self) -> &[Item] {
        &self.items
    }

    /// 已下线角色卡只读视图（`removed_cards` 是私有字段，读面只此一处；`Removed` 的
    /// 写入口待定——总纲只给「卡片下线后仍可查到的旁证」这一语义，未给下线方法签名，
    /// 故本片只落读面，不发明写入接口）。
    pub fn removed_cards(&self) -> &[Removed] {
        &self.removed_cards
    }

    /// 是否已有同文条目（未下线者才算）。
    fn has_text(&self, text: &str) -> bool {
        self.items
            .iter()
            .any(|item| !item.removed && item.text == text)
    }
}

/// 句界截断的唯一实现：`max_chars` 以内最后一个句界处切，找不到就硬截。
fn cut_at_sentence(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let mut out = String::with_capacity(max_chars.saturating_mul(3));
    for (index, ch) in text.chars().enumerate() {
        if index >= max_chars {
            break;
        }
        out.push(ch);
    }
    if let Some((offset, boundary)) = out
        .char_indices()
        .rev()
        .find(|(_, ch)| SENTENCE_ENDS.contains(ch))
    {
        let end = offset.saturating_add(boundary.len_utf8());
        out.truncate(end);
    }
    out
}
