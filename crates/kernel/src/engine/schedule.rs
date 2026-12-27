//! 纯调度数学：组件序 / 预算五档 / 环序 / 事件队列。
//!
//! 纪律：

use std::cmp::{Ordering, Reverse};
use std::collections::{BTreeSet, BinaryHeap, HashMap};

use crate::schema::consts::HOURS_PER_DAY;
use crate::schema::model::{Class, Part, Why};
use serde::{Deserialize, Serialize};

use crate::engine::clock::Clock;

/// 判定链步数：四步（`Classify` / `Cause` / `Consequences` / `Agency`）。
///
/// 与 `world::mech::judge::Step::ALL.len()` 相等，由 world_mech 侧断言钉住
/// （Step 在 L3，L2 不得引用，见 04-世界推演.md:499）。
pub use crate::schema::tuning::KERNEL_ENGINE_JUDGE_STEPS as JUDGE_STEPS;

/// 纯数据配置：回合内不再解析配置（04-世界推演.md:180）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// 缺省组件序（五组件）。
    pub component_order_default: Vec<Part>,
    /// 按回合类的组件序覆盖（键须 ∈ `Class` 五值闭集）。
    pub component_order_per_class: HashMap<Class, Vec<Part>>,
    /// 预算五档：每回合判定槽数（缺省档 `Regular`）。
    pub budget_tiers: HashMap<Class, u32>,
    /// 不适用组件的记账原因（取 L1 的 `Why` 三值闭集，不新增闭集）。
    pub na_mode: Why,
}

/// 环序模式闭集（参照实现 `worldsim/schedule.py:79` 的 `ACTING_MODES`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// 定环序：选谁由游标决定。
    RoundRobin,
    /// 选取权在注入的选择器（`Order::next_by`），不留 trait object 热路径。
    Llm,
}

/// 行动环序：owned 值，字段私有（04-世界推演.md:393）。
#[derive(Clone, Debug)]
pub struct Order {
    /// 在册者名单（登记序）。
    ring: Vec<String>,
    /// 游标：指向环序下一人。
    cursor: usize,
    /// 模式：定环序 / 选取权在注入的选择器。
    mode: Mode,
}

/// 浮点全序包装（`BinaryHeap` 的键需要 `Ord`）。
///
/// `Ord` 与 `PartialEq` 同源：都用 `f64::total_cmp`。**不派生 `PartialEq`**——派生等值
/// 把 `-0.0` 与 `0.0` 判相等，而 `total_cmp` 把两者判不等，二者不一致会破坏 `Eq`
/// 契约（`BinaryHeap` / `BTreeSet` 的键要求 `Eq` 与 `Ord` 一致）。
#[derive(Clone, Copy, Debug)]
pub struct Ordered(pub f64);

impl PartialEq for Ordered {
    fn eq(&self, other: &Self) -> bool {
        self.0.total_cmp(&other.0) == Ordering::Equal
    }
}

impl Eq for Ordered {}

impl Ord for Ordered {
    fn cmp(&self, other: &Self) -> Ordering {
        self.0.total_cmp(&other.0)
    }
}

impl PartialOrd for Ordered {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// 事件队列：纯内存索引，队内去重（04-世界推演.md:404）。
///
/// 持久化载体仍是 `events.jsonl` 真源；本结构只是内存索引（零 IO）。
#[derive(Clone, Debug, Default)]
pub struct Queue {
    /// 事件堆：键为（事件时刻, eid），堆顶最小。
    ///
    /// `BinaryHeap` 是**大顶堆**，故键整体包一层 [`Reverse`] 才是「堆顶最小」：
    /// 事件时刻最小者先出；同一时刻按 `eid` 升序（规格 §3 `schedule.rs` 行为规则 8
    /// 「`pop_due(t)` 只取 `<= t` 的事件并保持入队序」，04-世界推演.md:469-412）。
    /// 该字段私有，`Reverse` 不出现在任何公开签名上。
    queue: BinaryHeap<Reverse<(Ordered, i64)>>,
    /// 已入队的事件号（队内去重）。
    scheduled: BTreeSet<i64>,
}

/// 调度的错误面：三变体，枚举化，**变体集冻结**（01-契约与错误面.md:170）。
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// 重名登记：在册者已存在。
    #[error("actor already registered: {name}")]
    DuplicateActor {
        /// 被拒的登记名（已存在的那一个）。
        name: String,
    },
    /// 不在册：移除 / 选取回了一个没登记的名字。
    #[error("actor not registered: {name}")]
    NotRegistered {
        /// 没登记的名字。
        name: String,
    },
    /// 在册无人 / 组件序为空 / 选择器无可返回者。
    #[error("acting order is empty")]
    Empty,
}

/// 组件序：按类覆盖优先，否则取缺省序。
pub fn component_order(cfg: &Config, class: Class) -> Result<Vec<Part>, Error> {
    let seq = match cfg.component_order_per_class.get(&class) {
        Some(over) => over,
        None => &cfg.component_order_default,
    };
    if seq.is_empty() {
        return Err(Error::Empty);
    }
    Ok(seq.clone())
}

/// 预算取档：每回合判定槽数。
pub fn budget_for(cfg: &Config, class: Class) -> Result<u32, Error> {
    match cfg.budget_tiers.get(&class) {
        Some(slots) => Ok(*slots),
        None => Err(Error::NotRegistered {
            name: class_name(class),
        }),
    }
}

/// 档字面名：`Class` 未导出落盘串（serde 无 `rename`），故取其 `Debug` 字面
/// （`Class::Reaction` ⇒ `"Reaction"`）。
fn class_name(class: Class) -> String {
    format!("{class:?}")
}

impl Order {
    /// 新建环序（在册无人）。
    pub fn new(mode: Mode) -> Self {
        Self {
            ring: Vec::new(),
            cursor: 0,
            mode,
        }
    }

    /// 登记一个在册者；重名 ⇒ `Err(Error::DuplicateActor { .. })`。
    pub fn add_actor(&mut self, name: &str) -> Result<(), Error> {
        if self.ring.iter().any(|held| held == name) {
            return Err(Error::DuplicateActor {
                name: name.to_string(),
            });
        }
        self.ring.push(name.to_string());
        Ok(())
    }

    /// 移出一个在册者；不在册 ⇒ `Err(Error::NotRegistered { .. })`。
    ///
    /// 移除后游标按位次回退（移除点在游标之前时），再对在册人数取模；移除末位不留
    /// 悬垂游标（参照实现 `worldsim/schedule.py:243-249`）。
    pub fn remove_actor(&mut self, name: &str) -> Result<(), Error> {
        let Some(idx) = self.ring.iter().position(|held| held == name) else {
            return Err(Error::NotRegistered {
                name: name.to_string(),
            });
        };
        self.ring.remove(idx);
        if idx < self.cursor {
            self.cursor = self.cursor.saturating_sub(1);
        }
        self.cursor = if self.ring.is_empty() {
            0
        } else {
            self.cursor % self.ring.len()
        };
        Ok(())
    }

    /// 取下一个（环序下一人，并推游标）。
    ///
    /// 两模式同义：环序下一人由游标给出。`Llm` 模式的「选谁」另由
    /// [`Order::next_by`] 的注入选择器决定（04-世界推演.md:448-402）。在册无人 ⇒
    /// `Err(Error::Empty)`。
    // 方法名由规格钉死（specs/kernel_engine.md:700 `pub fn next(&mut self)`），
    // 与 `Iterator::next` 只是同名，语义是「环序下一位」，不实现该 trait。
    #[expect(
        clippy::should_implement_trait,
        reason = "规格钉死方法名 next（specs/kernel_engine.md:700），语义非迭代器"
    )]
    pub fn next(&mut self) -> Result<&str, Error> {
        if self.ring.is_empty() {
            return Err(Error::Empty);
        }
        let idx = self.cursor % self.ring.len();
        let next_cursor = (idx + 1) % self.ring.len();
        match self.mode {
            Mode::RoundRobin | Mode::Llm => self.cursor = next_cursor,
        }
        Ok(self.ring[idx].as_str())
    }

    /// 取下一个（用注入的选择器在在册者中选）。
    ///
    /// 选择器以泛型参数注入，**不留 trait object 热路径**（04-世界推演.md:402）：
    /// `S: Fn(&[&str]) -> Option<&str>`。在册无人 ⇒ `Err(Error::Empty)`；选择器回
    /// `None` ⇒ `Err(Error::Empty)`（无可返回者，不返回空串）；选择器回了一个不在册的
    /// 名字 ⇒ `Err(Error::NotRegistered { .. })`。
    ///
    /// 规格签名 `S: Fn(&[&str]) -> Option<&str>` 的省略写法里有两个省略生命周期
    /// （外层切片与内层 `&str`），返回值的 `&str` 因此无法判定借自哪一个（E0106）。
    /// 这里把消歧只写成显式 HRTB（`for<'a> Fn(&'a [&'a str]) -> Option<&'a str>`），
    /// 语义仍是「选一个在册名字」，不引入新类型、不改调用面。
    pub fn next_by<S>(&mut self, pick: S) -> Result<&str, Error>
    where
        S: for<'a> Fn(&'a [&'a str]) -> Option<&'a str>,
    {
        if self.ring.is_empty() {
            return Err(Error::Empty);
        }
        let names: Vec<&str> = self.ring.iter().map(String::as_str).collect();
        let Some(picked) = pick(&names).map(String::from) else {
            return Err(Error::Empty);
        };
        let Some(idx) = self.ring.iter().position(|held| *held == picked) else {
            return Err(Error::NotRegistered { name: picked });
        };
        Ok(self.ring[idx].as_str())
    }

    /// 窥视下一个（**不推游标**）。
    ///
    /// 在册无人 ⇒ `Err(Error::Empty)`。
    pub fn peek(&self) -> Result<&str, Error> {
        if self.ring.is_empty() {
            return Err(Error::Empty);
        }
        Ok(self.ring[self.cursor % self.ring.len()].as_str())
    }

    /// 在册者名单（登记序）。
    pub fn actors(&self) -> &[String] {
        &self.ring
    }
}

/// 调度队列条目快照：绝对世界时刻 `(day, hour)` 与事件号 `eid`。
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QueueItem {
    /// 世界日序（0 起）。
    pub day: u32,
    /// 日内小时数（通常在 `[0, 24)`）。
    pub hour: f64,
    /// 事件号。
    pub eid: i64,
}

/// 将 `(day, hour)` 折叠为单调绝对小时键（`day * 24 + hour`）。
///
/// 非有限或负小时数返回 `None`；`day = 0` 时与旧 `schedule(hour, eid)` 完全同值。
fn abs_hour(day: u32, hour: f64) -> Option<f64> {
    if !hour.is_finite() || hour < 0.0 {
        return None;
    }
    let abs = f64::from(day) * HOURS_PER_DAY + hour;
    if abs.is_finite() { Some(abs) } else { None }
}

/// 将非负绝对小时拆回 `(day, hour)`（零裸 `as`）。
fn split_abs_hour(abs: f64) -> (u32, f64) {
    if !abs.is_finite() || abs < 0.0 {
        return (0, abs);
    }
    let days_f = (abs / HOURS_PER_DAY).floor();
    let day = saturating_floor_u32(days_f);
    let hour = (abs - f64::from(day) * HOURS_PER_DAY).max(0.0);
    (day, hour)
}

/// 将非负有限浮点下取整并饱和转换为 `u32`（零裸 `as`、零分配）。
fn saturating_floor_u32(val: f64) -> u32 {
    if !val.is_finite() || val <= 0.0 {
        return 0;
    }
    let floor = val.floor();
    if floor >= f64::from(u32::MAX) {
        return u32::MAX;
    }
    let mut rem = floor;
    let mut out = 0u32;
    let mut bit = 32u32;
    while bit > 0 {
        bit -= 1;
        let place = 1u32 << bit;
        let place_f = f64::from(place);
        if rem >= place_f {
            rem -= place_f;
            out |= place;
        }
    }
    out
}

impl Queue {
    /// 新建空队列。
    pub fn new() -> Self {
        Self::default()
    }

    /// 入队；同一 `eid` 二次入队**不重复**（队内去重，`scheduled: BTreeSet<i64>`）。
    ///
    /// 二次入队按幂等处理：不再加一条，也不报错——`schedule::Error` 的变体集已冻结
    /// （`DuplicateActor` / `NotRegistered` / `Empty`），没有「事件重复」变体，
    /// 故此处不新造变体（依据 04-世界推演.md:448-412 与 D4 裁决）。
    pub fn schedule(&mut self, evt_time: f64, eid: i64) -> Result<(), Error> {
        if !self.scheduled.insert(eid) {
            return Ok(());
        }
        self.queue.push(Reverse((Ordered(evt_time), eid)));
        Ok(())
    }

    /// 取出到期事件（`<= t`），按堆键（事件时刻, eid）升序返回。
    ///
    /// 事件时刻单调递增时，该序即入队序；同一时刻按 `eid` 升序。出队的事件号从去重
    /// 集合中移除，可再次入队。
    pub fn pop_due(&mut self, t: f64) -> Vec<i64> {
        let mut out = Vec::new();
        while let Some((time, eid)) = self.earliest()
            && time <= t
        {
            let _ = self.queue.pop(); // 已申报 §11.16.9 #2
            self.scheduled.remove(&eid);
            out.push(eid);
        }
        out
    }

    /// 按绝对世界时刻 `(day, hour)` 入队；同一 `eid` 二次入队幂等去重。
    ///
    /// 内部键为 `f64::from(day) * HOURS_PER_DAY + hour`，跨午夜不回绕错乱；
    /// `hour` 非有限或为负 ⇒ `Err(Error::NotRegistered { .. })`（保持错误枚举三变体冻结）。
    pub fn schedule_at(&mut self, day: u32, hour: f64, eid: i64) -> Result<(), Error> {
        let Some(abs) = abs_hour(day, hour) else {
            return Err(Error::NotRegistered {
                name: format!("time@d{day}+{hour}"),
            });
        };
        self.schedule(abs, eid)
    }

    /// 取出绝对世界时刻 `<= (day, hour)` 的到期事件，按（绝对时刻, eid）升序返回。
    ///
    /// 若 `hour` 非有限或为负，不弹出任何事件（返回空列表）。
    pub fn pop_due_at(&mut self, day: u32, hour: f64) -> Vec<i64> {
        let Some(abs) = abs_hour(day, hour) else {
            return Vec::new();
        };
        self.pop_due(abs)
    }

    /// 队内待触发事件条数。
    #[must_use]
    pub fn len(&self) -> usize {
        self.queue.len()
    }

    /// 队列是否为空。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }

    /// 导出可序列化快照（按到期时刻与 `eid` 升序）。
    #[must_use]
    pub fn snapshot(&self) -> Vec<QueueItem> {
        let mut raw: Vec<(Ordered, i64)> = self.queue.iter().map(|Reverse(pair)| *pair).collect();
        raw.sort_unstable();
        raw.into_iter()
            .map(|(Ordered(abs), eid)| {
                let (day, hour) = split_abs_hour(abs);
                QueueItem { day, hour, eid }
            })
            .collect()
    }

    /// 从快照全或无恢复队列（校验全部条目有限后才替换本体；重复 `eid` 幂等保留首条）。
    pub fn restore(&mut self, items: &[QueueItem]) -> Result<(), Error> {
        let mut next_queue: BinaryHeap<Reverse<(Ordered, i64)>> =
            BinaryHeap::with_capacity(items.len());
        let mut next_scheduled: BTreeSet<i64> = BTreeSet::new();
        for item in items {
            if !item.hour.is_finite() {
                return Err(Error::NotRegistered {
                    name: format!("time@d{}+{}", item.day, item.hour),
                });
            }
            let abs = f64::from(item.day) * HOURS_PER_DAY + item.hour;
            if !abs.is_finite() {
                return Err(Error::NotRegistered {
                    name: format!("time@d{}+{}", item.day, item.hour),
                });
            }
            if next_scheduled.insert(item.eid) {
                next_queue.push(Reverse((Ordered(abs), item.eid)));
            }
        }
        self.queue = next_queue;
        self.scheduled = next_scheduled;
        Ok(())
    }

    /// 队非空走 `advance_to`、队空走 `advance` 一拍；**钟写只此一路**。
    ///
    /// 返回跳时后的钟面小时数。队非空时跳到队首事件的时刻，队空时推进一整拍
    /// （`clock::HOURS_PER_ROUND`）。
    pub fn jump_to_next_event(&mut self, clock: &mut Clock) -> Result<Option<f64>, Error> {
        match self.earliest() {
            Some((time, _)) => {
                let frame = clock.advance_to(time).map_err(|err| Error::NotRegistered {
                    name: format!("event@{time}:{err}"),
                })?;
                Ok(frame.map(|frame| frame.hour))
            }
            None => {
                let frame = clock.advance(None).map_err(|err| Error::NotRegistered {
                    name: format!("clock:{err}"),
                })?;
                Ok(frame.map(|frame| frame.hour))
            }
        }
    }

    /// 队首（最早）事件的时刻与事件号。
    fn earliest(&self) -> Option<(f64, i64)> {
        self.queue
            .peek()
            .map(|Reverse((Ordered(time), eid))| (*time, *eid))
    }
}
