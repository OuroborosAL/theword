//! 跨章漂移账：`Ledger` 记一笔、`ranked` 给出可排序清单、`directive` 出打回指令。
//!
//! 四条结构纪律：
//!
//! 1. **本模块的 `Severity` 与 `novel::writers_room::Severity` 是两个独立闭集**（三档 vs 四档），
//!    引用时必须写全模块路径（`05-涌现叙事与小说构造.md:417`）。
//! 2. **漂移类型闭集不在 novel 侧另立**：`Entry::kind` 的字段类型是
//!    `narrative_primitives::textsets::Kind`（六变体，`08:1803-1812`）；本模块只持三张以枚举变体
//!    为键的映射（`of_dim` 维度→漂移 / `of_category` 类别→漂移 / `base` 漂移→基线严重度），
//!    键是 `Dim` / `Kind` 变体，**不是**自由字符串（`novel.md:724-726`）。
//! 3. **无全局**：账本是调用方持有的 owned 值；本模块零模块级 `static`、零 `LazyLock`
//!    （`novel.md:729-730`；§4.0 的只读登记表没有 novel 的条目）。
//! 4. **累积才叫漂移**：同一 `(Kind, detail)` 在**新的一章**再次出现才计一次；同一章里被打回三稿
//!    那是三稿不是三章，不据此升级（参照 `storygen/drift.py:124-133`）。第 3 次出现升一级
//!    （`ESCALATE_AT = 3`，参照 `:76`）。
//!
//! 记账面（`novel.md:735` 的新特性指令）：累积计数用 `HashMap`，键是 `(Kind, detail)` 二元组，
//! **不用字符串清单**；排序走 `sort_by` 且排序键是私有 `Severity::rank`（不用 `as` 截断）。
//! 输出序**从不**取自哈希表迭代序——表只供计数与首末章号查询，清单序由入账序（`Vec`）决定。
//!
//! 一处子层注记：`of_category` 的入参是 `crate::constory::Grade`，**不**在本模块
//! 新造类别闭集（`novel.md:724-726` 的「类别→漂移」映射本来就要一个类别键）。这条 `use` 边与
//! `crate::chapter_gate` 引用同一个类型的那条边同源（`crates/novel/src/chapter_gate.rs:41`）：
//! S8 子层白名单（`00-实施总纲.md:459`）没有逐条列出它，但 crate 内既有先例如此，且本模块只
//! 借出变体做键、不借它的任何函数——若规格侧要把这条边收进白名单，改的是白名单而不是本模块。

//! 两处待定口径（规格未定，本件取最小实现并注明依据）：
//!
//! - **闪回豁免的落法**：参照实现的 `EXEMPT_TYPES` 是「闪回段跳过地点/时间校验」的两类
//!   （`storygen/drift.py:75`），而闪回判定本身已随词表退役恒为 `False`（同文件 `:39-44`）。
//!   本件把这两类以 `Kind` 变体表（私有 `exempt`）表达，语义落为「豁免类照常入账但不累积升级」
//!   ——转场没交代不是累积毛病，不因重复而升到 `High`。
//! - **同批重复**：同一 `observe` 调用里同一 `(Kind, detail)` 出现多次只记一笔（同章不是新的一次）。

use std::collections::HashMap;

// 本模块只 `use`，不得就地定义。定义点与文档正文见 `kernel_schema::tuning`。
use kernel_schema::tuning::{DETAIL_CAP, ESCALATE_AT};
use narrative_primitives::textsets::{Dim, Kind};
use serde::{Deserialize, Serialize};

use crate::constory::Grade;

// 漂移严重度闭集：三档，与 `novel::writers_room::Severity` 是两个闭集
// （`05-涌现叙事与小说构造.md:417`）。落盘串取 snake_case（规格未固定串名，待定口径）。
kernel_schema::wire_closed_set!(Severity {
    Low => "low",
    Medium => "medium",
    High => "high",
});

impl Severity {
    /// 序位：`Low` = 0 / `Medium` = 1 / `High` = 2（升序即严重度序）。
    ///
    /// 排序键用序位，不靠变体声明序，也不用 `as` 做截断。私有：序位是实现细节，
    /// 公开面只有规格逐字给的三个变体（`novel.md:684-690`）。
    const fn rank(self) -> u8 {
        match self {
            Severity::Low => 0,
            Severity::Medium => 1,
            Severity::High => 2,
        }
    }

    /// 升一级：`Low → Medium → High`，`High` 封顶（参照 `storygen/drift.py:79-80`）。
    const fn bump(self) -> Severity {
        match self {
            Severity::Low => Severity::Medium,
            Severity::Medium => Severity::High,
            Severity::High => Severity::High,
        }
    }
}

/// 一条漂移：类型 + 章号 + 严重度 + 人读细节。
///
/// `kind` 的字段类型是 [`Kind`]（`narrative_primitives::textsets`），novel 侧不另立漂移类型闭集。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// 漂移类型（六变体闭集，变体序即账序）。
    pub kind: Kind,
    /// 本行的章号：入账行是该次出现的章号，`ranked` 行是该漂移**最近一次**出现的章号。
    pub chapter_no: u32,
    /// 该条漂移在本行的严重度（累积到第 3 次时升一级）。
    pub severity: Severity,
    /// 人读细节（去首尾空白后截到 60 个字符）。
    pub detail: String,
}

/// 账本：调用方持有的 owned 值，无全局。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ledger {
    /// 逐行账：每次「新的一章出现」追加一行（清单序的唯一来源）。
    entries: Vec<Entry>,
    /// 累积表：`(Kind, detail)` → 章数 / 首章 / 末章 / 末次严重度（只供查询，不供排序）。
    tally: HashMap<(Kind, String), Tally>,
}

/// 单条漂移的累积面（模块私有：账本的计数值，不是公开接口）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Tally {
    /// 已入账的章数。
    count: usize,
    /// 首次出现的章号。
    first: u32,
    /// 最近一次出现的章号。
    last: u32,
    /// 最近一次的严重度（含升级）。
    severity: Severity,
}

impl Ledger {
    /// 缺陷列表 → 漂移条目；返回本批新增或命中的条目（严重度已含升级）。
    ///
    /// 确定性：同一 `(violations, chapter_no, kind)` 在**同状态的账本**上两次调用产出逐字相等
    /// （纯派生：无随机、无时间、无哈希序，键序由输入序决定）。
    ///
    /// 同一章内的重复不追加行（三稿不是三章）；去空白后为空串的细节被跳过。
    pub fn observe(&mut self, violations: &[String], chapter_no: u32, kind: Kind) -> Vec<Entry> {
        let keys = keys_of(violations, kind);
        let mut out: Vec<Entry> = Vec::with_capacity(keys.len());
        for (kind, detail) in keys {
            let key = (kind, detail.clone());
            let known = self.tally.get(&key).copied();
            if let Some(prev) = known
                && prev.last == chapter_no
            {
                // 同一章：不追加、不升级，回本批当前行（严重度取最近判定值）。
                out.push(Entry {
                    kind,
                    chapter_no,
                    severity: prev.severity,
                    detail,
                });
                continue;
            }
            let mut severity = match known {
                Some(prev) => prev.severity,
                None => base(kind),
            };
            // 豁免类照常入账，但不因累积而升级（见模块文档待定口径第 1 条）。
            let count = known.map_or(1, |prev| prev.count.saturating_add(1));
            if !exempt(kind) && count >= ESCALATE_AT {
                severity = severity.bump();
            }
            let first = known.map_or(chapter_no, |prev| prev.first);
            let row = Tally {
                count,
                first,
                last: chapter_no,
                severity,
            };
            // 累积表的写入是纯 upsert：旧值已在本轮开头经 `known` 读出，替换它不带来任何新信号，
            // 故用 `and_modify` / `or_insert` 两支显式表达「覆盖已有行 / 首次建行」。
            self.tally
                .entry(key)
                .and_modify(|slot| *slot = row)
                .or_insert(row);
            let entry = Entry {
                kind,
                chapter_no,
                severity,
                detail,
            };
            self.entries.push(entry.clone());
            out.push(entry);
        }
        out
    }

    /// 可排序清单：按 `(kind, detail)` 归并成一行，严重度降序 → 出现次数降序 → 最近章号降序
    /// → 类型落盘串 → 细节（后两项只为让不同漂移的次序也确定）。
    ///
    /// 归并行的 `chapter_no` 是该漂移最近一次出现的章号，`severity` 是最近判定值。
    #[must_use]
    pub fn ranked(&self) -> Vec<Entry> {
        let keys = keys_of_iter(
            self.entries
                .iter()
                .map(|row| (row.kind, row.detail.as_str())),
        );
        let mut rows: Vec<(usize, Entry)> = Vec::with_capacity(keys.len());
        for (kind, detail) in keys {
            let Some(tally) = self.tally.get(&(kind, detail.clone())) else {
                continue;
            };
            rows.push((
                tally.count,
                Entry {
                    kind,
                    chapter_no: tally.last,
                    severity: tally.severity,
                    detail,
                },
            ));
        }
        rows.sort_by(|left, right| {
            let (left_count, left_row) = left;
            let (right_count, right_row) = right;
            right_row
                .severity
                .rank()
                .cmp(&left_row.severity.rank())
                .then_with(|| right_count.cmp(left_count))
                .then_with(|| right_row.chapter_no.cmp(&left_row.chapter_no))
                .then_with(|| left_row.kind.as_str().cmp(right_row.kind.as_str()))
                .then_with(|| left_row.detail.cmp(&right_row.detail))
        });
        rows.into_iter().map(|(_, row)| row).collect()
    }

    /// 打回重写用的一段指令（消费者：修订提示词）。单次 `format!` 产出整段。
    ///
    /// 指令里带严重度、漂移类型、首次/最近章号、累积次数与细节：修订方据此知道「先修哪条、
    /// 犯了几次」（参照 `storygen/drift.py:157-170` 的指令形态）。
    #[must_use]
    pub fn directive(&self, top: &Entry) -> String {
        let tally = self.tally.get(&(top.kind, top.detail.clone()));
        let first = tally.map_or(top.chapter_no, |row| row.first);
        let count = tally.map_or(0, |row| row.count);
        format!(
            "跨章漂移(按严重度排序, 逐条修, 不得再犯): - [{}] {}(第{}章起, 已 {} 次, 最近第{}章): {}",
            top.severity.as_str(),
            top.kind.as_str(),
            first,
            count,
            top.chapter_no,
            top.detail
        )
    }
}

/// 维度 → 漂移：六维规则闸的每一维落到一种漂移类型（`05-涌现叙事与小说构造.md:518`）。
///
/// 键是 [`Dim`] 变体、值是 [`Kind`] 变体，**不是**自由字符串（`novel.md:724-726`）。
/// 对照参照实现的 `DIM_TYPE`（`storygen/drift.py:66-68`）。
///
/// 公开：`observe` 收的是已定好的 `Kind`（`novel.md:711-718`），维度到漂移这一跳因此落在
/// 调用侧，本函数是它的唯一实现（规格声明的三张映射里的第一张，不另立第二份）。
#[must_use]
pub const fn of_dim(dim: Dim) -> Kind {
    match dim {
        Dim::Location => Kind::LocationDrift,
        Dim::Knowledge => Kind::KnowledgeDrift,
        Dim::Timeline => Kind::TimelineDrift,
        Dim::Relation => Kind::RelationDrift,
        Dim::Item => Kind::ItemDrift,
        Dim::Continuity => Kind::ContinuityDrift,
    }
}

/// 类别 → 漂移：五维一致性（ConStory）的类别落到一种漂移类型
/// （`05-涌现叙事与小说构造.md:518`；对照参照实现的 `CATEGORY_TYPE`，`storygen/drift.py:69-71`）。
#[must_use]
pub const fn of_category(category: Grade) -> Kind {
    match category {
        Grade::Timeline => Kind::TimelineDrift,
        Grade::Character => Kind::ContinuityDrift,
        Grade::Worldview => Kind::KnowledgeDrift,
        Grade::Fact => Kind::ItemDrift,
        Grade::Style => Kind::ContinuityDrift,
    }
}

/// 漂移 → 基线严重度（`05-涌现叙事与小说构造.md:518` 三张映射的第三张）。
///
/// 越权是不可辩解的取高档；地点/时间/关系/物品多半是转场与归属没交代，取中档；
/// 连续性取低档（对照参照实现的 `BASE_SEVERITY`，`storygen/drift.py:72-74`）。
const fn base(kind: Kind) -> Severity {
    match kind {
        Kind::KnowledgeDrift => Severity::High,
        Kind::LocationDrift | Kind::TimelineDrift | Kind::RelationDrift | Kind::ItemDrift => {
            Severity::Medium
        }
        Kind::ContinuityDrift => Severity::Low,
    }
}

/// 豁免类：不累积升级的两类漂移（转场没交代不是累积毛病）。
///
/// 以 [`Kind`] 变体表表达，不引字符串清单（`novel.md:729`；对照参照实现的 `EXEMPT_TYPES`，
/// `storygen/drift.py:75`）。
const fn exempt(kind: Kind) -> bool {
    matches!(kind, Kind::LocationDrift | Kind::TimelineDrift)
}

/// 一批缺陷 → 去重后的 `(Kind, detail)` 键（保输入序，空细节跳过）。
fn keys_of(violations: &[String], kind: Kind) -> Vec<(Kind, String)> {
    keys_of_iter(violations.iter().map(|raw| (kind, raw.as_str())))
}

/// 键去重的单点实现：`(kind, detail)` 相同即同一漂移，保首见序。
fn keys_of_iter<S: AsRef<str>>(pairs: impl Iterator<Item = (Kind, S)>) -> Vec<(Kind, String)> {
    let mut keys: Vec<(Kind, String)> = Vec::new();
    for (kind, raw) in pairs {
        let detail = clip(raw.as_ref());
        if detail.is_empty() {
            continue;
        }
        let key = (kind, detail);
        if !keys.contains(&key) {
            keys.push(key);
        }
    }
    keys
}

/// 去首尾空白并截到 `DETAIL_CAP` 个字符（按字符截，不切坏多字节边界）。
fn clip(text: &str) -> String {
    let trimmed = text.trim();
    if trimmed.chars().count() <= DETAIL_CAP {
        return trimmed.to_string();
    }
    let mut out = String::with_capacity(DETAIL_CAP * 3);
    for (index, ch) in trimmed.chars().enumerate() {
        if index >= DETAIL_CAP {
            break;
        }
        out.push(ch);
    }
    out
}
