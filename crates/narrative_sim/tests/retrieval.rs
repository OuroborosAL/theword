//! 检索面的验收用例（`specs/narrative_sim.md` §3 `retrieval.rs` 测试清单 +
//! `08-能力-底座与叙事侧.md` §11.11.2 / §11.11.3 的验收条目）。
//!
//! 覆盖（逐条对应分片 brief 的 (a)–(g)）：
//!
//! - (a) `execute` 的命中 / 未命中覆盖全部步骤，被截步骤以
//!   `Step::Skipped { why: Cause::MaxIteration }` 显式出现，不静默截断；
//! - (b) 结果表返回命中 / 未命中计数；
//! - (c) `route_family` 对闭集三族各一条用例；
//! - (d) BM25 结果与暴力逐文档打分排序在 `top_k` 上逐位一致（差分对拍，参考实现在本文件内）；
//! - (e) 每个返回的 `Id` 都能查回原文且**逐字相等**；
//! - (f) `Id::new(7).get() == 7`，且 `Id` 与 `Edge.src` 的 `i64` 可经 `new` / `get` 互转；
//! - (g) PPR：分数和 `|Σ−1| < 1e-6`、与暴力迭代逐项一致、两条 fail-closed 各一用例。
//!
//! 本片无网络面：全部用例只用本地构造的 `Index` / `Base` / `Facade` / `Graph`，不引
//! `reqwest`，也不起任何异步运行时。
#![expect(
    clippy::unwrap_used,
    reason = "测试允许 unwrap；生产面由 workspace lints 拒绝"
)]

use std::collections::HashMap;

use kernel_schema::model::{Edge, Id};
use narrative_sim::graphops::{Error as GraphError, Graph};
use narrative_sim::knowledge::{Base, Item, Kid};
use narrative_sim::memscore::Index;
use narrative_sim::retrieval::{
    Cause, Chunk, Family, Step, Table, chunk_for_model, default_planner, execute, knows_about,
    preview, rerank, route_family,
};
use narrative_sim::story_memory::{Compression, Entry, Facade, Position, Store};
use support::assert_matches;

// ---------- 公共夹具 ----------

/// 记忆条目夹具（只给出用例关心的字段，其余取中性的最小值）。
fn entry(round: i64, text: &str, tags: &[&str]) -> Entry {
    Entry {
        r#type: "turn".to_string(),
        text: text.to_string(),
        atoms: Vec::new(),
        tags: tags.iter().map(|tag| (*tag).to_string()).collect(),
        round,
        importance: 0.5,
        pinned: false,
        provenance: String::new(),
        clock: 0.0,
        loc: String::new(),
        era: String::new(),
        retracted: false,
        stale: false,
        stale_reason: None,
        stale_round: None,
        recorded_turn: Some(round),
        level: Compression::Raw,
    }
}

/// 索引夹具：6 条文档，含一条「切不出任何词」的单字 CJK 文档（序号 5）。
fn corpus() -> Vec<(Id, &'static str)> {
    vec![
        (Id::new(1), "雨夜借伞的人情"),
        (Id::new(2), "甲在雨夜把伞让给乙"),
        (Id::new(3), "乙的旧伞"),
        (Id::new(4), "rule book"),
        (Id::new(5), "雨"),
        (Id::new(6), "第12回合的争执"),
    ]
}

/// 知识包夹具：一条公共知识（`keys` 为空）+ 甲 / 乙各一条私有知识 + 一条按「雨夜」键挂的
/// 公共设定（供 `execute` 的知识库族命中）。
fn kb_fixture() -> Base {
    let mut kb = Base::default();
    for (text, keys) in [
        ("这个世界的规矩是日落前关闭城门", Vec::new()),
        ("甲知道城门钥匙藏在井里", vec!["甲".to_string()]),
        ("乙知道井边有守卫", vec!["乙".to_string()]),
        ("雨夜之后城门才开", vec!["雨夜".to_string()]),
    ] {
        let _kid: Kid = kb.append(Item {
            kid: Kid(0),
            text: text.to_string(),
            keys,
            activations: 0,
            weight: 0.6,
            removed: false,
        });
    }
    kb
}

/// 记忆门面夹具：两条公共事实（`tags` 为空即对所有角色可见），第二条的回合晚于第一条，
/// 供位置截断用例区分。
fn mem_fixture() -> Facade {
    let mut store = Store::new();
    for (round, text) in [(1, "雨夜借伞的人情"), (2, "雨夜之后城门才关闭")] {
        assert!(store.add(entry(round, text, &[])), "夹具条目应真正入库");
    }
    Facade::new(&store)
}

// ---------- (c) 族路由 ----------

/// 关系词 → 图族。
#[test]
fn route_family_picks_graph_for_relation_words() {
    assert_eq!(route_family("甲和乙是什么关系"), Family::Graph);
    assert_eq!(route_family("谁认识城门的守卫"), Family::Graph);
}

/// 回顾词 → 扁平记忆族。
#[test]
fn route_family_picks_memory_for_recall_words() {
    assert_eq!(route_family("刚才那件事你记得吗"), Family::Memory);
    assert_eq!(route_family("之前那次争执你还记得吧"), Family::Memory);
}

/// 设定词 → 知识库族。
#[test]
fn route_family_picks_kb_for_setting_words() {
    assert_eq!(route_family("这个世界的规矩是什么"), Family::Kb);
    assert_eq!(route_family("本地的习俗有哪些禁忌"), Family::Kb);
}

/// 三族的落盘串与 `ALL` 由同一张闭集表展开（变体数恰 3，无通配臂）。
#[test]
fn family_closed_set_has_three_variants() {
    assert_eq!(
        Family::ALL,
        &[Family::Graph, Family::Memory, Family::Kb][..],
        "闭集表序即路由优先级"
    );
    fn wire(family: Family) -> &'static str {
        match family {
            Family::Graph => "graph",
            Family::Memory => "memory",
            Family::Kb => "kb",
        }
    }
    for family in Family::ALL.iter().copied() {
        assert_eq!(wire(family), family.as_str());
        assert_eq!(Family::try_from(wire(family)).unwrap(), family);
    }
    assert_matches!(Family::try_from("vector"), Err(_));
}

// ---------- (a) 规划与执行覆盖全部步骤 ----------

/// 三族全开时规划共 4 步（三族检索 + 一个重排阶段），预算 3 ⇒ 末步显式跳过。
#[test]
fn planner_marks_truncated_step_explicitly() {
    let plan = default_planner(Family::ALL);
    assert_eq!(plan.len(), 4, "三族 + 重排阶段共 4 步");
    let runs: Vec<Family> = plan
        .iter()
        .filter_map(|step| match step {
            Step::Run { family } => Some(*family),
            Step::Skipped { .. } => None,
        })
        .collect();
    assert_eq!(runs, Family::ALL, "预算内的三族步骤都真正执行");
    let truncated = match plan.last() {
        Some(Step::Skipped { why }) => Some(*why),
        Some(Step::Run { .. }) | None => None,
    };
    assert_eq!(
        truncated,
        Some(Cause::MaxIteration),
        "被截步骤必须以 Skipped {{ why: Cause::MaxIteration }} 显式出现"
    );
    // 「不静默截断」：规划长度 = 请求的三族 + 重排阶段，一步不少。
    assert_eq!(plan.len(), Family::ALL.len() + 1);
}

/// `execute` 的命中 / 未命中覆盖全部步骤（`hit + miss == steps.len()`）。
#[test]
fn execute_covers_every_step() {
    let kb = kb_fixture();
    let mem = mem_fixture();
    let docs = corpus();
    let index = Index::build(&docs);
    let plan = default_planner(Family::ALL);
    let table = execute(&plan, &kb, &mem, &index, "雨夜借伞");

    assert_eq!(
        table.hit + table.miss,
        plan.len(),
        "每个步骤恰好被计一次，ran 与 skipped 一起覆盖全部步骤"
    );
    // 末步是 Skipped ⇒ 至少一次 miss；「雨夜借伞」三族都有命中 ⇒ 三次 hit。
    assert_eq!(table.hit, 3);
    assert_eq!(table.miss, 1);

    // 手工构造一个含 Skipped 的短计划：覆盖计数同样成立。
    let manual = vec![
        Step::Run {
            family: Family::Memory,
        },
        Step::Skipped {
            why: Cause::MaxIteration,
        },
    ];
    let short = execute(&manual, &kb, &mem, &index, "雨夜借伞");
    assert_eq!((short.hit, short.miss), (1, 1));
}

// ---------- (b) 结果表的命中 / 未命中计数 ----------

/// 有数据 ⇒ 命中；无数据（空索引 + 空知识包）⇒ 未命中。
#[test]
fn table_counts_hits_and_misses() {
    let kb = kb_fixture();
    let mem = mem_fixture();
    let docs = corpus();
    let index = Index::build(&docs);
    let plan = default_planner(Family::ALL);

    let hit_table: Table = execute(&plan, &kb, &mem, &index, "雨夜借伞");
    assert!(hit_table.hit > 0);
    assert_eq!(hit_table, Table { hit: 3, miss: 1 });

    // 空族集合 ⇒ 空计划 ⇒ 全零计数（不是默认表兜底，是「没有步骤」）。
    assert_eq!(
        execute(&[], &kb, &mem, &index, "雨夜借伞"),
        Table::default()
    );

    // 一条都命不中的查询：三族 Retrieve 全部记 miss，只有 Skipped 也记 miss。
    let empty_index = Index::build(&[]);
    let empty_kb = Base::default();
    let miss_table = execute(
        &plan,
        &empty_kb,
        &Facade::new(&Store::new()),
        &empty_index,
        "无词",
    );
    assert_eq!(miss_table.hit, 0);
    assert_eq!(miss_table.miss, plan.len());
}

// ---------- 重排 / 切分 / 预览 ----------

/// 重排：返回按 `score` 降序，且只对给定命中集合打分（不引入集合外的 id）。
#[test]
fn rerank_scores_only_given_hits() {
    let docs = corpus();
    let index = Index::build(&docs);
    let hits = vec![Id::new(2), Id::new(3), Id::new(4)];
    let scores = rerank(&index, "雨夜借伞", &hits, &[Id::new(2)]);
    assert_eq!(scores.len(), hits.len(), "三条命中各得一条分数");
    for pair in scores.array_windows::<2>() {
        assert!(
            pair[0].score >= pair[1].score,
            "重排结果按 score 降序：{} < {}",
            pair[0].score,
            pair[1].score
        );
    }
    // 索引里查不回原文的 id 不进结果（早退，不 panic）。
    assert!(rerank(&index, "雨夜借伞", &[Id::new(999)], &[]).is_empty());
}

/// 切分：块内 `idx` 指向原文字符下标，跨块拼接后覆盖全文（下标映射不丢）。
#[test]
fn chunk_for_model_keeps_original_indices() {
    let text = "雨夜借伞的人情。城门在日落前关闭。";
    let chunks: Vec<Chunk> = chunk_for_model(text, 5.0);
    assert!(chunks.len() > 1, "上限 5 个 token 时中文文本必须分块");
    let mut flat: Vec<usize> = Vec::new();
    for chunk in &chunks {
        assert!(!chunk.idx.is_empty(), "不产出空块");
        assert!(chunk.tokens > 0.0);
        flat.extend(chunk.idx.iter().copied());
    }
    let expected: Vec<usize> = (0..text.chars().count()).collect();
    assert_eq!(flat, expected, "分块后下标覆盖原文且不丢映射");

    // 上限足够大 ⇒ 单块且覆盖全文；上限非正 ⇒ 逐字符成块。
    assert_eq!(chunk_for_model(text, 1000.0).len(), 1);
    assert_eq!(chunk_for_model(text, 0.0).len(), text.chars().count());
    assert!(chunk_for_model("", 10.0).is_empty());
}

/// 预览与检索共用同一入口（同一查询、同一 `top_k` 得同一结果）。
#[test]
fn preview_matches_search() {
    let docs = corpus();
    let index = Index::build(&docs);
    let seen = preview(&index, "雨夜借伞", 3);
    assert_eq!(seen, index.search("雨夜借伞", 3));
}

/// `knows_about`：公共知识对所有角色可见，私有知识只对挂名角色可见。
#[test]
fn knows_about_respects_visibility() {
    let kb = kb_fixture();
    assert!(knows_about(&kb, "甲", "城门钥匙"));
    assert!(!knows_about(&kb, "乙", "城门钥匙"), "钥匙是甲的私有知识");
    assert!(knows_about(&kb, "乙", "井边有守卫"));
    assert!(
        knows_about(&kb, "丙", "日落前关闭城门"),
        "keys 为空的条目是公共知识"
    );
    assert!(!knows_about(&kb, "甲", "完全没有的词"));
}

// ---------- (d) BM25 与暴力逐文档打分逐位一致 ----------

/// 参考实现（仅测试）：与 `memscore` 同口径的切词。
fn ref_tokens(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut latin = String::new();
    let mut digits = String::new();
    let mut cjk: Vec<char> = Vec::new();
    for ch in text.chars() {
        if ch.is_ascii_alphabetic() {
            flush(&mut digits, &mut out);
            flush_cjk(&mut cjk, &mut out);
            latin.push(ch.to_ascii_lowercase());
        } else if ch.is_ascii_digit() {
            flush(&mut latin, &mut out);
            flush_cjk(&mut cjk, &mut out);
            digits.push(ch);
        } else if ('\u{4e00}'..='\u{9fff}').contains(&ch) {
            flush(&mut latin, &mut out);
            flush(&mut digits, &mut out);
            cjk.push(ch);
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

fn flush(buffer: &mut String, out: &mut Vec<String>) {
    if !buffer.is_empty() {
        out.push(core::mem::take(buffer));
    }
}

fn flush_cjk(chars: &mut Vec<char>, out: &mut Vec<String>) {
    for window in chars.array_windows::<2>() {
        out.push(window.iter().collect());
    }
    chars.clear();
}

fn unique_terms(query: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for term in ref_tokens(query) {
        if !out.contains(&term) {
            out.push(term);
        }
    }
    out
}

fn term_counts(text: &str) -> (HashMap<String, u32>, usize) {
    let tokens = ref_tokens(text);
    let mut tf: HashMap<String, u32> = HashMap::new();
    for term in &tokens {
        let slot = tf.entry(term.clone()).or_insert(0);
        *slot = slot.saturating_add(1);
    }
    let dl = tokens.len();
    (tf, dl)
}

/// 单文档的词频表与长度（参考实现的中间量，取别名以免把元组摊在两处）。
type Counts = (HashMap<String, u32>, usize);

/// 暴力逐文档 BM25（标准 BM25 口径，与 `memscore` 的 `K1 = 1.2` / `B = 0.75` 同）。
fn brute_search(docs: &[(Id, &str)], query: &str, top_k: usize) -> Vec<(Id, f64)> {
    let terms = unique_terms(query);
    if terms.is_empty() || docs.is_empty() || top_k == 0 {
        return Vec::new();
    }
    let tokenized: Vec<Counts> = docs.iter().map(|(_, text)| term_counts(text)).collect();
    let count = f64::from(u32::try_from(docs.len()).unwrap_or(u32::MAX));
    let total: usize = tokenized.iter().map(|(_, dl)| *dl).sum();
    let avgdl = (f64::from(u32::try_from(total).unwrap_or(u32::MAX)) / count).max(1e-6);
    let k1 = 1.2f64;
    let b = 0.75f64;

    let mut scored: Vec<(Id, f64)> = Vec::new();
    for ((id, _), (tf, dl)) in docs.iter().zip(tokenized.iter()) {
        if tf.is_empty() {
            continue;
        }
        let len = f64::from(u32::try_from(*dl).unwrap_or(u32::MAX)).max(1.0);
        let mut total_score = 0.0f64;
        for term in &terms {
            let Some(&frequency) = tf.get(term) else {
                continue;
            };
            let df = f64::from(
                u32::try_from(
                    tokenized
                        .iter()
                        .filter(|counts| counts.0.contains_key(term))
                        .count(),
                )
                .unwrap_or(u32::MAX),
            );
            if df <= 0.0 {
                continue;
            }
            let idf = (1.0 + (count - df + 0.5) / (df + 0.5)).ln();
            let f = f64::from(frequency);
            total_score += idf * (f * (k1 + 1.0)) / (f + k1 * (1.0 - b + b * len / avgdl));
        }
        let score = total_score / f64::from(u32::try_from(terms.len()).unwrap_or(u32::MAX));
        if score > 0.0 {
            scored.push((*id, score));
        }
    }
    scored.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    scored.truncate(top_k);
    scored
}

/// 差分对拍：`Index::search` 与暴力逐文档打分在 `top_k` 上逐位一致（id 逐位相等、分数近似）。
#[test]
fn bm25_matches_brute_force_per_document_scoring() {
    let docs = corpus();
    let index = Index::build(&docs);
    // 查询集覆盖：二元组命中、拉丁命中、数字命中、跨文档并命中、以及同文近重复。
    for query in [
        "雨夜借伞",
        "旧伞",
        "rule",
        "第12回合",
        "争执 雨夜",
        "乙的旧伞",
    ] {
        let fast = index.search(query, docs.len());
        let slow = brute_search(&docs, query, docs.len());
        assert_eq!(
            fast.iter().map(|(id, _)| *id).collect::<Vec<Id>>(),
            slow.iter().map(|(id, _)| *id).collect::<Vec<Id>>(),
            "「{query}」的排序与暴力打分不一致"
        );
        for (left, right) in fast.iter().zip(slow.iter()) {
            let delta = (f64::from(left.1) - right.1).abs();
            assert!(
                delta < 1e-4,
                "「{query}」的 id {} 分数偏差过大：{} vs {}",
                left.0.get(),
                left.1,
                right.1
            );
        }
    }

    // top_k 截断位置同样逐位一致。
    let fast_top = index.search("雨夜借伞", 2);
    let slow_top = brute_search(&docs, "雨夜借伞", 2);
    assert_eq!(fast_top.len(), slow_top.len());
    assert_eq!(
        fast_top.iter().map(|(id, _)| *id).collect::<Vec<Id>>(),
        slow_top.iter().map(|(id, _)| *id).collect::<Vec<Id>>()
    );
}

// ---------- (e) 命中可查回原文且逐字相等 ----------

/// 每个返回的 `Id` 都能查回建索引时给该 id 的原文，且**逐字相等**。
#[test]
fn every_hit_resolves_to_its_exact_source_text() {
    let docs = corpus();
    let index = Index::build(&docs);
    let hits = index.search("雨夜借伞", docs.len());
    assert!(!hits.is_empty(), "夹具必须产生命中，否则本条无断言力");
    for (id, _) in &hits {
        // 源集合里该 id 对应的原文（找不到即 `None`，与 `index.text` 的缺值面同形）。
        let source = docs
            .iter()
            .find_map(|(known, text)| (*known == *id).then_some(*text));
        let fetched = index.text(*id);
        assert_eq!(fetched, source, "id {} 未查回建索引时的原文", id.get());
        // 「不是相似、不是包含，是相等」：长度与内容同时成立。
        assert_eq!(
            fetched.map(str::len),
            source.map(str::len),
            "原文长度不等即不满足逐字相等"
        );
    }
    assert!(index.text(Id::new(999)).is_none(), "索引外的 id 返回 None");
}

// ---------- (f) Id 的 id 空间 ----------

/// `Id` 与 `Edge.src` 同一 id 空间，转换面只有 `new` / `get`。
#[test]
fn id_roundtrips_with_edge_src() {
    assert_eq!(Id::new(7).get(), 7);

    let edge = Edge {
        src: 12,
        dst: 34,
        rel: "causes".to_string(),
        conf: 0.5,
    };
    assert_eq!(Id::new(edge.src).get(), edge.src, "i64 → Id → i64 往返");
    assert_eq!(Id::new(edge.dst).get(), edge.dst);
    let back = Id::new(-3);
    assert_eq!(back.get(), -3, "负数 id 也可往返（不截断、不取绝对值）");
    assert_eq!(Id::new(back.get()), back);
}

// ---------- (g) PPR ----------

/// 参考实现（仅测试）：与 `graphops::ppr` 同一迭代式的暴力版本。
///
/// 常量与实现同步：`MAX_ITER = 200`、`TOL = 1e-12`（`src/graphops.rs` 的两条私有常量），
/// `alpha` 先钳制到 `0..=1`，种子权重 `1/|seeds|`，悬挂节点的质量按种子再分配。
fn ref_ppr(nodes: &[i64], edges: &[(i64, i64, f64)], seeds: &[i64], alpha: f32) -> Vec<(Id, f64)> {
    let mut degrees: HashMap<i64, f64> = HashMap::new();
    for (src, _, conf) in edges {
        let slot = degrees.entry(*src).or_insert(0.0);
        *slot += conf.max(0.0);
    }
    let seed_count = f64::from(u32::try_from(seeds.len()).unwrap_or(u32::MAX));
    let seed_weight = 1.0 / seed_count;
    let damping = f64::from(alpha.clamp(0.0, 1.0));
    let personal = |id: i64| {
        if seeds.contains(&id) {
            seed_weight
        } else {
            0.0
        }
    };

    let mut current: HashMap<i64, f64> = nodes.iter().map(|id| (*id, personal(*id))).collect();
    for _ in 0..200 {
        let mut next: HashMap<i64, f64> = nodes
            .iter()
            .map(|id| (*id, (1.0 - damping) * personal(*id)))
            .collect();
        let mut dangling = 0.0f64;
        for id in nodes {
            let degree = degrees.get(id).copied().unwrap_or(0.0);
            if degree <= 0.0 {
                dangling += current.get(id).copied().unwrap_or(0.0);
            }
        }
        for (src, dst, conf) in edges {
            let degree = degrees.get(src).copied().unwrap_or(0.0);
            if degree <= 0.0 {
                continue;
            }
            let share = current.get(src).copied().unwrap_or(0.0) * conf / degree;
            if let Some(slot) = next.get_mut(dst) {
                *slot += damping * share;
            }
        }
        if dangling > 0.0 {
            for id in seeds {
                if let Some(slot) = next.get_mut(id) {
                    *slot += damping * dangling * seed_weight;
                }
            }
        }
        let delta: f64 = nodes
            .iter()
            .map(|id| {
                (next.get(id).copied().unwrap_or(0.0) - current.get(id).copied().unwrap_or(0.0))
                    .abs()
            })
            .sum();
        current = next;
        if delta < 1e-12 {
            break;
        }
    }

    let mut out: Vec<(Id, f64)> = nodes
        .iter()
        .map(|id| (Id::new(*id), current.get(id).copied().unwrap_or(0.0)))
        .collect();
    out.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    out
}

/// 夹具图：1→2→3→1 的环 + 2→4 的弱边（节点插入序 1,2,3,4）。
fn ppr_graph() -> Graph {
    let mut graph = Graph::default();
    for (src, dst, conf) in [(1, 2, 1.0), (2, 3, 1.0), (3, 1, 1.0), (2, 4, 0.5)] {
        graph
            .add_foreshadow(Edge {
                src,
                dst,
                rel: "causes".to_string(),
                conf,
            })
            .unwrap();
    }
    graph
}

/// 分数和收敛：`|Σ − 1| < 1e-6`。
#[test]
fn ppr_scores_sum_to_one() {
    let graph = ppr_graph();
    let scores = graph.ppr(&[Id::new(1)], 0.85).unwrap();
    let sum: f64 = scores.iter().map(|(_, score)| f64::from(*score)).sum();
    assert!((sum - 1.0).abs() < 1e-6, "PPR 分数和未收敛到 1：{sum}");
    // 分数降序输出（同分按 id 升序），两次调用逐位相等。
    for pair in scores.array_windows::<2>() {
        assert!(
            pair[0].1 > pair[1].1 || (pair[0].1 == pair[1].1 && pair[0].0 < pair[1].0),
            "输出序不是（分数降序、id 升序）"
        );
    }
    assert_eq!(scores, graph.ppr(&[Id::new(1)], 0.85).unwrap());
}

/// 与暴力迭代逐项一致（id 逐位相等、分数逐项相差 < 1e-6）。
#[test]
fn ppr_matches_brute_force_iteration() {
    let graph = ppr_graph();
    let nodes = [1i64, 2, 3, 4];
    let edges = [(1i64, 2i64, 1.0f64), (2, 3, 1.0), (3, 1, 1.0), (2, 4, 0.5)];
    let seeds = [1i64];
    let fast = graph.ppr(&[Id::new(1)], 0.85).unwrap();
    let slow = ref_ppr(&nodes, &edges, &seeds, 0.85);
    assert_eq!(
        fast.iter().map(|(id, _)| *id).collect::<Vec<Id>>(),
        slow.iter().map(|(id, _)| *id).collect::<Vec<Id>>(),
        "PPR 与暴力迭代的节点序不一致"
    );
    for (left, right) in fast.iter().zip(slow.iter()) {
        let delta = (f64::from(left.1) - right.1).abs();
        assert!(
            delta < 1e-6,
            "节点 {} 的分数偏差过大：{} vs {}",
            left.0.get(),
            left.1,
            right.1
        );
    }
}

/// fail-closed ①：空种子 ⇒ `Err(Error::NoPositiveSeed)`。
#[test]
fn ppr_rejects_empty_seed_set() {
    let graph = ppr_graph();
    assert_matches!(graph.ppr(&[], 0.85), Err(GraphError::NoPositiveSeed));
    // 自由函数与 `Graph::ppr` 共用唯一实现，闸门一致。
    assert_matches!(
        narrative_sim::graphops::ppr(&graph, &[], 0.85),
        Err(GraphError::NoPositiveSeed)
    );
}

/// fail-closed ②：输出基数 ≠ 语料基数 ⇒ `Err(Error::CorpusSizeMismatch { got, expected })`。
///
/// 造法：挂一个既无存活边、也非种子的孤立节点（`memify` 只补节点、不加边）。
#[test]
fn ppr_rejects_corpus_size_mismatch() {
    let mut graph = ppr_graph();
    graph.memify(99, Id::new(5)).unwrap();
    assert_matches!(
        graph.ppr(&[Id::new(1)], 0.85),
        Err(GraphError::CorpusSizeMismatch {
            got: 4,
            expected: 5
        })
    );
}

/// 位置截断：`round > turn_hi` 的条目不得进包（未来事件不泄底），全时段则两条都在。
#[test]
fn context_for_respects_position_ceiling() {
    let mem = mem_fixture();
    let full = Position {
        chapter_no: 1,
        turn_lo: 0,
        turn_hi: u32::MAX,
    };
    let early = Position {
        chapter_no: 1,
        turn_lo: 0,
        turn_hi: 1,
    };
    let packet = mem.context_for("", "伞", 8, &full);
    assert_eq!(packet.entries.len(), 2, "全时段必须检索到全部两条");
    assert_eq!(packet.position, full);

    let truncated = mem.context_for("", "伞", 8, &early);
    assert_eq!(truncated.entries.len(), 1, "上界回合之后的条目必须被截掉");
    for kept in &truncated.entries {
        assert!(
            kept.round <= i64::from(early.turn_hi),
            "晚于 turn_hi 的条目不得进包：{}",
            kept.round
        );
    }
    // 同参两次调用逐项相等（包内容可复现）。
    assert_eq!(truncated, mem.context_for("", "伞", 8, &early));
}
