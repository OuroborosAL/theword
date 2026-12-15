//! 图治理算子 + PPR（个性化 PageRank）。
//!
//! 图边取 `kernel_schema::model::Edge`、节点 id 取 `kernel_schema::model::Id`，
//! 与 `Edge.src` / `Edge.dst` 同一 id 空间；本模块不另立 newtype。

use std::collections::{BTreeMap, BTreeSet};

use kernel_schema::model::Edge;
use kernel_schema::tuning::{MAX_ITER, TOL};

/// 图节点 id：直接用 `kernel_schema::model::Id`（`pub struct Id(pub i64)`，new/get 两方法），
/// 与 `Edge.src` / `Edge.dst` 同一 id 空间；本模块不另立 newtype。
pub use kernel_schema::model::Id;

/// PPR 的两条 fail-closed 状态一致性闸。
/// 写法只有一种（§3.2.2 规则 5）：`#[derive(Debug, thiserror::Error)]` + 每变体一条 `#[error("…")]`。
/// 加 `#[non_exhaustive]`：它出现在 `pub fn ppr` 的公开签名上。
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// 种子集为空或种子权重全为 0 —— 没有正种子可扩散。
    #[error("no positive seed: seed set empty or all seed weights are zero")]
    NoPositiveSeed,
    /// PPR 输出基数 ≠ 语料基数 —— 状态不一致，拒收而不是返回残缺集。
    #[error("corpus size mismatch: got={got}, expected={expected}")]
    CorpusSizeMismatch {
        /// 实际产出的节点数。
        got: usize,
        /// 语料（图节点表）的节点数。
        expected: usize,
    },
}

/// 一条伏笔：边本体 + 埋设号 + 是否已回收。
///
/// 伏笔的唯一事实源是图边（§8.4 `graphops` 行）；埋设号取边的 `src`（埋设事件的事件号），
/// `paid` 只在 [`Graph::payoff_foreshadow`] 里置位。
#[derive(Clone, Debug)]
struct Foreshadow {
    /// 埋设号（= `edge.src`，回收时按它匹配）。
    eid: i64,
    /// 边本体（`kernel_schema::model::Edge`）。
    edge: Edge,
    /// 是否已回收。
    paid: bool,
}

/// 图只读视图。`ppr` 是它唯一的图增强检索入口。
///
/// 字段全私有：公开建图入口只有 [`Graph::add_foreshadow`]（加边并补齐两端节点）与
/// [`Graph::memify`]（挂事件节点）；读取入口是 `ppr` / `open_foreshadows` / [`alive`]。
#[derive(Debug, Default)]
pub struct Graph {
    /// 节点表（语料基数 = 去重后的节点数）。
    nodes: Vec<Id>,
    /// 边表（全部边；存活口径走 [`alive`]）。
    edges: Vec<Edge>,
    /// 伏笔表（边 + 埋设号 + 回收位）。
    foreshadows: Vec<Foreshadow>,
    /// 事件号 → 节点（`memify` 的幂等键是 `eid`）。
    memified: BTreeMap<i64, Id>,
}

impl Graph {
    /// PPR 检索（个性化 PageRank）。返回型带 `Result`：空结果与「全零分」不再不可区分。
    ///
    /// 口径：语料是节点表；打分只在「活跃节点」（存活边的两端 ∪ 种子）上进行，
    /// 迭代式 `r = (1-α)·s + α·Pᵀ·r`（按出度加权归一，边权取 `conf`），悬挂节点的质量
    /// 按种子向量再分配，故分数和恒为 1（`|Σ−1| < 1e-6`）。输出按（分数降序、`Id` 升序）。
    ///
    /// 状态一致性闸：活跃节点数 ≠ 节点表基数（存在既无存活边、也非种子的孤立节点）时
    /// 返回 [`Error::CorpusSizeMismatch`]，拒收而不是返回残缺集（§11.11.3）。
    pub fn ppr(&self, seed_nodes: &[Id], alpha: f32) -> Result<Vec<(Id, f32)>, Error> {
        ppr(self, seed_nodes, alpha)
    }

    /// 埋设伏笔（图边是伏笔的唯一事实源）。两端节点自动入图；埋设号取 `edge.src`，
    /// 同一埋设号（同源事件）重复埋设只更新边本体、不新增记录。自环边（`src == dst`）
    /// 不入图、也不入伏笔表。
    ///
    /// 失败面：`Error` 的两变体都是 PPR 的状态一致性闸（§11.11.3），本方法对合法输入
    /// 恒 `Ok(())`。
    pub fn add_foreshadow(&mut self, edge: Edge) -> Result<(), Error> {
        if edge.src == edge.dst {
            return Ok(());
        }
        let eid = edge.src;
        self.push_edge(edge.clone());
        if let Some(existing) = self.foreshadows.iter_mut().find(|f| f.eid == eid) {
            existing.edge = edge;
            return Ok(());
        }
        self.foreshadows.push(Foreshadow {
            eid,
            edge,
            paid: false,
        });
        Ok(())
    }

    /// 未回收伏笔清单（按埋设号升序）。
    pub fn open_foreshadows(&self) -> Vec<&Edge> {
        let mut open: Vec<&Foreshadow> = self.foreshadows.iter().filter(|f| !f.paid).collect();
        open.sort_by_key(|f| f.eid);
        open.into_iter().map(|f| &f.edge).collect()
    }

    /// 回收伏笔：按埋设号（= 埋设事件的 `eid`）把对应记录置为已回收（就地改，不新增边）。
    ///
    /// 未知埋设号不改变图并返回 `Ok(())`：错误面只有 §11.11.3 的两条 PPR 闸，
    /// 不为本方法新立第三变体。
    pub fn payoff_foreshadow(&mut self, eid: i64) -> Result<(), Error> {
        if let Some(found) = self.foreshadows.iter_mut().find(|f| f.eid == eid) {
            found.paid = true;
        }
        Ok(())
    }

    /// 记忆化（把事件挂进图）：`eid → node` 的映射是幂等键（同一 `eid` 重复挂载不叠加）。
    /// 节点自动入图。
    pub fn memify(&mut self, eid: i64, node: Id) -> Result<(), Error> {
        self.push_node(node);
        self.memified.insert(eid, node);
        Ok(())
    }

    /// 加节点（幂等；私有：公开建图入口是 `add_foreshadow` / `memify`）。
    fn push_node(&mut self, node: Id) {
        if !self.nodes.contains(&node) {
            self.nodes.push(node);
        }
    }

    /// 加边并补齐两端节点（私有，同 [`Graph::push_node`] 的入口口径）。
    fn push_edge(&mut self, edge: Edge) {
        self.push_node(Id::new(edge.src));
        self.push_node(Id::new(edge.dst));
        self.edges.push(edge);
    }
}

/// 「存活边」谓词收为单点：权重与死亡边口径复用同一处。
///
/// 存活 = 边权 `conf` 为有限正数（`conf <= 0` 或 `NaN` 的边视为死边）。
pub fn alive(kg: &Graph) -> impl Iterator<Item = &Edge> {
    kg.edges
        .iter()
        .filter(|edge| edge.conf.is_finite() && edge.conf > 0.0)
}

/// PPR 检索（个性化 PageRank）。返回型带 `Result`：空结果与「全零分」不再不可区分。
pub fn ppr(graph: &Graph, seed_nodes: &[Id], alpha: f32) -> Result<Vec<(Id, f32)>, Error> {
    let corpus = corpus_nodes(graph);
    let seeds: Vec<Id> = seed_nodes
        .iter()
        .copied()
        .filter(|id| corpus.contains(id))
        .collect();
    let Some(seed_weight) = positive_seed_weight(seeds.len()) else {
        return Err(Error::NoPositiveSeed);
    };

    let active = active_nodes(graph, &seeds);
    let damping = f64::from(alpha.clamp(0.0, 1.0));
    let degrees = out_degrees(graph);
    let mut current: BTreeMap<Id, f64> = active
        .iter()
        .map(|id| (*id, seed_weight_for(&seeds, *id, seed_weight)))
        .collect();

    for _ in 0..MAX_ITER {
        let mut next: BTreeMap<Id, f64> = active
            .iter()
            .map(|id| {
                (
                    *id,
                    (1.0 - damping) * seed_weight_for(&seeds, *id, seed_weight),
                )
            })
            .collect();
        let mut dangling = 0.0f64;
        for id in &active {
            let degree = degrees.get(id).copied().unwrap_or(0.0);
            if degree <= 0.0 {
                dangling += current.get(id).copied().unwrap_or(0.0);
            }
        }
        for edge in alive(graph) {
            let src = Id::new(edge.src);
            let dst = Id::new(edge.dst);
            let degree = degrees.get(&src).copied().unwrap_or(0.0);
            if degree <= 0.0 {
                continue;
            }
            let share = current.get(&src).copied().unwrap_or(0.0) * edge.conf / degree;
            if let Some(slot) = next.get_mut(&dst) {
                *slot += damping * share;
            }
        }
        if dangling > 0.0 {
            for id in &seeds {
                if let Some(slot) = next.get_mut(id) {
                    *slot += damping * dangling * seed_weight;
                }
            }
        }
        let delta: f64 = active
            .iter()
            .map(|id| {
                let a = next.get(id).copied().unwrap_or(0.0);
                let b = current.get(id).copied().unwrap_or(0.0);
                (a - b).abs()
            })
            .sum();
        current = next;
        if delta < TOL {
            break;
        }
    }

    let got = current.len();
    let expected = corpus.len();
    if got != expected {
        return Err(Error::CorpusSizeMismatch { got, expected });
    }

    let mut out: Vec<(Id, f32)> = current
        .into_iter()
        .map(|(id, score)| (id, score_to_f32(score)))
        .collect();
    out.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    Ok(out)
}

/// 语料节点表（去重，保持入图顺序）。
fn corpus_nodes(graph: &Graph) -> Vec<Id> {
    let mut seen = BTreeSet::new();
    graph
        .nodes
        .iter()
        .copied()
        .filter(|id| seen.insert(*id))
        .collect()
}

/// 活跃节点：存活边的两端 ∪ 种子（保持语料顺序）。
fn active_nodes(graph: &Graph, seeds: &[Id]) -> Vec<Id> {
    let mut endpoints = BTreeSet::new();
    for edge in alive(graph) {
        endpoints.insert(Id::new(edge.src));
        endpoints.insert(Id::new(edge.dst));
    }
    corpus_nodes(graph)
        .into_iter()
        .filter(|id| endpoints.contains(id) || seeds.contains(id))
        .collect()
}

/// 个性化向量的权重：`None` 表「没有正种子」（空集或全零）。
fn positive_seed_weight(count: usize) -> Option<f64> {
    if count == 0 {
        return None;
    }
    let count = u32::try_from(count).ok()?;
    let weight = 1.0 / f64::from(count);
    if weight > 0.0 { Some(weight) } else { None }
}

/// 某节点在个性化向量里的分量（非种子为 0）。
fn seed_weight_for(seeds: &[Id], id: Id, weight: f64) -> f64 {
    if seeds.contains(&id) { weight } else { 0.0 }
}

/// 每个节点的出度加权和（边权取 `conf`，只在存活边上累计）。
fn out_degrees(graph: &Graph) -> BTreeMap<Id, f64> {
    let mut degrees: BTreeMap<Id, f64> = BTreeMap::new();
    for edge in alive(graph) {
        let entry = degrees.entry(Id::new(edge.src)).or_insert(0.0);
        *entry += edge.conf.max(0.0);
    }
    degrees
}

/// `f64 → f32` 的唯一转换点。
fn score_to_f32(score: f64) -> f32 {
    if !score.is_finite() || score <= 0.0 {
        return 0.0;
    }
    if score >= 1.0 {
        return 1.0;
    }
    score as f32
}
