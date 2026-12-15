//! 长期记忆库：三级压缩（`Compression`）+ 双时间轴 + 跨角色共享来源。
//!
//! 三条纪律在本模块的落点：
//!
//! - **档位是变体不是字符串**：[`Compression`] 与 [`Origin`] 两个闭集都由
//!   `kernel_schema::wire_closed_set!` 从一张表展开，`ALL` / 落盘串 / `TryFrom` 随宏生成。
//! - **档位落在条目上**：[`Entry::level`] 逐条目持有自己的档位；[`Report`] 只报计数，
//!   **没有** `level` 字段——整批一个档位表达不了「尾部原文 + 前段摘要」这种混合结果。
//! - **降级账落在签名内**：`build_packet` / `compress` 都带 `sink: &mut dyn Sink` 形参
//!   （与 `worldmodel::adapt_baseline` 同处置）。图侧状态不一致（`CorpusSizeMismatch`）与
//!   压缩端口硬失败（`Loud`）都在此处记账，不静默吞掉（`_plan/error-types.md` E34 第 3、4 条）。
//! - **词法口径单源**：本模块不做二元组、不算 BM25；一切词法打分都经
//!   `crate::memscore::Index`（§8.4 不变量 3）。`add` 的「对账」口径是**主键相等**
//!   （`type` + `round` + 规范化 `text` + 排序后的 `tags`），不是第二套词法相似度实现。

use std::cmp::Ordering;
use std::fmt::Write as _;
use std::ops::Range;

use kernel_schema::consts::{Domain, Model};
use kernel_schema::model::Id;
use kernel_schema::port::{Ctx, Kind as PortKind, Loud, Sink};
use kernel_schema::tuning::{MERGED_CHARS, PPR_ALPHA, SUMMARY_CHARS};
use serde::{Deserialize, Serialize};

use crate::graphops::Graph;
use crate::memscore::Index;

// 展开点需要 `serde::Serialize` / `serde::Deserialize` 在作用域内（宏的 derive 按展开点的
// 名字解析）——上面两行 `use serde::{Deserialize, Serialize};` 就是为此。

kernel_schema::wire_closed_set!(Compression {
    Raw => "raw",
    Summarized => "summarized",
    Merged => "merged",
});

kernel_schema::wire_closed_set!(Origin {
    Witness => "witness",
    Hearsay => "hearsay",
});

/// 存储尾部这么多条**永远不压**（保持原文 [`Compression::Raw`]）。
///
/// 硬要求 1（§11.11.1）：最新上下文必须保持逐字原文，不允许被摘要或合并；这 16 条也
/// 不计入 [`Report::compressed`]。`const` 无地址，不受 §4.0「模块级只读登记表」约束。
pub use kernel_schema::tuning::RECENT_RAW_KEEP;

/// 上下文包的前缀字面（旧实现 `build_packet` 的固定前缀，§8.4 公开面 `build_packet` 行）。
const PACKET_PREFIX: &str = "更早的相关记忆:\n";

/// 一条压缩记录：本次压缩动了哪一段、按什么档位。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    /// 被压条目在存储中的下标区间（左闭右开）。
    ///
    /// 区间指向**压缩之后**的存储下标：把 `range` 逐项落到 [`Store::entries`] 上，
    /// 该区间内每一条的 [`Entry::level`] 都等于本记录的 [`Record::level`]。
    pub range: Range<usize>,
    /// 这一段的档位。
    pub level: Compression,
}

/// 压缩计数报告。**无 `level` 字段**——整批一个档位表达不了「尾部原文 + 前段摘要」
/// 这种混合结果，档位的真源在条目上（§11.11.1 硬要求 3）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Report {
    /// 本次进入压缩区间的条目数（**压缩前**的存储长度减去尾部 [`RECENT_RAW_KEEP`] 条）。
    ///
    /// 预算内不压缩时恒为 0——「没扫过」与「扫过但不必压」不是同一件事，报告必须能分辨。
    pub scanned: usize,
    /// 压缩后档位不再是 [`Compression::Raw`] 的条目数；尾部 16 条不计入。
    pub compressed: usize,
}

/// 记忆条目。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    /// 记忆类型（`turn` / `fact` / `diary` / `share` 等；闭集在调用方）。
    #[serde(rename = "type")]
    pub r#type: String,
    /// 条目正文。
    pub text: String,
    /// 原子 id（`kernel_schema::model` 的同一 id 空间，以十进制串承载）。
    pub atoms: Vec<String>,
    /// 标签（主体名、共享对端、来源判别串都在这里）。
    pub tags: Vec<String>,
    /// 发生时间轴：事件发生在第几回合。
    pub round: i64,
    /// 显著度（`0.0..=1.0`）。
    pub importance: f32,
    /// 钉住（压缩与逐出都不动它）。
    pub pinned: bool,
    /// 出处（`diary.<agent>` / `shared.<origin>` 等）。
    pub provenance: String,
    /// 故事内时钟。
    pub clock: f64,
    /// 地点。
    pub loc: String,
    /// 时代。
    pub era: String,
    /// 已撤回（标记而不删除）。
    pub retracted: bool,
    /// 已过期（标记而不删除）。
    pub stale: bool,
    /// 过期原因。
    pub stale_reason: Option<String>,
    /// 过期判定的回合。
    pub stale_round: Option<i64>,
    /// 记录时间轴：这一条是在第几回合被记下的。`None` 表示未记录（只加不删字段）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recorded_turn: Option<i64>,
    /// 本条目的压缩档位；未压过即 [`Compression::Raw`]。
    pub level: Compression,
}

/// 叙事位置：检索的截断边界。
///
/// 口径（§11.11.1 硬要求 4）：`context_for` 只用 `turn_hi` 做上界截断（`round > turn_hi`
/// 的条目不得进包，未来事件不泄底）；`turn_lo` 只是位置的标识下沿，规格未给出下界过滤
/// 判据，故不参与过滤（避免发明口径）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Position {
    /// 章号。
    pub chapter_no: u32,
    /// 窗口下沿回合。
    pub turn_lo: u32,
    /// 窗口上沿回合（检索的截断边界）。
    pub turn_hi: u32,
}

/// 位置截断后的检索结果包。
#[derive(Clone, Debug, PartialEq)]
pub struct Packet {
    /// 命中的记忆条目（已按位置截断）。
    pub entries: Vec<Entry>,
    /// 产生本包时的位置。
    pub position: Position,
}

/// 压缩端口：压缩实现由调用方注入（不引外部服务、不连网）。
///
/// 契约：`entries` 是**可压缩区间**（存储去掉尾部 [`RECENT_RAW_KEEP`] 条）；返回的行按
/// 原顺序替换该区间。返回行若仍标 [`Compression::Raw`]，`Store::compress` 会把它提升为
/// [`Compression::Summarized`]——进入压缩区间的条目不允许留在原文档。
pub trait Port {
    /// 把一批条目压成更短的一批。
    fn compress(&mut self, entries: &[Entry]) -> Result<Vec<Entry>, Error>;
}

/// 压缩失败面。唯一变体是推理层硬失败（契约表 `01-契约与错误面.md:191`）。
///
/// 不加 `#[non_exhaustive]`：契约表给它的变体面就是**一个** `Loud(#[from] Loud)`，
/// 且同 crate 内的同类单变体错误面（`narrative_core::tasks::psyche::Error`）同一写法；
/// 新增失败分支应体现为编译错误，而不是被下游的通配臂吞掉。
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// 硬失败：推理层唯一失败形态。
    #[error("story memory compress hard failure: {0}")]
    Loud(#[from] Loud),
}

/// 长期记忆库：角色数值之外的故事内记忆。条目只加不删（撤回 / 过期都是标记）。
///
/// 不实现 `Default`：缺值是「加载失败」而不是「空库」（§8.4 降级与缺失纪律，
/// `Option<T>` 的 `T` 不实现 `Default`）——空库只能由 [`Store::new`] 显式构造。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Store {
    /// 条目表（唯一写入口是本模块的 `pub fn`）。
    entries: Vec<Entry>,
}

/// 记忆门面：对调用方只暴露「按位置取上下文」一件事。
///
/// 「持有 `Store` 的只读投影」（§3 类型面）：本实现持有一份**快照**（构造时克隆），
/// 构造之后不再写入，故 [`Facade::context_for`] 是纯读且同参可复现。
#[derive(Debug, Clone)]
pub struct Facade {
    /// 只读投影。
    store: Store,
}

impl Store {
    /// 空库。
    #[expect(
        clippy::new_without_default,
        reason = "缺值即加载失败、不返回默认表（§8.4 降级与缺失纪律）；实现 Default 等于开第二个入口"
    )]
    #[must_use]
    pub fn new() -> Self {
        Store {
            entries: Vec::new(),
        }
    }

    /// 只读投影：条目表（§11.11.1 验收逐条比对 `level` 需要读入口；写入口只有本模块的
    /// `pub fn`）。
    #[must_use]
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// 唯一入口：新增 + 对账 + 幂等合入本次调用。返回是否真正新增。
    ///
    /// 对账口径：主键 = (`type`, `round`, 规范化的 `text`, 排序后的 `tags`)。主键相同即
    /// 同一条记忆，原地合入（`importance` 取大、`pinned` / `retracted` / `stale` 取或、
    /// `atoms` / `tags` 并集、缺的时间轴与过期字段补齐），返回 `false`。
    ///
    /// 空正文且空原子不落库（旧实现的提前返回），返回 `false`。
    pub fn add(&mut self, entry: Entry) -> bool {
        if entry.text.trim().is_empty() && entry.atoms.is_empty() {
            return false;
        }
        let key = identity(&entry);
        if let Some(existing) = self.entries.iter_mut().find(|known| identity(known) == key) {
            merge_into(existing, &entry);
            return false;
        }
        self.entries.push(entry);
        true
    }

    /// 上下文包（文本形态）：把与 `query` 相关、对 `agent` 可见的记忆按图增强分排好，
    /// 渲染成一段可塞进提示词的文本。
    #[must_use]
    pub fn build_packet(
        &self,
        query: &str,
        top_k: usize,
        kg: &Graph,
        agent: &str,
        hits: &[Id],
        sink: &mut dyn Sink,
    ) -> String {
        let mut rows = self.ranked(agent, query, top_k, None);
        if rows.is_empty() {
            return String::new();
        }
        let weights: Vec<(Id, f32)> = match kg.ppr(hits, PPR_ALPHA) {
            Ok(weights) => weights,
            // 无正种子是「无图增强」的正常情形（不变量 8 的第一条 fail-closed）。
            Err(crate::graphops::Error::NoPositiveSeed) => Vec::new(),
            // 其余变体（当前只有 `CorpusSizeMismatch`）是状态不一致：拒收而不是返回残缺集
            // （不变量 8 的第二条 fail-closed）。`Error` 是 `#[non_exhaustive]`，故按
            // 「非 `NoPositiveSeed` 一律拒收」落，将来新增变体也走 fail-closed 侧。
            Err(other) => {
                sink.degrade(
                    PortKind::StoreCorruptRow,
                    ledger_ctx(),
                    other.to_string().as_str(),
                );
                return String::new();
            }
        };
        rows.sort_by(|left, right| {
            let l = combined(left.0, &left.1, &weights);
            let r = combined(right.0, &right.1, &weights);
            r.total_cmp(&l).then_with(|| order(&left.1, &right.1))
        });
        let mut out = String::from(PACKET_PREFIX);
        for (_, entry) in &rows {
            let _ = writeln!(
                out,
                "- [{}|回合{}] {}",
                entry.r#type, entry.round, entry.text
            );
        }
        out
    }

    /// 压到 `budget` 以内；返回计数报告与该次压缩的记录。
    ///
    /// 流水线（§11.11.1）：
    ///
    /// 1. 总量 ≤ `budget`，或条目数 ≤ [`RECENT_RAW_KEEP`] ⇒ 不动任何条目，报告全 0。
    /// 2. 一级：可压缩区间（去掉尾部 16 条）逐条截到 `SUMMARY_CHARS` 并标
    ///    [`Compression::Summarized`]。注入了 [`Port`] 时就地喂给它；端口报硬失败
    ///    （[`Error::Loud`]）时**先按它自己的 `kind` 记一笔降级账**，再退回纯规则摘要——
    ///    `Loud` 必冒到进程边界（`01-契约与错误面.md:142` 规则 4），故不得在本处无声吞掉。
    ///    本函数仍不返回 `Err`（返回型无失败面），账是唯一出口。
    /// 3. 二级：仍超预算就把区间内相邻两条合并为一条 [`Compression::Merged`]（正文截到
    ///    `MERGED_CHARS`），逐轮折半，区间内只剩一条时停止（本函数不删条目，也不动尾部原文）。
    ///
    /// 预算与硬要求 1 冲突时以硬要求 1 为准：尾部 [`RECENT_RAW_KEEP`] 条原文永不压、永不删，
    /// 故当「尾部 16 条的字符数本身就超过 `budget`」时，本函数压到区间只剩一条即返回，
    /// 总量仍可能大于 `budget`——不靠删记忆来迁就预算。
    ///
    /// 签名偏离说明：§3 与 §11.11.1 都把形参写成 `port: Option<&dyn Port>`，而 [`Port`]
    /// 的方法取 `&mut self`（两处规格逐字如此）；`&dyn Port` 无法调用 `&mut self` 方法，
    /// 故此处取 `Option<&mut dyn Port>`——这是让两份规格同时成立的最小改动，注入点与
    /// 调用方写法都不变（`Some(&mut fake)`）。
    pub fn compress(
        &mut self,
        budget: usize,
        port: Option<&mut dyn Port>,
        sink: &mut dyn Sink,
    ) -> (Report, Vec<Record>) {
        let total = self.total_chars();
        if total <= budget || self.entries.len() <= RECENT_RAW_KEEP {
            return (
                Report {
                    scanned: 0,
                    compressed: 0,
                },
                Vec::new(),
            );
        }
        let scanned = self.entries.len() - RECENT_RAW_KEEP;
        let mut prefix = match port {
            Some(inject) => match inject.compress(&self.entries[..scanned]) {
                Ok(rows) => rows,
                Err(Error::Loud(loud)) => {
                    // 硬失败先落账（用端口自己给的 kind，保住真实因果），再退回规则摘要。
                    sink.degrade(loud.kind, ledger_ctx(), loud.note.as_str());
                    summarize(&self.entries[..scanned])
                }
            },
            None => summarize(&self.entries[..scanned]),
        };
        for row in &mut prefix {
            if row.level == Compression::Raw {
                row.level = Compression::Summarized;
            }
        }
        let tail = self.entries.split_off(scanned);
        self.entries = prefix;
        self.entries.extend(tail);
        while self.total_chars() > budget {
            let room = self.entries.len().saturating_sub(RECENT_RAW_KEEP);
            if room < 2 {
                break;
            }
            let merged = merge_pairs(&self.entries[..room]);
            let tail = self.entries.split_off(room);
            self.entries = merged;
            self.entries.extend(tail);
        }
        // 只数压缩区间内的条目：尾部 16 条永不计入 `Report::compressed`（硬要求 1）。
        let room = self.entries.len().saturating_sub(RECENT_RAW_KEEP);
        let compressed = self
            .entries
            .iter()
            .take(room)
            .filter(|entry| entry.level != Compression::Raw)
            .count();
        (
            Report {
                scanned,
                compressed,
            },
            self.records(),
        )
    }

    /// 跨角色共享记忆，来源可判别（§8.4 不变量 7）。
    pub fn share(&mut self, entry: &Entry, origin: Origin, to: &str) {
        let mut copy = entry.clone();
        copy.provenance = format!("shared.{}", origin.as_str());
        push_unique(&mut copy.tags, origin.as_str());
        push_unique(&mut copy.tags, to);
        let _added = self.add(copy);
    }

    /// 写角色日记（只进记忆层并标主观，不进知识层）。
    ///
    /// 「标主观」的落点：`type = "diary"` + `provenance = "diary.<agent>"` +
    /// `tags` 带上角色名；`importance` 按 `0.0..=1.0` 钳制。知识层不在这里写——本模块
    /// 根本不依赖 `knowledge`，类型上就进不去。
    pub fn diary_write(&mut self, agent: &str, mut entry: Entry) {
        entry.r#type = "diary".to_string();
        entry.provenance = format!("diary.{agent}");
        push_unique(&mut entry.tags, agent);
        entry.importance = entry.importance.clamp(0.0, 1.0);
        let _added = self.add(entry);
    }

    /// 读角色日记（按双时间轴序键排序，两次调用逐项相等）。
    #[must_use]
    pub fn diary_of(&self, agent: &str) -> Vec<&Entry> {
        let mut rows: Vec<&Entry> = self
            .entries
            .iter()
            .filter(|entry| entry.r#type == "diary" && entry.tags.iter().any(|tag| tag == agent))
            .collect();
        rows.sort_by(|left, right| order(left, right));
        rows
    }

    /// 存档：`serde` 往返替代手写序列化（§8.4 不变量 2）。
    ///
    /// 结构恒为 `{"version": 1, "entries": [...]}`；条目字段面就是 [`Entry`] 的序列化面。
    /// `serde_json::to_value` 对只含可序列化字段的结构不会失败，失败分支给空数组而不是
    /// `panic!`（库代码零 `unwrap`）。
    #[must_use]
    pub fn to_dict(&self) -> serde_json::Value {
        let entries = match serde_json::to_value(&self.entries) {
            Ok(value) => value,
            Err(_) => serde_json::Value::Array(Vec::new()),
        };
        serde_json::json!({ "version": 1, "entries": entries })
    }

    /// 读档：`from_dict(to_dict())` 往返幂等（§8.4 不变量 2）。
    ///
    /// 返回 `Option<Store>`：`None` 是「加载失败」（缺 `entries` 键或行不成形），由调用方
    /// 按降级纪律落账并当空库处理——**不返回默认表**（§8.4 降级与缺失纪律），故 [`Store`]
    /// 不实现 `Default`。
    #[must_use]
    pub fn from_dict(value: &serde_json::Value) -> Option<Store> {
        let rows = value.get("entries")?;
        let entries: Vec<Entry> = serde_json::from_value(rows.clone()).ok()?;
        Some(Store { entries })
    }

    /// 全库字符数（压缩预算的唯一计量口径）。
    fn total_chars(&self) -> usize {
        self.entries
            .iter()
            .map(|entry| entry.text.chars().count())
            .sum()
    }

    /// 本次压缩的记录：按压缩区间内的**同级游程**生成（区间内每条的档位与其记录逐条相等）。
    fn records(&self) -> Vec<Record> {
        let room = self.entries.len().saturating_sub(RECENT_RAW_KEEP);
        let levels: Vec<Compression> = self
            .entries
            .iter()
            .take(room)
            .map(|entry| entry.level)
            .collect();
        let mut start = 0usize;
        let mut out: Vec<Record> = Vec::new();
        for (edge, pair) in levels.as_slice().array_windows::<2>().enumerate() {
            if pair[0] == pair[1] {
                continue;
            }
            let end = edge.saturating_add(1);
            if pair[0] != Compression::Raw {
                out.push(Record {
                    range: start..end,
                    level: pair[0],
                });
            }
            start = end;
        }
        let Some(last) = levels.last() else {
            return out;
        };
        if start < room && *last != Compression::Raw {
            out.push(Record {
                range: start..room,
                level: *last,
            });
        }
        out
    }

    /// 可见候选池按词法分排序后取前 `top_k`（返回分数与条目副本）。
    ///
    /// `ceiling` 是位置截断的上界（`round > ceiling` 的条目不进池）。
    fn ranked(
        &self,
        agent: &str,
        query: &str,
        top_k: usize,
        ceiling: Option<u32>,
    ) -> Vec<(f32, Entry)> {
        if top_k == 0 {
            return Vec::new();
        }
        let pool: Vec<&Entry> = self
            .entries
            .iter()
            .filter(|entry| visible(entry, agent))
            .filter(|entry| match ceiling {
                Some(hi) => entry.round <= i64::from(hi),
                None => true,
            })
            .collect();
        if pool.is_empty() {
            return Vec::new();
        }
        let mut docs: Vec<(Id, &str)> = Vec::with_capacity(pool.len());
        for (idx, entry) in pool.iter().enumerate() {
            let Ok(raw) = i64::try_from(idx) else {
                continue;
            };
            docs.push((Id::new(raw), entry.text.as_str()));
        }
        let lexical: Vec<(Id, f32)> = Index::build(&docs).search(query, top_k.min(docs.len()));
        let mut scores: Vec<(usize, f32)> = pool
            .iter()
            .enumerate()
            .filter_map(|(idx, _)| {
                let raw = i64::try_from(idx).ok()?;
                let score = lexical
                    .iter()
                    .find(|(id, _)| id.get() == raw)
                    .map_or(0.0, |(_, value)| *value);
                Some((idx, score))
            })
            .collect();
        scores.sort_by(|left, right| {
            right
                .1
                .total_cmp(&left.1)
                .then_with(|| order(pool[left.0], pool[right.0]))
        });
        scores.truncate(top_k);
        scores
            .into_iter()
            .map(|(idx, score)| (score, pool[idx].clone()))
            .collect()
    }
}

impl Facade {
    /// 由记忆库的当前快照构造门面（构造后不再写入，故读面可复现）。
    #[must_use]
    pub fn new(store: &Store) -> Facade {
        Facade {
            store: Store {
                entries: store.entries.clone(),
            },
        }
    }

    /// 位置截断检索：`round > pos.turn_hi` 的条目不得进包（未来事件不泄底）。
    ///
    /// 同参两次调用逐项相等（§11.11.1 硬要求 4）。
    #[must_use]
    pub fn context_for(
        &self,
        agent_name: &str,
        query: &str,
        top_k: usize,
        pos: &Position,
    ) -> Packet {
        let entries = self
            .store
            .ranked(agent_name, query, top_k, Some(pos.turn_hi))
            .into_iter()
            .map(|(_, entry)| entry)
            .collect();
        Packet {
            entries,
            position: *pos,
        }
    }
}

/// 条目对调用方（角色）是否可见。
///
/// 最小口径（规格未逐条给定）：已撤回的条目不进任何包；正文为空的条目无内容可引用；
/// 可见性 = `tags` 含该角色 或 `provenance` 等于该角色 或 `tags` 为空（公共事实）。
fn visible(entry: &Entry, agent: &str) -> bool {
    if entry.retracted || entry.text.trim().is_empty() {
        return false;
    }
    entry.tags.iter().any(|tag| tag == agent) || entry.provenance == agent || entry.tags.is_empty()
}

/// 双时间轴序键的**唯一一处**比较式：发生轴 `round` 优先，记录轴 `recorded_turn` 次之，
/// 再按 `type` / `text` 定序（同键条目也可复现）。所有排序点都复用它。
fn order(left: &Entry, right: &Entry) -> Ordering {
    round_key(left)
        .cmp(&round_key(right))
        .then_with(|| record_key(left).cmp(&record_key(right)))
        .then_with(|| left.r#type.cmp(&right.r#type))
        .then_with(|| left.text.cmp(&right.text))
}

/// 发生时间轴的排序键。
fn round_key(entry: &Entry) -> i64 {
    entry.round
}

/// 记录时间轴的排序键（未记录时退回发生轴）。
fn record_key(entry: &Entry) -> i64 {
    entry.recorded_turn.unwrap_or(entry.round)
}

/// 词法分 + 图增强分（`hits` 的 PPR 权重按条目原子的 id 归属）。
fn combined(score: f32, entry: &Entry, weights: &[(Id, f32)]) -> f32 {
    let boost: f32 = entry
        .atoms
        .iter()
        .filter_map(|atom| atom.parse::<i64>().ok())
        .map(|raw| {
            weights
                .iter()
                .find(|(id, _)| id.get() == raw)
                .map_or(0.0, |(_, weight)| *weight)
        })
        .sum();
    score + boost
}

/// 幂等对账主键：(`type`, `round`, 规范化 `text`, 排序后 `tags`)。
fn identity(entry: &Entry) -> String {
    let mut tags: Vec<&str> = entry.tags.iter().map(String::as_str).collect();
    tags.sort_unstable();
    let mut out = String::new();
    let _ = write!(
        out,
        "{}|{}|{}|{}",
        entry.r#type,
        entry.round,
        normalize(&entry.text),
        tags.join(",")
    );
    out
}

/// 正文规范化：空白折叠（不做大小写折叠、不丢数字——「第1回合 / 第2回合」必须可判别）。
fn normalize(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for word in text.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    out
}

/// 合入同主键的新条目（保留原文与主键，补齐不冲突的观察面）。
fn merge_into(existing: &mut Entry, incoming: &Entry) {
    existing.importance = existing.importance.max(incoming.importance);
    existing.pinned = existing.pinned || incoming.pinned;
    existing.retracted = existing.retracted || incoming.retracted;
    existing.stale = existing.stale || incoming.stale;
    if existing.stale_reason.is_none() {
        existing.stale_reason = incoming.stale_reason.clone();
    }
    if existing.stale_round.is_none() {
        existing.stale_round = incoming.stale_round;
    }
    if existing.recorded_turn.is_none() {
        existing.recorded_turn = incoming.recorded_turn;
    }
    for atom in &incoming.atoms {
        push_unique(&mut existing.atoms, atom);
    }
    for tag in &incoming.tags {
        push_unique(&mut existing.tags, tag);
    }
}

/// 追加去重（保序）。
fn push_unique(list: &mut Vec<String>, value: &str) {
    if !list.iter().any(|known| known == value) {
        list.push(value.to_string());
    }
}

/// 一级压缩：逐条截到 [`SUMMARY_CHARS`] 并标 [`Compression::Summarized`]。
/// 降级账的上下文三元组（叙事域 / 压缩位点；不持运行目录）。
fn ledger_ctx() -> Ctx<'static> {
    Ctx {
        kind: Model::KnowledgeCompress,
        domain: Domain::Storygen,
        run_dir: None,
    }
}

fn summarize(rows: &[Entry]) -> Vec<Entry> {
    rows.iter()
        .map(|entry| {
            let mut copy = entry.clone();
            copy.text = take_chars(&copy.text, SUMMARY_CHARS);
            copy.level = Compression::Summarized;
            copy
        })
        .collect()
}

/// 二级压缩：相邻两条并一条 [`Compression::Merged`]，奇数时最后一条原样保留。
fn merge_pairs(rows: &[Entry]) -> Vec<Entry> {
    let mut out: Vec<Entry> = Vec::with_capacity(rows.len().div_ceil(2));
    // 相邻对的唯一步进写法：`array_windows::<2>()` + `step_by(2)`，不手写下标。
    for pair in rows.array_windows::<2>().step_by(2) {
        let [left, right] = pair;
        out.push(merge_two(left, right));
    }
    if !rows.len().is_multiple_of(2)
        && let Some(last) = rows.last()
    {
        out.push(last.clone());
    }
    out
}

/// 合并两条：正文拼接后截到 [`MERGED_CHARS`]，双时间轴取「最早的记录回合 + 最晚的发生回合」。
fn merge_two(left: &Entry, right: &Entry) -> Entry {
    let mut merged = left.clone();
    let joined = format!("{} {}", left.text, right.text);
    merged.text = take_chars(&joined, MERGED_CHARS);
    merged.level = Compression::Merged;
    merged.round = left.round.max(right.round);
    merged.recorded_turn = left.recorded_turn.or(right.recorded_turn);
    merged.importance = left.importance.max(right.importance);
    merged.pinned = left.pinned || right.pinned;
    merged.retracted = left.retracted || right.retracted;
    merged.stale = left.stale || right.stale;
    if merged.stale_reason.is_none() {
        merged.stale_reason = right.stale_reason.clone();
    }
    if merged.stale_round.is_none() {
        merged.stale_round = right.stale_round;
    }
    for atom in &right.atoms {
        push_unique(&mut merged.atoms, atom);
    }
    for tag in &right.tags {
        push_unique(&mut merged.tags, tag);
    }
    merged
}

/// 取前 `limit` 个字符；被截断时补省略号（按字符而非字节计）。
fn take_chars(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_string();
    }
    let mut out = String::with_capacity(limit.saturating_mul(4));
    out.extend(text.chars().take(limit));
    out.push('…');
    out
}
