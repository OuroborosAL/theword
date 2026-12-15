//! 角色意图层：待办一等状态（`Item` / `Book`）、决策策略、前置状态修复、动作终态性。
//!
//! 层级：S6（sim 子包），`drives`（目标强度）由调用方接入；本模块自身零 LLM、零 IO、
//! 零随机源。
//!
//! 错误面：§3.2.1 表二无 `intents` 行 ⇒ [`decide`] / [`repair_state`] / [`is_terminal`] 都不
//! 返回 `Result`；[`Item::transition`] 的非法转移用**模块内的值类型**
//! `Violation { from, to }` 表达（不是 `Result<(), Status>` 那种把状态重复一遍的载荷）；
//! 非法转移不改变条目状态——非法转移是**可核对的值**，不是「静默吞掉」。
//!
//! 闭集：`Status` 四变体、`Strategy` 两变体都由 `kernel_schema::wire_closed_set!` 从一张表
//! 展开（变体 + 落盘串 + `ALL` + `WIRE` + `as_str` + `TryFrom<&str>`），不手写 `enum` 与
//! 手写 `ALL` 表（`rewrite/RUST-FEATURES.md`「闭集与穷尽 match」）。

// 闭集宏的展开点需要 `Serialize` / `Deserialize` 在作用域内（`derive` 与 `#[serde(rename)]`
// 都按展开点的名字解析，见 `kernel_schema::consts` 的宏文档）。
use kernel_schema::tuning::PRIORITY_DEFAULT;
use serde::{Deserialize, Serialize};

// 待办状态闭集（四变体）。
//
// 落盘串取 python 版 `STATUSES`（`storygen/sim/intents.py:25`）。不加 `#[non_exhaustive]`：
// 新增变体要让编译器在每处 `match` 报错。枚举自身的文档由宏展开产出，故此处用行注释。
kernel_schema::wire_closed_set!(Status {
    Open => "open",
    Doing => "doing",
    Done => "done",
    Dropped => "dropped",
});

// 决策策略闭集（两变体）：`Full` 可产生写动作，`ReadOnly` 只观察不出牌。
//
// 落盘串取 python 版 `STRATEGIES`（`storygen/sim/intents.py:82`）。
// 枚举自身的文档由宏展开产出，故此处用行注释。
kernel_schema::wire_closed_set!(Strategy {
    Full => "full",
    ReadOnly => "readonly",
});

/// 非法转移的错误面：自带当前态与目标态，调用方据此判「该重规划还是该丢弃」。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Violation {
    /// 转移前的当前态（非法转移不改状态，故它等于条目原状态）。
    pub from: Status,
    /// 想转到的目标态。
    pub to: Status,
}

/// 待办条目。
///
/// 字段面逐字取规格 §3 的类型面：`text` / `status` / `priority` / `agent`。字段是 `pub`
/// （构造由调用方给结构体字面量），但**状态只经 [`Item::transition`] 改变、条目只经
/// [`Book`] 增删**（§8.6 边界 3）。
#[derive(Clone, Debug)]
pub struct Item {
    /// 待办正文（键面：`Book::archive` / `Book::is_terminal` 按它逐字比对）。
    pub text: String,
    /// 当前状态。
    pub status: Status,
    /// 优先级（`0..=1`；越界由 [`repair_state`] 钳回）。
    pub priority: f32,
    /// 提出这条待办的角色。
    pub agent: String,
}

impl Item {
    /// 状态转移；四变体的转移穷尽（`match` 强制）。
    ///
    /// 合法转移（其余一律 `Err(Violation { from, to })`，且**不改状态**）：
    ///
    /// | 当前 | 可到 |
    /// |---|---|
    /// | `Open` | `Open` / `Doing` / `Done` / `Dropped` |
    /// | `Doing` | `Doing` / `Done` / `Dropped` |
    /// | `Done` | 仅 `Done`（终态） |
    /// | `Dropped` | 仅 `Dropped`（终态） |
    ///
    /// 同名目标（`to == self.status`）视为幂等成功，不算非法——重放同一条转移不应报错。
    pub fn transition(&mut self, to: Status) -> Result<(), Violation> {
        // 穷尽 `match`：`Status` 新增变体时这里编译报错，不会静默放过未定义转移。
        let legal = match self.status {
            Status::Open => {
                matches!(
                    to,
                    Status::Open | Status::Doing | Status::Done | Status::Dropped
                )
            }
            Status::Doing => matches!(to, Status::Doing | Status::Done | Status::Dropped),
            Status::Done => to == Status::Done,
            Status::Dropped => to == Status::Dropped,
        };
        if !legal {
            return Err(Violation {
                from: self.status,
                to,
            });
        }
        self.status = to;
        Ok(())
    }
}

/// 待办本：新增 / 归档 / 终态判定的唯一入口（§8.6 边界 3）。
///
/// 字段全私有（§4.0 可见性纪律）：条目只能经 [`Book::add`] 进入、只能经
/// [`Book::archive`] 归档；读侧只给 [`Book::is_terminal`] 与 [`decide`]。
#[derive(Debug, Default)]
pub struct Book {
    /// 条目表（唯一写入口是本模块的 `pub fn`）。
    items: Vec<Item>,
}

impl Book {
    /// 新增待办（唯一的新增口）。
    ///
    /// 只追加、不改既有条目：`text` 的重名由 [`Book::archive`] 与 [`repair_state`] 两处收敛
    /// （归档口是唯一的「置终态」写入口，`add` 不越位改状态）。因此同一正文可能短暂存有多条
    /// 非终态条目，此时 [`Book::is_terminal`] 判为 `false`（键面闭合后的确定性答案）。
    pub fn add(&mut self, item: Item) {
        self.items.push(item);
    }

    /// 归档待办（唯一的归档口）：把该正文的**全部**在册条目置为 `Done`。
    ///
    /// 已终态（`Done` / `Dropped`）的条目不重写；未在册的正文无动作、不报错（§3 `intents.rs`
    /// 错误面：本模块不设 `Result` 失败面）。
    pub fn archive(&mut self, text: &str) {
        for item in self.items.iter_mut().filter(|item| item.text == text) {
            if is_terminal(item) {
                continue;
            }
            let _ = item.transition(Status::Done); // 已申报 §11.16.9 #11
        }
    }

    /// 终态判定：该正文的在册条目是否已全部归档（无该正文 ⇒ `false`）。
    pub fn is_terminal(&self, text: &str) -> bool {
        let mut found = false;
        for item in self.items.iter().filter(|item| item.text == text) {
            found = true;
            if !is_terminal(item) {
                return false;
            }
        }
        found
    }
}

/// 决策：`Full` 可产生写动作，`ReadOnly` 不产生写动作。
///
/// `Full` 返回该角色**可执行**的条目（非终态），排序键是「状态序」（`Doing` 先于 `Open`）
/// 再按优先级降序，同键保持台账序（稳定排序）；等价于 python `pick_todo` 的 `doing` 优先 +
/// `priority` 降序口径（`storygen/sim/intents.py:55-63`）。`ReadOnly` 返回空表：签名只回
/// `Vec<Item>` 而没有「观察动作」位，空表即「不产生写动作」的可断言形态（python 版的
/// observe 字典见 `storygen/sim/intents.py:93-99`，本模块不引入动作类型面）。
///
/// 入参是 `&Book`，本函数**不可能**改写台账——写动作由调用方拿返回值执行。
#[must_use]
pub fn decide(book: &Book, strategy: Strategy, agent: &str) -> Vec<Item> {
    if strategy == Strategy::ReadOnly {
        return Vec::new();
    }
    let mut picked: Vec<Item> = book
        .items
        .iter()
        .filter(|item| item.agent == agent && !is_terminal(item))
        .cloned()
        .collect();
    picked.sort_by(|left, right| {
        rank(left)
            .cmp(&rank(right))
            .then_with(|| right.priority.total_cmp(&left.priority))
    });
    picked
}

/// 前置状态修复：出牌前把台账修到「可执行」，返回修复条目数。
///
/// 两件修复各只有一处实现：
///
/// 1. **优先级钳界**：`priority` 钳到 `0..=1`，`NaN` 归 `PRIORITY_DEFAULT`；
/// 2. **重名归档**：同一 `text` 有多条非终态条目时，除**第一条**外全部置 `Done`
///    （键面闭合，§8.6 边界 3）。
pub fn repair_state(book: &mut Book) -> usize {
    let mut fixed = 0_usize;
    let mut seen: Vec<String> = Vec::new();
    for item in &mut book.items {
        let clamped = clamp(item.priority);
        if clamped.to_bits() != item.priority.to_bits() {
            item.priority = clamped;
            fixed += 1;
        }
        if is_terminal(item) {
            continue;
        }
        if seen.contains(&item.text) {
            let _ = item.transition(Status::Done); // 已申报 §11.16.9 #12
            fixed += 1;
        } else {
            seen.push(item.text.clone());
        }
    }
    fixed
}

/// 终态判定（条目级）：`Done` / `Dropped` 是终态，`Open` / `Doing` 不是。
///
/// 穷尽 `match`（新增变体即编译报错），与 [`Book::is_terminal`] 共用同一条判据：
/// 后者只按正文查条目，终态的事实只在这里定义一次。
#[must_use]
pub fn is_terminal(item: &Item) -> bool {
    match item.status {
        Status::Open | Status::Doing => false,
        Status::Done | Status::Dropped => true,
    }
}

/// 决策排序键：`Doing` 先于 `Open`（python `pick_todo` 的两段口径收成一个数）。
fn rank(item: &Item) -> u8 {
    match item.status {
        Status::Doing => 0,
        Status::Open => 1,
        // 终态条目在 `decide` 之前已被过滤；这里给同值只为穷尽 `match`。
        Status::Done | Status::Dropped => 2,
    }
}

/// 优先级钳制：`NaN` 归默认值，其余钳到 `0..=1`（修复口与决策口的同一处口径）。
fn clamp(priority: f32) -> f32 {
    if priority.is_nan() {
        return PRIORITY_DEFAULT;
    }
    priority.clamp(0.0, 1.0)
}
