//! 检索面组织：族路由 / 切分 / 重排 / 规划与执行（库件不持缓存）。
//!
//! 三条硬边界：
//!
//! 词法口径单源（§8.4 不变量 3）：本模块**不做**分词、不算 BM25、不立第二套相似度；
//! 一切词法打分都经 [`crate::memscore::Index`] 与 [`crate::memscore::hybrid_scores`]。

use kernel_schema::model::Id;
use kernel_schema::tuning::{LATIN_PER_TOKEN, MAX_ITERATION, SHORT_QUERY, TOP_K};
use serde::{Deserialize, Serialize};

use crate::knowledge::Base;
use crate::memscore::{Index, Score, hybrid_scores};
use crate::story_memory::{Facade, Position};

// `wire_closed_set!` 的展开点须在作用域内可解析这两个 derive 名（`#[serde(rename)]` 同理）。
// 上面一行 `use serde::{Deserialize, Serialize};` 就是为此。

// 检索族闭集：三族。`ALL` / 落盘串 / `TryFrom` 由同一张表展开（变体数不另写），
// `ALL` 供穷尽路由与默认规划使用。闭集不加 `#[non_exhaustive]`——新增一族必须让每处
// `match` 编译期报错，而不是静默回退。派生面取宏展开结果（比签名块列出的
// `Clone, Copy, PartialEq, Eq, Debug` 多出落盘所需的 `Serialize` / `Deserialize` 等），
// 与 `kernel_schema::consts` 内各闭集的展开点一致。
kernel_schema::wire_closed_set!(Family {
    Graph => "graph",
    Memory => "memory",
    Kb => "kb",
});

/// 被截步骤的原因（闭集变体 `Cause::MaxIteration`，字面单源在此处）。
const TRUNCATED: Cause = Cause::MaxIteration;

/// 关系词：提到人物关系的查询优先问图族（旧实现 `route_family` 的次硬判据）。
const RELATION_WORDS: &[&str] = &["关系", "认识", "谁", "盟友", "敌人", "师", "父", "兄", "妻"];

/// 回顾词：「刚才 / 之前 / 记得」这类查询问扁平记忆（旧实现 `route_family`）。
const RECALL_WORDS: &[&str] = &[
    "刚才", "之前", "记得", "上次", "昨天", "先前", "回忆", "当时",
];

/// 设定词：「规矩 / 设定 / 这个世界」这类查询问知识库（旧实现 `route_family`）。
const SETTING_WORDS: &[&str] = &["规矩", "设定", "这个世界", "惯例", "律", "禁忌", "习俗"];

/// 检索口径的公共视角：`execute` 的签名没有 `agent` / 位置形参，取「公共事实 + 全时段」。
const SCOPE_AGENT: &str = "";

/// 全时段上界位置（配合 `SCOPE_AGENT` 的待定口径）。
const SCOPE_POSITION: Position = Position {
    chapter_no: 0,
    turn_lo: 0,
    turn_hi: u32::MAX,
};

/// 分块：只保留下标与 token 计量。
///
/// `idx` 是**原文本的字符下标**（不是块内下标）：分块后重排结果仍能精确回填到原文，
/// 丢了映射就只能「重排一堆文本」、拿不回来源。
#[derive(Clone, Debug, PartialEq)]
pub struct Chunk {
    /// 本块覆盖的原文字符下标（升序）。
    pub idx: Vec<usize>,
    /// 本块的 token 计量（按 [`chunk_for_model`] 的折算口径累加）。
    pub tokens: f32,
}

/// 检索结果表：命中 / 未命中计数。
///
/// 计数口径是**步骤级**：每个 [`Step::Run`] 若该族检索到非空结果记一次 `hit`，空结果记
/// 一次 `miss`；每个 [`Step::Skipped`]（含被截步骤）记一次 `miss`（跳过也是「未命中」）。
/// 故恒有 `hit + miss == steps.len()`——ran 与 skipped 一起覆盖全部步骤，没有静默丢弃。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table {
    /// 有结果的步骤数。
    pub hit: usize,
    /// 无结果或被跳过的步骤数。
    pub miss: usize,
}

/// 跳过原因闭集：新增原因要让编译器在每处 `match` 报错，不许用自由字符串。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cause {
    /// 规划预算用尽，步骤被截（现行唯一被产生的原因，对应旧实现的 `max_iteration`）。
    MaxIteration,
    /// 检索预算耗尽（与 `MaxIteration` 同源不同名，预留）。
    BudgetExhausted,
    /// 该族在本轮没有可用执行面（预留）。
    FamilyUnavailable,
}

/// 检索计划：被截掉的步骤写成显式 `Skipped { why: Cause::MaxIteration }`，不静默截断。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// 真正执行的一步：检索该族。
    Run {
        /// 本步检索的族。
        family: Family,
    },
    /// 被跳过的一步（不执行），原因随行——**跳过的原因不许空着**。
    Skipped {
        /// 跳过原因（闭集，见 `Cause`）。
        why: Cause,
    },
}

/// 族路由：把查询分派到一族。
///
/// 判据按强度排序（旧实现 `route_family`）：关系词 → [`Family::Graph`]；
/// 回顾词 → [`Family::Memory`]；设定词 → [`Family::Kb`]；都没有时短查询
/// （字符数 < `SHORT_QUERY`）→ [`Family::Graph`]；其余 → [`Family::Memory`]（扁平记忆
/// 是最宽的一族，是单值返回下的兜底）。
///
/// **无失败面**：契约表未给本模块登记错误类型，签名块的 `Result` 面按契约表去掉；
/// 表外族值不可构造（[`Family`] 是闭集），故「未知族抛错」在编译期已被排除。
/// 签名返回单值而非族列表：`execute` 逐步跑步骤，族集合由 [`default_planner`] 展开。
#[must_use]
pub fn route_family(query: &str) -> Family {
    let hits = |words: &[&str]| words.iter().any(|word| query.contains(*word));
    if hits(RELATION_WORDS) {
        Family::Graph
    } else if hits(RECALL_WORDS) {
        Family::Memory
    } else if hits(SETTING_WORDS) {
        Family::Kb
    } else if query.chars().count() < SHORT_QUERY {
        Family::Graph
    } else {
        Family::Memory
    }
}

/// 角色是否知道某主题：知识包里存在一条**匹配该主题、未下线、且与该角色有关**的条目。
///
/// - **主题匹配**：有键条目走 [`Base::match_keys`]（知识面唯一的键匹配实现，§8.4
///   不变量 6）；正文直接含主题的条目也算命中（无键的公共知识没有键可匹配）。
/// - **角色相关**：`keys` 为空即公共知识（所有角色可见）；否则 `keys` 或正文须含该角色名
///   （该角色私有知识）。
#[must_use]
pub fn knows_about(kb: &Base, agent: &str, topic: &str) -> bool {
    let matched = kb.match_keys(topic, kb.items().len(), 0, 0, 0);
    kb.items().iter().any(|item| {
        let hit = matched.contains(&item.kid) || (!topic.is_empty() && item.text.contains(topic));
        let related = item.keys.is_empty()
            || item.keys.iter().any(|key| key == agent)
            || item.text.contains(agent);
        hit && related
    })
}

/// 重排：对给定命中集合做词法重排，`entity_hits` 提供实体加成。
///
/// 词法口径单源：本函数**不重写 BM25**——它把命中条目按 `Index::text` 取回原文后重建成一个
/// 候选集索引（[`Index::build`]，仍是 memscore 的唯一实现），再交给
/// [`hybrid_scores`] 打分（融合权重同在 memscore 一处）。故返回的分数与
/// `Index` 的全库打分在词法口径上同源，差别只在候选集（重排本来就是候选集内的排序）。
///
/// 相邻重复的命中 id 先折叠（同一 id 从两路召回时不该被算两次）——相邻判定用
/// `<[T]>::array_windows::<2>()` 的定长窗口，不手写下标。
///
/// 返回型是 `Vec<Score>`（按 `score` 降序）：[`Score`] **没有 id 字段**（§11.11.2），
/// 故结果与 `hits` 的顺序无关，只按分数降序排列。
#[must_use]
pub fn rerank(index: &Index, query: &str, hits: &[Id], entity_hits: &[Id]) -> Vec<Score> {
    let unique = dedup_adjacent(hits);
    let mut docs: Vec<(Id, &str)> = Vec::with_capacity(unique.len());
    for id in unique {
        // 查回原文缺值即跳过：索引里没有这段文本就没有可重排的东西（早退用 let-else）。
        let Some(text) = index.text(id) else {
            continue;
        };
        docs.push((id, text));
    }
    if docs.is_empty() {
        return Vec::new();
    }
    let candidates = Index::build(&docs);
    hybrid_scores(&candidates, query, entity_hits)
}

/// 切分：把文本按 token 上限切成 [`Chunk`] 序列。
///
/// token 折算口径（旧实现 `_tokens` 的粗版，本模块唯一一处）：一个 CJK 字记 1 个 token，
/// 非 CJK 字符按 `LATIN_PER_TOKEN` 个记 1 个 token。贪心装块：下一字符会超上限就收块，
/// 块内 `idx` 指向原文字符下标（回填面不丢）。
///
/// `max_tokens` ≤ 0 时逐个字符成块；非有限值（`inf` / `NaN`）按无限预算处理——两种情况都
/// 不 panic、也都不吞掉文本。
#[must_use]
pub fn chunk_for_model(text: &str, max_tokens: f32) -> Vec<Chunk> {
    let budget = if max_tokens.is_finite() {
        max_tokens.max(0.0)
    } else {
        f32::MAX
    };
    let mut chunks: Vec<Chunk> = Vec::new();
    let mut idx: Vec<usize> = Vec::new();
    let mut tokens = 0.0f32;
    for (position, ch) in text.chars().enumerate() {
        let cost = token_cost(ch);
        if !idx.is_empty() && tokens + cost > budget {
            chunks.push(Chunk {
                idx: core::mem::take(&mut idx),
                tokens,
            });
            tokens = 0.0;
        }
        idx.push(position);
        tokens += cost;
    }
    if !idx.is_empty() {
        chunks.push(Chunk { idx, tokens });
    }
    chunks
}

/// 预览：不落盘的检索结果预览（给「模型为什么答成这样」一个可核对的入口）。
///
/// 预览与真实检索共用同一个入口（[`Index::search`]），不另算一份打分。
#[must_use]
pub fn preview(index: &Index, query: &str, top_k: usize) -> Vec<(Id, f32)> {
    index.search(query, top_k)
}

/// 默认检索计划：每族一步 [`Step::Run`]，预算用尽后的步骤一律显式 [`Step::Skipped`]。
///
/// 预算取 `MAX_ITERATION`（旧实现 `default_planner` 的缺省 `max_iteration = 3`）。旧规划
/// 产出「每族一个 retrieve + 一个 rerank」共 4 步，而预算 3，于是 `steps[:max_iteration]`
/// 把 rerank 整步丢掉、`skipped` 为空（`_work/chain-proposal-WN8.md:437` 的实测）。本实现的口径：
///
/// - **族步骤**：预算内的族步骤是 `Step::Run`；超预算的族步骤不消失，而是
///   `Step::Skipped { why: Cause::MaxIteration }`。
/// - **重排阶段**：[`Step`] 只有「跑某族 / 跳过」两形，重排没有 `Run` 形态，故它不进规划
///   ——调用方在执行之后直接调 [`rerank`]。但族步骤已吃满预算时它在旧实现里正是被丢掉的
///   那一步，故此时规划末条追加一个 `Skipped` 给它留痕：**不跑也要有原因**。
#[must_use]
pub fn default_planner(steps: &[Family]) -> Vec<Step> {
    let mut plan: Vec<Step> = Vec::with_capacity(steps.len().saturating_add(1));
    for (position, family) in steps.iter().copied().enumerate() {
        if position < MAX_ITERATION {
            plan.push(Step::Run { family });
        } else {
            plan.push(Step::Skipped { why: TRUNCATED });
        }
    }
    // 重排阶段：族步骤已吃满预算 ⇒ 它在旧实现里必然被截掉，故显式留痕，不整步消失。
    if steps.len() >= MAX_ITERATION {
        plan.push(Step::Skipped { why: TRUNCATED });
    }
    plan
}

/// 执行计划：逐步跑，产出 [`Table`] 的命中 / 未命中计数。
///
/// 单点失败（某族查不到东西）不拖垮整条检索：该步记 `miss`，后面的步骤照跑。计数口径见
/// [`Table`]——`hit + miss` 恒等于 `steps.len()`。
#[must_use]
pub fn execute(steps: &[Step], kb: &Base, mem: &Facade, index: &Index, query: &str) -> Table {
    let mut table = Table::default();
    for step in steps {
        let found = match step {
            Step::Run { family } => found_in(*family, kb, mem, index, query) > 0,
            Step::Skipped { .. } => false,
        };
        if found {
            table.hit = table.hit.saturating_add(1);
        } else {
            table.miss = table.miss.saturating_add(1);
        }
    }
    table
}

/// 某族在本签名下检索到的条数（族与数据源的对齐是穷尽 `match`，没有兜底臂）。
fn found_in(family: Family, kb: &Base, mem: &Facade, index: &Index, query: &str) -> usize {
    match family {
        Family::Graph => mem
            .context_for(SCOPE_AGENT, query, TOP_K, &SCOPE_POSITION)
            .entries
            .len(),
        Family::Memory => index.search(query, TOP_K).len(),
        Family::Kb => kb.match_keys(query, kb.items().len(), 0, 0, 0).len(),
    }
}

/// 相邻重复折叠：只去掉**相邻**相同的 id（保序，不排序、不去重全表）。
fn dedup_adjacent(hits: &[Id]) -> Vec<Id> {
    let mut out: Vec<Id> = Vec::with_capacity(hits.len());
    for pair in hits.array_windows::<2>() {
        if pair[0] != pair[1] {
            out.push(pair[0]);
        }
    }
    if let Some(last) = hits.last() {
        out.push(*last);
    }
    out
}

/// 单字符的 token 折算（CJK 记 1，其余按 `LATIN_PER_TOKEN` 折算）。
fn token_cost(ch: char) -> f32 {
    if ('\u{4e00}'..='\u{9fff}').contains(&ch) {
        1.0
    } else {
        1.0 / LATIN_PER_TOKEN
    }
}
