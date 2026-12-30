//! `crate::asm::world` —— 唯一世界值与唯一装配入口。
//!
//! 装配面三条硬纪律：
//!
//! 1. **唯一装配入口**：素材进世界只有 [`World::new`] 一条路径；`World` 不实现
//!    `Default`、不提供全局取用入口（`00-实施总纲.md:560`）。
//! 2. **入口校验前置**：逐字段 fail-closed 七条 + 重入守卫在八步装配序之前执行，任一命中
//!    即 `Err` 且未写任何文件（`01-契约与错误面.md:693`、`:191`）。
//! 3. **不落半个世界**：八步任一步失败即整体失败，本次装配写出的流件被清掉
//!    （`00-实施总纲.md:547`–`:558`）。
//!
//! 重入守卫的键是 `run_dir`：装配期检查目标目录内是否已有本世界写出的流件
//! （`atoms.jsonl` / `events.jsonl` / `state.jsonl`），命中即 `Err(Error::Reentrant)`；
//! 守卫不引入任何模块级 `static`（`02-crate与目标文件.md:24`–`:32` 的零登记要求）。

#![forbid(unsafe_code)]
#![warn(unreachable_pub)]
#![warn(missing_debug_implementations)]
#![warn(missing_docs)]

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::mech::audit::Counters;
use crate::mech::config::{Snapshot, Tier};
use crate::mech::economy::{Deps as EconomyDeps, Economy};
use crate::mech::obsface;
use crate::mech::sight;
use crate::mech::weather::Weather;
use crate::mech::worldview;
use kernel::engine::clock::Clock;
use kernel::engine::rng_book::Book;
use kernel::engine::schedule::{
    Config as ScheduleConfig, Mode as ScheduleMode, Order, Queue, QueueItem,
};
use kernel::engine::space::Space;
use kernel::schema::frame::Frame;
use kernel::schema::material_pack::Persona;
use kernel::schema::model::{Abort, Class, Part, Turn, When};
use kernel::schema::port::{Ask, Cancel, Ledger};
use kernel::schema::schema_actor::Agent;
use kernel::schema::tuning::START_TURN;
use kernel::store::Store;
use kernel::store::checkpoint::{Checkpointer, Registry, Spec as CheckpointSpec};

// `Root` 是 crate 级错误根（`crate::asm::turn::Error`）：台账旧名（复合名）不再出现，
// 故用单词别名 `Root` 引入。
use crate::asm::turn::{Error as Root, Machine, Roster, Summary};

/// 书载光线观察行：唯一定义点在 `crate::mech::obsface`，本模块只再导出。
pub use crate::mech::obsface::Row;

#[path = "world_brief.rs"]
mod world_brief;
#[path = "world_economy.rs"]
mod world_economy;
#[path = "world_items.rs"]
mod world_items;
#[path = "world_memory.rs"]
mod world_memory;
#[path = "world_social.rs"]
mod world_social;

pub use world_brief::{ActorBrief, Perception, TurnMetrics};
pub use world_memory::MemoryRecord;

/// 装配所需的全部只读入参（`00-实施总纲.md:556`–`:520`）。
///
/// 八个字段逐字照抄总纲：背景路径 / 运行目录 / 种子 / 判定端口 / 地点表 / 角色卡表 /
/// 书载光线观察行表 / 八段配置快照。
pub struct Spec<'a> {
    /// 世界背景文件（`af_world`）的路径。
    pub af_world_path: &'a Path,
    /// 运行目录（三流件与状态仓的落点）。
    pub run_dir: &'a Path,
    /// 随机总账的种子。
    pub seed: u64,
    /// 判定端口（只随形参进入，不存进 `World`；`02-crate与目标文件.md:192`）。
    pub llm: &'a dyn Ask,
    /// 地点名表（一人一地落位的落位面）。
    pub places: &'a [String],
    /// 角色卡表。
    pub cards: &'a [Card],
    /// 书载光线观察行表（缺省即无书载光线观察）。
    pub light_obs: Option<&'a [Row]>,
    /// 八段业务配置的装配期不可变快照。
    pub cfg: Snapshot,
}

/// 手写 `Debug`：`Spec` 的 `llm` 槽位是 `&dyn Ask`（端口对象不带 `Debug` 契约），
/// 故只列可判读的入参面，其余以 `finish_non_exhaustive` 收尾
/// （`#![warn(missing_debug_implementations)]` 的要求）。
impl std::fmt::Debug for Spec<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Spec")
            .field("af_world_path", &self.af_world_path)
            .field("run_dir", &self.run_dir)
            .field("seed", &self.seed)
            .field("places", &self.places)
            .field("cards", &self.cards)
            .field("light_obs", &self.light_obs)
            .field("cfg", &self.cfg)
            .finish_non_exhaustive()
    }
}

/// 装配面输入类型：角色卡（`00-实施总纲.md:585`–`:543`）。
#[derive(Clone, Debug)]
pub struct Card {
    /// 角色名。
    pub name: String,
    /// 角色画像。
    pub persona: Persona,
    /// 初始落位（可选）：证据推导或作者指定的地点，必须在 `places` 名单内。
    /// 缺席即不落位——未知比编造强（2026-12-15 空间 v1 裁决）。
    pub location: Option<String>,
}

/// 世界值：唯一的 owned 世界结构体（`04-世界推演.md:33`–`:40`）。
///
/// 字段全部 crate 内私有（见模块头注的可见性口径）。事件轴分区在 `store` 内
/// （`08-能力-底座与叙事侧.md:904`–`:909`），不另设字段；摘要分区不是世界状态
/// （`Summary` 是 `run_round` 的返回值，`04-世界推演.md:257`），不另设字段。
pub struct World {
    /// 唯一权威钟。
    pub(crate) clock: Clock,
    /// 唯一随机总账。
    pub(crate) rng: Book,
    /// 流件 / 状态聚合体：`kernel_store` **crate 根**的三写口聚合体（原子流件 / 事件轴 /
    /// 状态面 + 快照器）。回合面经 `world.store` 直取组件（`world.store.atoms_mut()` 等
    /// 句柄口），`World` 层**不**设 `atoms_mut` / `events_mut` / `state_mut` 转发口。
    pub(crate) store: Store<Aggregate>,
    /// 八段业务配置的装配期不可变快照。
    pub(crate) cfg: Snapshot,
    /// 世界域账本（降级台账）。
    pub(crate) sink: Ledger,
    /// 空间几何。
    pub(crate) space: Space,
    /// 地点表长度（随断点档持久化，恢复时据此重建 `space`）。
    pub(crate) place_count: usize,
    /// 地点名表（建档时同步写入状态仓 `"places"` 键，供目击者格映射与 `resume` 恢复）。
    pub(crate) places: Vec<String>,
    /// 书载光线观察行表（供 `obsface::book_daylight` 与 `sight` 感知）。
    pub(crate) light_obs: Vec<Row>,
    /// 视线参数（装配/恢复期从 `sight.yaml` 装载；缺件时用 [`default_sight_params`]）。
    pub(crate) sight_params: sight::Params,
    /// 世界观四键只读视图（装配/恢复期由 `worldview::load` 解析；成功路径恒为 `Some`）。
    pub(crate) worldview: Option<worldview::View>,
    /// 天气。
    pub(crate) weather: Weather,
    /// 角色状态。
    /// 行动者游标：每回合由 `load_agent_cursor` 从状态仓载入（状态仓是唯一真源，
    /// 内存态只是工作副本，所有变更写穿）。装配期的初值是建档末卡，无业务含义。
    pub(crate) agents: Agent,
    /// `agents` 段配置（装配期解析一次；恢复面由 `apply_checkpoint_cfg` 重解析）。
    /// 回合内 0 次解析纪律：settle 的 needs 衰减直接读本字段。
    pub(crate) agents_cfg: Option<crate::mech::config::Agents>,
    /// 经济。
    pub(crate) economy: Economy,
    /// 出站计数（审计面，累计值）。
    pub(crate) cost: Counters,
    /// 上次落入 `cost.jsonl` 时的累计基线 `(counters, degrade_total)`，避免每回合全量重读 `cost.jsonl`。
    pub(crate) cost_baseline: (Counters, u64),
    /// 取消令牌（`app` 的 ctrl_c 处理器经 [`World::cancel_handle`] 持同一份）。
    pub(crate) cancel: Cancel,
    /// 运行目录（成本台账 `run_dir/audit/cost.jsonl` 的落点，§3「engine.rs」T4.4）。
    pub(crate) run_dir: PathBuf,
    /// 装配期名册（T0.1 计划校验的输入）；`resume` 恢复出的世界无名册 ⇒ `None`。
    pub(crate) roster: Option<Roster>,
    /// 配置面转出的调度侧配置（T1.2 预算取档）；配置缺段或恢复出的世界 ⇒ `None`。
    pub(crate) schedule: Option<ScheduleConfig>,
    /// 角色轮转环序（`kernel::engine::schedule::Order`）。
    pub(crate) ring: Order,
    /// 定时事件队列（`kernel::engine::schedule::Queue`）。
    pub(crate) event_queue: Queue,
    /// `event_queue` 的兼容镜像 `(evt_time, eid)`（供旧档兼容；真源为 `event_queue.snapshot()`）。
    pub(crate) scheduled_events: Vec<(f64, i64)>,
    /// 反应队列连续抢占计数（防乒乓饿死）。
    pub(crate) consecutive_reactions: u32,
    /// 最近一回合轻量涌现计数。
    pub(crate) last_metrics: TurnMetrics,
    /// 装配日志：八步序标记（只读出口 [`World::assembly_log`]）。
    pub(crate) steps: Vec<&'static str>,
    /// 本回合开始时的可回滚快照；提交成功后清空，中止时整份恢复。
    pub(crate) turn_guard: Option<TurnGuard>,
    /// `next_scheduled_turn` 出队前的调度面快照；中止时把反应 / 定时事件 / 环序游标还回去。
    pub(crate) schedule_guard: Option<ScheduleGuard>,
}

/// 回合中止恢复用的内存 + 落盘快照（不含经济内存账：经济由截断后的账行回放重建）。
#[derive(Clone, Debug)]
pub(crate) struct TurnGuard {
    clock: (u32, Option<f64>, i64),
    state_bytes: Vec<u8>,
    next_aid: i64,
    next_eid: i64,
    cost: Counters,
    cost_baseline: (Counters, u64),
    rng: Book,
    weather: Weather,
    ring: Order,
    event_queue: Queue,
    scheduled_events: Vec<(f64, i64)>,
    consecutive_reactions: u32,
    agents: Agent,
    last_metrics: TurnMetrics,
    cost_bytes: Option<Vec<u8>>,
    degrade_bytes: Option<Vec<u8>>,
}

/// `next_scheduled_turn` 出队前的调度面。
#[derive(Clone, Debug)]
pub(crate) struct ScheduleGuard {
    ring: Order,
    event_queue: Queue,
    scheduled_events: Vec<(f64, i64)>,
    consecutive_reactions: u32,
    reactions: Vec<(String, i64)>,
}

/// 手写 `Debug`：`World` 的字段面含流件句柄与账本出口（`Ledger` 的镜像出口是
/// `dyn Write`，`atomlog::Log` / `eventlog::Log` 的内部句柄亦不带 `Debug` 契约），
/// 故只列可判读的装配面字段，其余以 `finish_non_exhaustive` 收尾
/// （`#![warn(missing_debug_implementations)]` 的要求）。
impl std::fmt::Debug for World {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("World")
            .field("clock", &self.clock)
            .field("rng", &self.rng)
            .field("economy", &self.economy)
            .field("run_dir", &self.run_dir)
            .field("steps", &self.steps)
            .field("has_roster", &self.roster.is_some())
            .field("has_schedule", &self.schedule.is_some())
            .finish_non_exhaustive()
    }
}

/// 装配面的错误面：八个单元变体，无字段模式
/// （`08-能力-底座与叙事侧.md:1314` 明确「变体是单元变体，不带字段模式」）。
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// 世界背景（`af_world`）装载失败（`00-实施总纲.md:527`、`04-世界推演.md:66`）。
    #[error("world background not loadable")]
    Worldview,
    /// 运行目录不可创建 / 不可写（`00-实施总纲.md:573`、`01-契约与错误面.md:692`）。
    #[error("run dir io failure")]
    Io,
    /// `places` 为空（`00-实施总纲.md:531`）。
    #[error("places empty")]
    EmptyPlaces,
    /// `cards` 为空（`00-实施总纲.md:532`）。
    #[error("cards empty")]
    NoCards,
    /// 角色卡多于地点（一人一地落位）（`00-实施总纲.md:532`、`04-世界推演.md:66`）。
    #[error("more cards than places")]
    /// 已撤销（2026-12-15）：索引轮转落位的残留约束，不再产出；变体保留于冻结面。
    TooManyCards,
    /// 书载光线观察行形坏：行不是两字段齐全的记录 / `text` 不在光线词面闭集内 /
    /// `char_start` 越出原文长度，三者任一即拒（`00-实施总纲.md:533`、`:545`）。
    #[error("bad light observation row")]
    BadLightRow,
    /// 配置面装载失败，或配置给出的组件序与引擎固定序不符
    /// （`00-实施总纲.md:534`、`01-契约与错误面.md:760`、`02-crate与目标文件.md:195`）。
    #[error("config face rejected")]
    Config,
    /// 同一 `run_dir` 二次装配（`00-实施总纲.md:560`、`01-契约与错误面.md:683`）。
    #[error("reentrant assembly into the same run dir")]
    Reentrant,
}

/// 引擎固定五组件序（perceive → judge → act → settle → reflect）。
const FIXED_ORDER: [Part; 5] = [
    Part::Perceive,
    Part::Judge,
    Part::Act,
    Part::Settle,
    Part::Reflect,
];

/// 流件尾部容量（取 L1 账本尾容量常量，本 crate 不另立数字）。
const STREAM_CAP: usize = kernel::schema::port::LEDGER_TAIL_CAP;

/// 本世界写出的三流件文件名（重入守卫的唯一依据）。
const STREAM_FILES: [&str; 3] = ["atoms.jsonl", "events.jsonl", "state.jsonl"];

/// 本世界写出的状态面文件名（失败清理的第二项；`kernel::store::state` 的落盘名）。
///
/// 说明：重入守卫与测试口径只看 `STREAM_FILES`（规格与用例都按这三个名判），本常量只用于
/// 失败清理，使「不落半个世界」把状态面也清干净。
const STATE_FILE: &str = "state.json";

/// 装配步序标记：① 权威钟。
const STEP_CLOCK: &str = "clock";
/// 装配步序标记：② 随机总账。
const STEP_RNG: &str = "rng";
/// 装配步序标记：③ 三流件与状态仓。
const STEP_STORE: &str = "store";
/// 装配步序标记：④ 世界背景挂载。
const STEP_VIEW: &str = "view";
/// 装配步序标记：⑤ 几何与天气。
const STEP_GEOMETRY: &str = "geometry";
/// 装配步序标记：⑥ 角色建档与落位。
const STEP_AGENTS: &str = "agents";
/// 装配步序标记：⑦ 经济注入。
const STEP_ECONOMY: &str = "economy";
/// 装配步序标记：⑧ 事件派发闸与账本绑定。
const STEP_DISPATCH: &str = "dispatch";

impl World {
    /// 唯一装配入口（`00-实施总纲.md:567`；`08-能力-底座与叙事侧.md:1270`）。
    ///
    /// 入口校验（七条 fail-closed + 重入守卫）在八步装配序之前执行，任一命中即 `Err` 且
    /// 未写任何文件。八步固定序：①权威钟 ②随机总账 ③三流件与状态仓 ④世界背景挂载
    /// ⑤几何与天气 ⑥角色建档与落位 ⑦经济注入 ⑧事件派发闸与账本绑定；任一步失败即整体
    /// 失败，不落半个世界（本次装配写出的流件被清掉）。
    ///
    /// 错误面：见 [`Error`]（八个单元变体）。
    pub fn new(spec: &Spec<'_>) -> Result<World, Error> {
        Self::open(spec, &[])
    }

    /// 装配并在运行目录对外可见前注入开局资产。
    ///
    /// 开局入账属于装配事务：任一笔 [`World::credit_opening_assets`] 失败即整体失败，
    /// 并清掉本次写出的流件，使同一 `run_dir` 可以重试装配，而不会命中重入守卫。
    /// `opening` 每项为 `(角色名, money, food, material)`。
    ///
    /// # Errors
    ///
    /// 与 [`World::new`] 相同；开局入账失败折 [`Error::Config`]。
    pub fn new_with_opening_assets(
        spec: &Spec<'_>,
        opening: &[(String, i64, i64, i64)],
    ) -> Result<World, Error> {
        Self::open(spec, opening)
    }

    /// 装配闸 + 八步序 + 可选开局入账；失败时清掉本次流件。
    fn open(spec: &Spec<'_>, opening: &[(String, i64, i64, i64)]) -> Result<World, Error> {
        // —— 入口校验（八步之前；任一命中即 Err 且未写任何文件）——
        if spec.places.is_empty() {
            return Err(Error::EmptyPlaces);
        }
        if spec.cards.is_empty() {
            return Err(Error::NoCards);
        }
        let mut seen_names = std::collections::BTreeSet::new();
        for card in spec.cards {
            if !seen_names.insert(card.name.as_str()) {
                return Err(Error::Config);
            }
        }
        // 2026-12-15 空间 v1 裁决：`cards > places` 约束撤销——它服务的按索引轮转
        // 落位从未存在于实现；证据落位下多名角色同址是常态（原文证据），按计数拒绝
        // 只会阻挡真实书。`Error::TooManyCards` 变体保留于冻结错误面（不再产出）。
        if let Some(rows) = spec.light_obs {
            // 光线观察行形的 fail-closed 判定口径在 `crate::mech::obsface`（唯一一份词面）；
            // 本 crate 只消费判定结果，不复制词表常量（零词典纪律）。
            crate::mech::obsface::validate_light_rows(rows).map_err(|_| Error::BadLightRow)?;
        }
        // 配置面：八段配置在装配期装载一次（解析失败 ⇒ Config；配置错误不走降级，
        // `04-世界推演.md:70`）。手写快照也必须重跑八个 typed reader、完整
        // `judge.steps`、`gate_budget` 与 `consistency()`。
        spec.cfg.validate().map_err(|_| Error::Config)?;
        let schedule = spec.cfg.schedule().map_err(|_| Error::Config)?;
        let weather_params = spec.cfg.weather().map_err(|_| Error::Config)?;
        let economy_params = spec.cfg.economy().map_err(|_| Error::Config)?;
        let agents_params = spec.cfg.agents().map_err(|_| Error::Config)?;
        // 组件序闸：配置给出的序与引擎固定序不符即 fail-closed（`02-crate与目标文件.md:195`）。
        check_component_order(&schedule.component_order_default)?;
        // 世界背景：文件缺失即 Worldview（内容装载在第 ④ 步）。
        if !spec.af_world_path.is_file() {
            return Err(Error::Worldview);
        }
        // 重入守卫：键 = run_dir；命中本世界写出的流件即 Err(Reentrant)。
        if stream_present(spec.run_dir) {
            return Err(Error::Reentrant);
        }
        // 运行目录可创建（失败 ⇒ Io）。
        fs::create_dir_all(spec.run_dir).map_err(|_| Error::Io)?;

        let pre = stream_presence(spec.run_dir);
        match Self::assemble(
            spec,
            &weather_params,
            &economy_params,
            &agents_params,
            opening,
        ) {
            Ok(world) => Ok(world),
            Err(err) => {
                remove_created(spec.run_dir, pre);
                Err(err)
            }
        }
    }

    /// 推进逻辑钟的唯一入口之一（`01-契约与错误面.md:622`）。
    ///
    /// 钟面转发给唯一权威钟（`kernel::engine::clock::Clock`）：推进只改小时数，回合号的
    /// 唯一写点在 `Clock::commit_turn`（`04-世界推演.md:262`）。
    pub fn advance(&mut self, hours: Option<f64>) -> Result<Option<Frame>, Error> {
        self.clock.advance(hours).map_err(|_| Error::Config)
    }

    /// 推进逻辑钟到指定小时（`01-契约与错误面.md:622`；倒退闸由权威钟判）。
    pub fn advance_to(&mut self, hour: f64) -> Result<Option<Frame>, Error> {
        self.clock.advance_to(hour).map_err(|_| Error::Config)
    }

    /// 断点恢复时钟的唯一入口（`01-契约与错误面.md:622`；`04-世界推演.md:320`）。
    ///
    /// 转发给权威钟的恢复面（`Clock::apply_dict`）：钟面两键（`hour` / `turn`）同落。
    pub fn apply_checkpoint_clock(&mut self, d: &serde_json::Value) -> Result<(), Error> {
        self.clock.apply_dict(d).map_err(|_| Error::Config)
    }

    /// 断点恢复八段配置的唯一入口（档内 `partitions.cfg` 分区）。
    ///
    /// **口径**：恢复期的八段业务配置**随档走**——`resume` 的形参只有 `run_dir` 与 `port`，
    /// 拿不到装配期的 `Spec`，故配置只能来自断点档的 `cfg` 分区
    /// （`kernel::schema::consts::PARTITIONS` 的第十二项）。
    /// 档内无 `cfg` 分区或分区形状不合 ⇒ `Err(Error::Config)`——**不兜底**：
    /// 兜底配置会让恢复出的世界带着空配置继续跑，是假恢复。
    pub fn apply_checkpoint_cfg(&mut self, d: &serde_json::Value) -> Result<(), Error> {
        // `seed` / `rng_state` / `light_obs` / `scheduled_events` / `place_count` 剥离后才是
        // Snapshot 三表形（`deny_unknown_fields` 契约）；区分「缺键（旧档兼容）」与「键在但形坏（记降级）」。
        let mut stripped = d.clone();
        let mut malformed_notes: Vec<String> = Vec::new();
        let seed = match stripped.as_object_mut().and_then(|o| o.remove("seed")) {
            None | Some(serde_json::Value::Null) => 0,
            Some(v) => match v.as_i64() {
                Some(n) => n,
                None => {
                    malformed_notes.push("resume: malformed seed in cfg partition".to_string());
                    0
                }
            },
        };
        let rng_state: Option<kernel::engine::rng_book::State> =
            match stripped.as_object_mut().and_then(|o| o.remove("rng_state")) {
                None | Some(serde_json::Value::Null) => None,
                Some(v) => match serde_json::from_value(v) {
                    Ok(state) => Some(state),
                    Err(_) => {
                        malformed_notes
                            .push("resume: malformed rng_state in cfg partition".to_string());
                        None
                    }
                },
            };
        let light_obs: Vec<Row> = match stripped.as_object_mut().and_then(|o| o.remove("light_obs"))
        {
            None | Some(serde_json::Value::Null) => Vec::new(),
            Some(v) => match serde_json::from_value(v) {
                Ok(rows) => rows,
                Err(_) => {
                    malformed_notes
                        .push("resume: malformed light_obs in cfg partition".to_string());
                    Vec::new()
                }
            },
        };
        let event_queue_items: Option<Vec<QueueItem>> = match stripped
            .as_object_mut()
            .and_then(|o| o.remove("event_queue_items"))
        {
            None | Some(serde_json::Value::Null) => None,
            Some(v) => match serde_json::from_value(v) {
                Ok(items) => Some(items),
                Err(_) => {
                    malformed_notes
                        .push("resume: malformed event_queue_items in cfg partition".to_string());
                    None
                }
            },
        };
        let scheduled_events: Vec<(f64, i64)> = match stripped
            .as_object_mut()
            .and_then(|o| o.remove("scheduled_events"))
        {
            None | Some(serde_json::Value::Null) => Vec::new(),
            Some(v) => match serde_json::from_value(v) {
                Ok(items) => items,
                Err(_) => {
                    malformed_notes
                        .push("resume: malformed scheduled_events in cfg partition".to_string());
                    Vec::new()
                }
            },
        };
        let place_count = match stripped
            .as_object_mut()
            .and_then(|o| o.remove("place_count"))
        {
            None | Some(serde_json::Value::Null) => self.places.len().max(1),
            Some(v) => match v.as_u64().and_then(|n| usize::try_from(n).ok()) {
                Some(n) if n >= 1 => n,
                _ => {
                    malformed_notes
                        .push("resume: malformed place_count in cfg partition".to_string());
                    self.places.len().max(1)
                }
            },
        };
        let snapshot: Snapshot = serde_json::from_value(stripped).map_err(|_| Error::Config)?;
        for note in malformed_notes {
            self.record_degrade(kernel::schema::port::Kind::StoreCorruptRow, &note);
        }
        snapshot.validate().map_err(|_| Error::Config)?;
        let schedule = snapshot.schedule().map_err(|_| Error::Config)?;
        check_component_order(&schedule.component_order_default)?;
        // `agents` 段随档重解析（装配期解析的派生面不进档，恢复后重建；
        // 缺段即配置不合，不兜底——与 cfg 分区自身的 fail-closed 同口径）。
        self.agents_cfg = Some(snapshot.agents().map_err(|_| Error::Config)?);
        // 空间网格随档重建并注册 `place_cells`，避免恢复后退化或让事实核查空转。
        self.space = build_space_with_places(place_count, &self.places)?;
        self.place_count = place_count;
        self.sight_params = load_sight_params(&self.run_dir, None)?;
        // 天气随档重建（2026-12-15）：恢复面的占位天气是 `enabled = false` 的最小件，
        // 不重建即「恢复后天气静默关停」的假恢复。相位按档内 `seed` 键同路径重算。
        let mut weather_params = snapshot.weather().map_err(|_| Error::Config)?;
        if let Some(view) = self.worldview.as_ref()
            && let Ok(ov) = obsface::climate_override(view, &mut self.sink)
            && let Some(&dose_rate) = ov.values.get("dose_rate")
        {
            weather_params.dose_rate = dose_rate;
        }
        self.weather = Weather::from_config(&self.space, &weather_params, weather_phase0(seed))
            .map_err(|_| Error::Config)?;
        self.sync_weather_dust();
        // 恢复面补齐：种子随机账（优先恢复游标）、书载光线、定时事件队列、
        // 调度预算表、经济参数 + 历史流水余额及幂等键回放、以及在册名册。
        self.rng = Book::new(seed);
        if let Some(state) = rng_state.as_ref()
            && self.rng.set_state(state).is_err()
        {
            self.record_degrade(
                kernel::schema::port::Kind::StoreCorruptRow,
                "resume: rng_state rejected, fell back to seed",
            );
        }
        self.light_obs = light_obs;
        self.event_queue = Queue::new();
        self.scheduled_events.clear();
        if let Some(items) = event_queue_items {
            if self.event_queue.restore(&items).is_err() {
                self.record_degrade(
                    kernel::schema::port::Kind::StoreCorruptRow,
                    "resume: event_queue_items rejected",
                );
            } else {
                for item in self.event_queue.snapshot() {
                    self.scheduled_events.push((item.hour, item.eid));
                }
            }
        } else {
            for (evt_time, eid) in scheduled_events {
                if evt_time.is_finite() && self.event_queue.schedule_at(0, evt_time, eid).is_ok() {
                    self.scheduled_events.push((evt_time, eid));
                }
            }
        }
        self.schedule = schedule_of(&snapshot);
        let economy_params = snapshot.economy().map_err(|_| Error::Config)?;
        let mut economy = Economy::new(economy_params);
        let (events, _report) = self.store.events_mut().scan_lenient();
        let ledger_events: Vec<kernel::schema::model::Event> = events
            .into_iter()
            .filter(|ev| ev.kind == kernel::schema::consts::Axis::Ledger.as_str())
            .collect();
        if !ledger_events.is_empty() {
            let (_applied, skipped) = economy.replay_from_ledger_events(&ledger_events);
            if skipped > 0 {
                self.record_degrade(
                    kernel::schema::port::Kind::StoreCorruptRow,
                    &format!("resume: {skipped} ledger events failed to replay"),
                );
            }
        }
        self.economy = economy;
        // 从 `cost.jsonl` 回填累计计数基线，避免 `resume` 后因计数器归零导致后续成本行被 `saturating_sub` 清零。
        if let Some((counters, degrade_total)) =
            crate::mech::audit::load_cumulative_cost(&self.run_dir)
        {
            self.cost = counters.clone();
            self.cost_baseline = (counters, degrade_total);
        }
        let registry = self.agent_registry();
        // 旧档若只有 `agent/<名>/location` 无 `agent/<名>/cell`，补齐格坐标。
        for name in &registry {
            let cell_missing = self
                .store
                .state_mut()
                .read(&format!("agent/{name}/cell"))
                .is_none();
            if cell_missing
                && let Some(loc) = self.agent_location(name)
                && let Some(cell) = self.place_cell(&loc)
                && write_agent_cell(&mut self.store, name, cell).is_err()
            {
                self.record_degrade(
                    kernel::schema::port::Kind::StoreCorruptRow,
                    &format!("resume: cell backfill failed ({name})"),
                );
            }
        }
        if let Ok(roster) = Roster::new(registry.clone()) {
            self.roster = Some(roster);
        }
        self.ring = build_ring(&registry);
        self.cfg = snapshot;
        Ok(())
    }

    /// 续跑 / 注入采用现场 worldsim 快照：重跑装配闸后刷新配置派生面。
    ///
    /// 不改时钟、随机账、事件队列与地点表；那些面仍随检查点走。
    pub fn adopt_worldsim(&mut self, snapshot: Snapshot) -> Result<(), Error> {
        snapshot.validate().map_err(|_| Error::Config)?;
        let schedule = snapshot.schedule().map_err(|_| Error::Config)?;
        check_component_order(&schedule.component_order_default)?;
        self.agents_cfg = Some(snapshot.agents().map_err(|_| Error::Config)?);
        let seed = self.rng.seed();
        let mut weather_params = snapshot.weather().map_err(|_| Error::Config)?;
        if let Some(view) = self.worldview.as_ref()
            && let Ok(ov) = obsface::climate_override(view, &mut self.sink)
            && let Some(&dose_rate) = ov.values.get("dose_rate")
        {
            weather_params.dose_rate = dose_rate;
        }
        self.weather = Weather::from_config(&self.space, &weather_params, weather_phase0(seed))
            .map_err(|_| Error::Config)?;
        self.sync_weather_dust();
        self.schedule = schedule_of(&snapshot);
        let economy_params = snapshot.economy().map_err(|_| Error::Config)?;
        let mut economy = Economy::new(economy_params);
        let (events, _report) = self.store.events_mut().scan_lenient();
        let ledger_events: Vec<kernel::schema::model::Event> = events
            .into_iter()
            .filter(|ev| ev.kind == kernel::schema::consts::Axis::Ledger.as_str())
            .collect();
        if !ledger_events.is_empty() {
            let (_applied, skipped) = economy.replay_from_ledger_events(&ledger_events);
            if skipped > 0 {
                self.record_degrade(
                    kernel::schema::port::Kind::StoreCorruptRow,
                    &format!("resume: {skipped} ledger events failed to replay"),
                );
            }
        }
        self.economy = economy;
        self.cfg = snapshot;
        Ok(())
    }

    /// 取消句柄的克隆出口（`kernel::schema::port::Cancel` 是 `Clone`，
    /// `08-能力-底座与叙事侧.md:1432`–`:673`）。
    ///
    /// `app` 的 ctrl_c 处理器持一份、各消费方持一份（`08-能力-底座与叙事侧.md:670`–`:671`）。
    #[must_use]
    pub fn cancel_handle(&self) -> Cancel {
        self.cancel.clone()
    }

    /// 把世界取消令牌换成进程级令牌，避免两套 `Cancel` 分裂。
    pub fn adopt_cancel(&mut self, cancel: Cancel) {
        if self.cancel.is_cancelled() {
            cancel.cancel();
        }
        self.cancel = cancel;
    }

    /// 写断点档（`resume` 的对偶能力）。
    ///
    /// 经 `Store::checkpoint_mut()` → `Checkpointer::save` 落盘：档内含 `cfg` 分区
    /// （八段业务配置随档走，见规格断点恢复口径条）与其余已注册分区。
    /// `round_no` 是档的回合序号（用于指纹链与代际推进）。
    ///
    /// 失败面：IO / 契约校验失败 ⇒ `Err(Error::Io)` / `Err(Error::Config)`；
    /// 写档失败**不留半档**（`Checkpointer::save` 的原子写语义）。
    pub fn save_checkpoint(&mut self, round_no: i64) -> Result<(), Error> {
        // 被快照的聚合体是「世界的可快照面投影」（`Aggregate`），不是 `self`——
        // `save` 要可变借快照器，闭包又要不可变借聚合体，二者同为 `self` 会借用冲突
        // （规格 §1.7 口径注 6 的「S 由调用方给出」正指此点：投影是独立聚合体）。
        let aggregate = Aggregate::from_world(self);
        let next_aid = self.store.atoms_mut().next_aid();
        let next_eid = self.store.events_mut().next_eid();
        let path = self
            .store
            .checkpoint_mut()
            .save(&aggregate, round_no)
            .map_err(|err| match err {
                kernel::store::Error::Fs(_) => Error::Io,
                _ => Error::Config,
            })?;
        write_checkpoint_sidecars(&path, &self.run_dir, next_aid, next_eid)?;
        let keep_last = STREAM_CAP
            .saturating_mul(kernel::schema::tuning::KERNEL_STORE_ATOM_ARCHIVE_NUM)
            / kernel::schema::tuning::KERNEL_STORE_ATOM_ARCHIVE_DEN;
        if self.store.atoms_mut().archive_old_atoms(keep_last).is_err() {
            self.record_degrade(
                kernel::schema::port::Kind::StoreCorruptRow,
                "checkpoint atom archive failed",
            );
        }
        Ok(())
    }

    /// 原子流跨文件回退：截到 `aid` 并追加回退标记原子。检查点回滚与回合中止仍走
    /// [`kernel::store::atomlog::Log::truncate_through_aid`]，以免水位偏离旁路档。
    pub fn rollback_atoms_to_aid(&mut self, aid: i64) -> Result<(), Error> {
        self.store
            .atoms_mut()
            .rollback_to_aid(aid)
            .map(|_| ())
            .map_err(|_| Error::Io)
    }

    /// 裁剪旧断点档，仅保留最新 `keep` 份（委托 `Checkpointer::prune_keep`）。
    pub fn prune_checkpoints(&mut self, keep: usize) -> Result<usize, Error> {
        self.store
            .checkpoint_mut()
            .prune_keep(keep)
            .map_err(store_error)
    }

    /// 当前回合号（只读出口，供续跑计划轮转等外部只读查询使用）。
    #[must_use]
    pub fn turn(&self) -> i64 {
        self.clock.turn()
    }

    /// 当前日序（0 起）。
    #[must_use]
    pub fn day(&self) -> u32 {
        self.clock.day()
    }

    /// 当前世界日历日期（委托 `kernel::engine::from_day(self.clock.day())`）。
    #[must_use]
    pub fn calendar_date(&self) -> kernel::engine::CalendarDate {
        kernel::engine::from_day(self.clock.day())
    }

    /// 获取当前逻辑钟快照 `(day, hour, turn)`，供回滚使用。
    #[must_use]
    pub fn clock_snapshot(&self) -> (u32, Option<f64>, i64) {
        (self.clock.day(), self.clock.hour(), self.clock.turn())
    }

    /// 从快照值原位恢复逻辑钟（统一经 `Clock::apply_dict` 单写点）。
    pub fn restore_clock(&mut self, day: u32, hour: Option<f64>, turn: i64) -> Result<(), Error> {
        let payload = serde_json::json!({
            "day": day,
            "hour": hour,
            "turn": turn,
        });
        self.clock.apply_dict(&payload).map_err(|_| Error::Config)
    }

    /// 装配日志（八步序标记）的只读出口。
    #[must_use]
    pub fn assembly_log(&self) -> &[&'static str] {
        &self.steps
    }

    /// 断点恢复面：「档 → 世界」（`08-能力-底座与叙事侧.md:1363`）。
    ///
    /// **八段配置的来源**：档内 `partitions.cfg` 分区（`kernel::schema::consts::PARTITIONS`
    /// 的第十二项）。调用方（[`crate::asm::engine::resume`]）从档里读出该分区并经
    /// [`World::apply_checkpoint_cfg`] 回填本世界的 `cfg`；**本函数不造兜底配置**——
    /// 兜底即假恢复（恢复出的世界带空配置却看不出异常）。
    pub(crate) fn restore(run_dir: &Path, _port: &dyn Ask) -> Result<World, Error> {
        // 恢复面先以未知小时占位；真正的小时由随后的 `apply_checkpoint_clock` 按档回填，
        // 档内若存了未知（`null`）必须保持 `None`，不得改写成装配缺省起点。
        let clock = Clock::new(None, START_TURN).map_err(|_| Error::Config)?;
        let mut store = build_components(run_dir)?;
        let mut space = build_space_with_places(1, &[])?;
        let weather =
            Weather::from_config(&space, &minimal_weather_cfg(), 0.0).map_err(|_| Error::Config)?;
        sync_weather_dust_into(&mut space, &weather);
        let sight_params = load_sight_params(run_dir, None)?;
        let economy = Economy::new(minimal_economy());
        let mut sink = Ledger::new();
        bind_ledger(&mut sink, run_dir)?;
        let places = read_places_from_store(&mut store);
        let worldview = Some(load_worldview_from_run_dir(run_dir, &mut sink)?);
        let (cost, cost_baseline) = match crate::mech::audit::load_cumulative_cost(run_dir) {
            Some((c, d)) => (c.clone(), (c, d)),
            None => (Counters::default(), (Counters::default(), 0)),
        };
        Ok(World {
            clock,
            rng: Book::new(0),
            store,
            cfg: empty_snapshot(), // 由调用方经 apply_checkpoint_cfg 从档内 cfg 分区回填
            sink,
            space,
            place_count: places.len().max(1),
            places,
            light_obs: Vec::new(),
            sight_params,
            worldview,
            weather,
            agents: Agent::default(),
            agents_cfg: None,
            economy,
            cost,
            cost_baseline,
            cancel: Cancel::new(),
            run_dir: run_dir.to_path_buf(),
            roster: None,
            schedule: None,
            ring: Order::new(ScheduleMode::RoundRobin),
            event_queue: Queue::new(),
            scheduled_events: Vec::new(),
            consecutive_reactions: 0,
            last_metrics: TurnMetrics::default(),
            steps: Vec::new(),
            turn_guard: None,
            schedule_guard: None,
        })
    }

    /// 八步装配序的落点（`World::new` 的第二步；失败即整体失败）。
    fn assemble(
        spec: &Spec<'_>,
        weather_params: &crate::mech::config::Weather,
        economy_params: &crate::mech::config::Economy,
        agents_params: &crate::mech::config::Agents,
        opening: &[(String, i64, i64, i64)],
    ) -> Result<World, Error> {
        let mut steps: Vec<&'static str> = Vec::with_capacity(8);

        // ① 权威钟：新世界落到合法起点小时，避免未知小时让天光与目击长期停在未知。
        let clock = Clock::new(Some(kernel::engine::daylight::DEFAULT_HOUR), START_TURN)
            .map_err(|_| Error::Config)?;
        steps.push(STEP_CLOCK);

        // ② 随机总账（种子窄化用 checked 转换，禁 `as` 截断）。
        let seed = i64::try_from(spec.seed).map_err(|_| Error::Config)?;
        let rng = Book::new(seed);
        steps.push(STEP_RNG);

        // ③ 三流件与状态仓（一个目录开三个组件，状态面与原子流件共用共享句柄）。
        let mut store = build_components(spec.run_dir)?;
        steps.push(STEP_STORE);

        // ④ 世界背景挂载（装载失败即 Worldview）。
        mount_background(spec.af_world_path)?;
        steps.push(STEP_VIEW);

        // 账本先行：世界观装载、气候覆盖与建档均经降级账出声，故账本在 ⑤ 天气构造前建好并绑定。
        let mut sink = Ledger::new();
        bind_ledger(&mut sink, spec.run_dir)?;
        let worldview =
            Some(worldview::load(spec.af_world_path, &mut sink).map_err(|_| Error::Worldview)?);
        let mut weather_params = weather_params.clone();
        if let Some(view) = worldview.as_ref()
            && let Ok(ov) = obsface::climate_override(view, &mut sink)
            && let Some(&dose_rate) = ov.values.get("dose_rate")
        {
            weather_params.dose_rate = dose_rate;
        }

        // ⑤ 几何与天气（同步注册 `place_cells`，激活 `consistency::places_of` 事实核查）。
        let mut space = build_space_with_places(spec.places.len(), spec.places)?;
        let weather = Weather::from_config(&space, &weather_params, weather_phase0(seed))
            .map_err(|_| Error::Config)?;
        sync_weather_dust_into(&mut space, &weather);
        let sight_params = load_sight_params(spec.run_dir, Some(spec.af_world_path))?;
        steps.push(STEP_GEOMETRY);

        // ⑥ 角色建档与落位（若卡面提供 `location`，同时写 `location` 与 `cell`；名册同点建好）。
        let (agents, roster) = build_agents(spec, agents_params, &mut store, &mut sink)?;
        steps.push(STEP_AGENTS);

        // ⑦ 经济注入。
        let economy = Economy::new(economy_params.clone());
        steps.push(STEP_ECONOMY);

        // ⑧ 事件派发闸（账本已在 ⑤ 前绑定）。
        steps.push(STEP_DISPATCH);

        // 配置面 → 调度侧配置（回合内 0 次解析）。
        let schedule = schedule_of(&spec.cfg);

        let ring = build_ring(&roster_names_from_store(&mut store));
        let mut world = World {
            clock,
            rng,
            store,
            cfg: spec.cfg.clone(),
            sink,
            space,
            place_count: spec.places.len().max(1),
            places: spec.places.to_vec(),
            light_obs: spec.light_obs.unwrap_or(&[]).to_vec(),
            sight_params,
            worldview,
            weather,
            agents,
            agents_cfg: Some(agents_params.clone()),
            economy,
            cost: Counters::default(),
            cost_baseline: (Counters::default(), 0),
            cancel: Cancel::new(),
            run_dir: spec.run_dir.to_path_buf(),
            roster: Some(roster),
            schedule,
            ring,
            event_queue: Queue::new(),
            scheduled_events: Vec::new(),
            consecutive_reactions: 0,
            last_metrics: TurnMetrics::default(),
            steps,
            turn_guard: None,
            schedule_guard: None,
        };
        // 开局入账属于装配事务：失败时本函数返回 Err，`World::open` 清掉本次流件。
        for (name, money, food, material) in opening {
            world.credit_opening_assets(name, *money, *food, *material)?;
        }
        Ok(world)
    }

    // —— crate 内访问器（`crate::asm::engine` 的回合时序用；字段仍保持 crate 外不可见）——

    /// 装配期配置快照（回合内 0 次解析）。
    pub(crate) fn cfg(&self) -> &Snapshot {
        &self.cfg
    }

    /// 装配期名册（T0.1 计划校验的输入）；恢复出的世界为 `None`。
    pub(crate) fn roster(&self) -> Option<&Roster> {
        self.roster.as_ref()
    }

    /// 配置面转出的调度侧配置（T1.2 预算取档）；缺段或恢复出的世界为 `None`。
    pub(crate) fn schedule(&self) -> Option<&ScheduleConfig> {
        self.schedule.as_ref()
    }

    /// 权威钟（可变；回合面开回合、跳时、提交都经它）。
    pub(crate) fn clock_mut(&mut self) -> &mut Clock {
        &mut self.clock
    }

    /// `agents` 段配置（settle 步 needs 衰减的取档面；恢复面由档重解析）。
    pub(crate) fn agents_cfg(&self) -> Option<&crate::mech::config::Agents> {
        self.agents_cfg.as_ref()
    }

    /// 从状态仓载入行动者的工作副本：needs 四键 / anxiety / aggression（缺键即缺档，
    /// 不填 0.0——键不在 `needs` 表里就是不在，由调用方判空决定跳过还是继续）。
    ///
    /// 读面经 `state_mut` 的只读重借：crate 根的公开面是冻结契约（`store_ports_visibility`
    /// 测试钉住），不为只读访问器扩面；本方法是 `&mut self`，借用上本就成立。
    /// 角色的最后已知位置（状态仓 `agent/<名>/location`）：未落位即 `None`。
    ///
    /// 读面纪律同 `load_agent_cursor`（`state_mut` 只读重借，不扩冻结面）。
    pub(crate) fn agent_location(&mut self, name: &str) -> Option<String> {
        self.store
            .state_mut()
            .read(&format!("agent/{name}/location"))
            .and_then(|entry| entry.value.as_str().map(str::to_string))
            .filter(|location| !location.is_empty())
    }

    /// 当前天况强度（供主干与规划器感知恶劣天气阻力）。
    #[must_use]
    pub fn weather_level(&self) -> f64 {
        self.weather.level()
    }

    /// 当前五档天况文案。
    #[must_use]
    pub fn weather_text(&self) -> String {
        self.weather.text()
    }

    /// 跨格移动角色：校验目标地点并调用 `Space::path` 计算步数，随后写穿状态仓 `location` 与 `cell`。
    pub fn move_agent(&mut self, name: &str, dest: &str) -> Result<usize, Error> {
        let Some(to) = self.place_cell(dest) else {
            return Err(Error::Config);
        };
        let steps = if let Some(cur) = self.agent_location(name)
            && let Some(from) = self.place_cell(&cur)
        {
            if from == to {
                return Ok(0);
            }
            if let Some(hops) = road_hops(&self.run_dir, &cur, dest) {
                if hops == 0 {
                    return Err(Error::Config);
                }
                hops
            } else {
                let max_len = self.places.len().saturating_mul(2).max(2);
                match self.space.path(&from, &to, max_len) {
                    Ok(Some(path)) => path.len().saturating_sub(1),
                    _ => return Err(Error::Config),
                }
            }
        } else {
            0
        };
        crate::mech::agents::place_agent(&mut self.store, name, dest).map_err(|_| Error::Config)?;
        write_agent_cell(&mut self.store, name, to)?;
        self.carry_owned_items(name, dest);
        self.last_metrics.moved = true;
        Ok(steps)
    }

    /// 当前环境天光：优先采用书载光线观察（`obsface::book_daylight`），其次按
    /// 权威钟小时调用确定性天光曲线（`kernel::engine::daylight::daylight_at`）。
    pub(crate) fn ambient_light(&self) -> Option<f64> {
        if let Ok(Some(value)) = obsface::book_daylight(&self.light_obs) {
            return Some(value);
        }
        self.clock.hour().map(kernel::engine::daylight::daylight_at)
    }

    /// 地点名映射到一维空间格（`Cell(0, idx, 0)`）。
    pub(crate) fn place_cell(&self, location: &str) -> Option<kernel::engine::space::Cell> {
        let idx = self.places.iter().position(|place| place == location)?;
        let x = i32::try_from(idx).ok()?;
        Some(kernel::engine::space::Cell(0, x, 0))
    }

    pub(crate) fn load_agent_cursor(&mut self, name: &str) {
        let mut cursor = Agent {
            name: name.to_string(),
            needs: std::collections::BTreeMap::new(),
            anxiety: 0.0,
            aggression: 0.0,
        };
        for need in kernel::schema::schema_actor::Need::ALL {
            if let Some(entry) = self
                .store
                .state_mut()
                .read(&format!("agent/{name}/{}", need.as_str()))
                && let Some(value) = entry.value.as_f64()
            {
                cursor.needs.insert(*need, value);
            }
        }
        if let Some(entry) = self
            .store
            .state_mut()
            .read(&format!("agent/{name}/anxiety"))
            && let Some(value) = entry.value.as_f64()
        {
            cursor.anxiety = value;
        }
        if let Some(entry) = self
            .store
            .state_mut()
            .read(&format!("agent/{name}/aggression"))
            && let Some(value) = entry.value.as_f64()
        {
            cursor.aggression = value;
        }
        self.agents = cursor;
    }

    /// 在册角色名表（状态仓顶层键 `agents`；缺键 ⇒ 空表，由调用方走退化口径）。
    pub(crate) fn agent_registry(&mut self) -> Vec<String> {
        let Some(entry) = self.store.state_mut().read("agents") else {
            return Vec::new();
        };
        let Some(items) = entry.value.as_array() else {
            return Vec::new();
        };
        items
            .iter()
            .filter_map(|item| item.as_str().map(str::to_string))
            .collect()
    }

    /// 存活位：`agent/<name>/alive` 显式为 `false` ⇒ 死亡；缺键或其它形状 ⇒ 视为存活
    /// （在册即已建档，建档必写 alive=true；缺键只可能是旧档，旧档没有死亡概念）。
    pub(crate) fn agent_alive(&mut self, name: &str) -> bool {
        let Some(entry) = self.store.state_mut().read(&format!("agent/{name}/alive")) else {
            return true;
        };
        entry.value.as_bool() != Some(false)
    }

    /// 判定驱力增量落到游标（行动者）needs：写穿状态仓，字段级分裂借用在本方法内闭环。
    pub(crate) fn apply_verdict_drive(
        &mut self,
        delta: &std::collections::BTreeMap<kernel::schema::schema_actor::Need, f64>,
    ) -> Result<(), Error> {
        let store = &mut self.store;
        let agent = &mut self.agents;
        crate::mech::agents::apply_drive(store, agent, delta).map_err(|_| Error::Config)
    }

    /// 游标（行动者）needs 衰减一拍：写穿状态仓；返回逐键注记。
    pub(crate) fn tick_acting_needs(
        &mut self,
        hours: f64,
        cfg: &crate::mech::config::Agents,
    ) -> Result<Vec<String>, Error> {
        let store = &mut self.store;
        let agent = &mut self.agents;
        crate::mech::agents::tick_needs(store, agent, hours, cfg).map_err(|_| Error::Config)
    }

    /// 天气（settle 步 tick）。
    pub(crate) fn weather_mut(&mut self) -> &mut Weather {
        &mut self.weather
    }

    /// 视线参数（`sight.yaml` 或装配缺省）。
    pub(crate) fn sight_params(&self) -> &sight::Params {
        &self.sight_params
    }

    /// 把天气尘面写回 `Space`，使 `sight` 读到的尘与当回合天况一致。
    pub(crate) fn sync_weather_dust(&mut self) {
        sync_weather_dust_into(&mut self.space, &self.weather);
    }

    /// 成本累计面（T4.4 成本落账）。
    pub(crate) fn cost(&self) -> &Counters {
        &self.cost
    }

    /// 成本累计面（可变；供判定步记录出站调用与票数结果）。
    pub(crate) fn cost_mut(&mut self) -> &mut Counters {
        &mut self.cost
    }

    /// 世界域降级账本（`degrade_n` 的来源）。
    pub(crate) fn sink(&self) -> &Ledger {
        &self.sink
    }

    /// 运行目录（成本台账落盘面）。
    pub(crate) fn run_dir(&self) -> &Path {
        &self.run_dir
    }

    /// 提交回合（T4.1 提交原子 + T4.2 推进回合号）：钟面与原子流件两个可变借用
    /// 从同一 `&mut self` 上**分字段**借出，故不与 `&mut Machine` 冲突。
    ///
    /// 提交原子走 durable 面（`Log::append_durable`，`08-能力-底座与叙事侧.md:1343`）。
    pub(crate) fn commit(&mut self, machine: &mut Machine, rec: Turn) -> Result<Summary, Root> {
        let atoms = self.store.atoms_mut();
        let clock = &mut self.clock;
        machine.commit_turn(rec, clock, atoms)
    }

    /// 中止回合：先把本回合半截写入滚回开回合快照，再 durable 写下中止原子。
    ///
    /// 钟面回到开回合前；settle / 死亡 / 反应出队一并恢复。恢复失败即 `Err`，不假装已中止。
    pub(crate) fn abort(
        &mut self,
        machine: &mut Machine,
        reason: Abort,
        eids: &[i64],
    ) -> Result<(), Root> {
        self.restore_aborted_turn()
            .map_err(|_| Root::State(crate::asm::turn::Fault::NotOpen))?;
        machine.abort_turn(self.store.atoms_mut(), reason, eids)
    }

    /// 开回合后立刻拍下可回滚快照（钟面尚未跳时、本回合尚未写流件）。
    pub(crate) fn capture_turn_guard(&mut self) -> Result<(), Error> {
        self.store.state_mut().abort_batch();
        let state_bytes = fs::read(self.run_dir.join(STATE_FILE)).map_err(|_| Error::Io)?;
        self.turn_guard = Some(TurnGuard {
            clock: self.clock_snapshot(),
            state_bytes,
            next_aid: self.store.atoms_mut().next_aid(),
            next_eid: self.store.events_mut().next_eid(),
            cost: self.cost.clone(),
            cost_baseline: self.cost_baseline.clone(),
            rng: self.rng.clone(),
            weather: self.weather.clone(),
            ring: self.ring.clone(),
            event_queue: self.event_queue.clone(),
            scheduled_events: self.scheduled_events.clone(),
            consecutive_reactions: self.consecutive_reactions,
            agents: self.agents.clone(),
            last_metrics: self.last_metrics.clone(),
            cost_bytes: crate::mech::audit::read_audit_bytes(&crate::mech::audit::cost_file_path(
                &self.run_dir,
            )),
            degrade_bytes: crate::mech::audit::read_audit_bytes(
                &crate::mech::audit::degrade_file_path(&self.run_dir),
            ),
        });
        Ok(())
    }

    /// 写下开回合边界原子（`Type::Turn` / `begin`）。回合号取即将提交的号，与事件行一致。
    pub(crate) fn write_begin_boundary(
        &mut self,
        turn: i64,
        hour: Option<f64>,
    ) -> Result<(), Error> {
        crate::asm::turn::begin_turn_boundary(self.store.atoms_mut(), turn, hour)
            .map_err(|_| Error::Config)
    }

    /// 提交成功后丢掉回滚快照。
    pub(crate) fn clear_turn_guards(&mut self) {
        self.turn_guard = None;
        self.schedule_guard = None;
    }

    /// 把本回合（及本轮调度出队）恢复到快照；无快照则只丢弃未提交批次。
    pub(crate) fn restore_aborted_turn(&mut self) -> Result<(), Error> {
        self.store.state_mut().abort_batch();
        if let Some(guard) = self.turn_guard.take() {
            let keep_aid = guard.next_aid.saturating_sub(1);
            let keep_eid = guard.next_eid.saturating_sub(1);
            self.store
                .events_mut()
                .truncate_through_eid(keep_eid)
                .map_err(|_| Error::Io)?;
            self.store
                .atoms_mut()
                .truncate_through_aid(keep_aid)
                .map_err(|_| Error::Io)?;
            fs::write(self.run_dir.join(STATE_FILE), &guard.state_bytes).map_err(|_| Error::Io)?;
            self.store.state_mut().reload().map_err(|_| Error::Io)?;
            self.restore_clock(guard.clock.0, guard.clock.1, guard.clock.2)?;
            self.cost = guard.cost;
            self.cost_baseline = guard.cost_baseline;
            self.rng = guard.rng;
            self.weather = guard.weather;
            self.sync_weather_dust();
            self.ring = guard.ring;
            self.event_queue = guard.event_queue;
            self.scheduled_events = guard.scheduled_events;
            self.consecutive_reactions = guard.consecutive_reactions;
            self.agents = guard.agents;
            self.last_metrics = guard.last_metrics;
            self.sink = Ledger::new();
            crate::mech::audit::restore_audit_bytes(
                &crate::mech::audit::cost_file_path(&self.run_dir),
                guard.cost_bytes.as_deref(),
            )
            .map_err(|_| Error::Io)?;
            crate::mech::audit::restore_audit_bytes(
                &crate::mech::audit::degrade_file_path(&self.run_dir),
                guard.degrade_bytes.as_deref(),
            )
            .map_err(|_| Error::Io)?;
            bind_ledger(&mut self.sink, &self.run_dir)?;
            self.replay_economy_from_events();
        }
        // 调度出队发生在 `run_round` 之前，必须在回合状态恢复之后再滚回。
        if let Some(guard) = self.schedule_guard.take() {
            self.ring = guard.ring;
            self.event_queue = guard.event_queue;
            self.scheduled_events = guard.scheduled_events;
            self.consecutive_reactions = guard.consecutive_reactions;
            self.write_reactions(&guard.reactions);
        }
        Ok(())
    }

    /// 用当前事件流里的账行重建内存经济账（中止截断之后调用）。
    fn replay_economy_from_events(&mut self) {
        let cfg = self.economy.cfg().clone();
        let mut economy = Economy::new(cfg);
        let (events, _report) = self.store.events_mut().scan_lenient();
        let ledger_events: Vec<kernel::schema::model::Event> = events
            .into_iter()
            .filter(|ev| ev.kind == kernel::schema::consts::Axis::Ledger.as_str())
            .collect();
        if !ledger_events.is_empty() {
            let _ = economy.replay_from_ledger_events(&ledger_events);
        }
        self.economy = economy;
    }
}

/// 组件序闸：配置给出的组件序为空即「未给出」（引擎用固定序）；非空则必须逐位等于引擎
/// 固定序，否则 fail-closed 报 `Error::Config`（`02-crate与目标文件.md:195`）。
///
/// 闭集取 L1 `kernel::schema::model::Part`（唯一一份组件词面）；本函数只做「配置里的字面
/// 与闭集成员对应」的判定，不另立第二份组件词表。
fn check_component_order(words: &[Arc<str>]) -> Result<(), Error> {
    if words.is_empty() {
        return Ok(());
    }
    if words.len() != FIXED_ORDER.len() {
        return Err(Error::Config);
    }
    for (word, part) in words.iter().zip(FIXED_ORDER.iter()) {
        if !part_matches(word, *part) {
            return Err(Error::Config);
        }
    }
    Ok(())
}

/// 配置里的组件字面是否对应闭集成员。
///
/// `Part` 的落盘形态即变体名（`Perceive` 等），配置面用小写字面，故按 ASCII 大小写
/// 不敏感比较（`Part` 无 `as_str` 面：不为此在本 crate 另写一份词表）。
fn part_matches(word: &Arc<str>, part: Part) -> bool {
    format!("{part:?}").eq_ignore_ascii_case(word.trim())
}

/// 配置面 → 调度侧配置（`04-世界推演.md:427`–`:428`；`specs/world_mech.md` §3「config.rs」）。
///
/// `schedule` 段读不出来或组件字面不在五值闭集内 ⇒ `None`（回合面按固定序兜底）；
/// `budget` 段的缺失按「未给出」处理，五档槽数取判定步数
/// （`kernel::engine::schedule::JUDGE_STEPS`）。
fn schedule_of(snapshot: &Snapshot) -> Option<ScheduleConfig> {
    let schedule = snapshot.schedule().ok()?;
    let mut component_order_default = Vec::with_capacity(schedule.component_order_default.len());
    for name in &schedule.component_order_default {
        component_order_default.push(part_of(name.as_ref())?);
    }
    let mut component_order_per_class = HashMap::new();
    for (tier, order) in &schedule.component_order_per_class {
        let mut parts = Vec::with_capacity(order.len());
        for name in order {
            parts.push(part_of(name.as_ref())?);
        }
        component_order_per_class.insert(class_of(*tier), parts);
    }
    let budget_tiers = match snapshot.budget() {
        Ok(budget) => {
            let mut tiers = HashMap::new();
            for (tier, slots) in &budget.tiers {
                tiers.insert(class_of(*tier), u32::try_from(*slots).ok()?);
            }
            tiers
        }
        Err(_) => fallback_tiers(),
    };
    Some(ScheduleConfig {
        component_order_default,
        component_order_per_class,
        budget_tiers,
        na_mode: kernel::schema::model::Why::NotApplicable,
    })
}

/// 恢复面（无装配期配置）可用的兜底调度配置：固定五组件序 + 判定步数槽数。
pub(crate) fn fallback_schedule() -> ScheduleConfig {
    ScheduleConfig {
        component_order_default: FIXED_ORDER.to_vec(),
        component_order_per_class: HashMap::new(),
        budget_tiers: fallback_tiers(),
        na_mode: kernel::schema::model::Why::NotApplicable,
    }
}

/// 五档的兜底槽数：每档都取判定步数（`kernel::engine::schedule::JUDGE_STEPS`）。
fn fallback_tiers() -> HashMap<Class, u32> {
    let slots = u32::try_from(kernel::engine::schedule::JUDGE_STEPS).unwrap_or(u32::MAX);
    let mut tiers = HashMap::new();
    for class in [
        Class::Regular,
        Class::Reaction,
        Class::Boost,
        Class::Director,
        Class::Attendee,
    ] {
        tiers.insert(class, slots);
    }
    tiers
}

/// 组件序名 → L1 `kernel::schema::model::Part`（五值闭集；词面取 `Part` 的变体名）。
fn part_of(text: &str) -> Option<Part> {
    FIXED_ORDER
        .iter()
        .copied()
        .find(|part| format!("{part:?}").eq_ignore_ascii_case(text.trim()))
}

/// 配置面档名 → L1 `kernel::schema::model::Class`（五值闭集）。
fn class_of(tier: Tier) -> Class {
    match tier {
        Tier::Regular => Class::Regular,
        Tier::Reaction => Class::Reaction,
        Tier::Boost => Class::Boost,
        Tier::Director => Class::Director,
        Tier::Attendee => Class::Attendee,
    }
}

/// 装配第 ③ 步：一个目录开 `kernel_store` 的 crate 根聚合体（三组件 + 快照器）。
///
/// 三个组件（原子流件 / 事件轴 / 状态面）由 `kernel::store::Store::new` 一次开齐：
/// 状态面与原子流件共用**同一个** `Arc<Stream>`（同发号计数器、同落盘件），口径见
/// `kernel::store::atomlog::Stream` 的头注与本模块头注的 `store` 字段条。
fn build_components(run_dir: &Path) -> Result<Store<Aggregate>, Error> {
    let mut registry = Registry::new();
    registry
        .register(clock_partition())
        .map_err(|_| Error::Config)?;
    registry
        .register(cfg_partition())
        .map_err(|_| Error::Config)?;
    let checkpoint = Checkpointer::new(registry, snapshot_dir(run_dir)).map_err(store_error)?;
    let store = Store::new(run_dir, STREAM_CAP, checkpoint).map_err(store_error)?;
    Ok(store)
}

/// 世界的**可快照面投影**（`kernel::store::Store<S>` 的型参 `S`）。
///
/// 注册两个分区：`clock`（钟面 `hour`/`turn`/`day`）与 `cfg`（八段配置 + `seed` + `place_count`）。
#[derive(Debug)]
pub struct Aggregate {
    /// 权威钟小时（未知时 `None`）。
    clock_hour: Option<f64>,
    /// 权威钟回合号。
    clock_turn: i64,
    /// 权威钟日序。
    clock_day: u32,
    /// 八段业务配置的装配期不可变快照（`cfg` 分区的载荷）。
    cfg: Snapshot,
    /// 世界种子（`cfg` 分区的附带键）：恢复面重建天气相位偏移的输入。
    seed: i64,
    /// 随机总账完整游标状态（随 `cfg` 分区持久化，保证续跑随机序列不断裂）。
    rng_state: Option<kernel::engine::rng_book::State>,
    /// 书载光线观察行表（随 `cfg` 分区持久化，保证续跑不丢天光观察）。
    light_obs: Vec<Row>,
    /// 定时事件队列原生跨日快照（`Queue::snapshot()`）。
    event_queue_items: Vec<QueueItem>,
    /// 定时事件队列兼容镜像 `(evt_time, eid)`。
    scheduled_events: Vec<(f64, i64)>,
    /// 地点表长度（`cfg` 分区的附带键）：恢复面据此重建 `Space` 网格宽。
    place_count: usize,
}

impl Aggregate {
    /// 从世界取可快照面投影（写档前的投影取态）。
    fn from_world(world: &World) -> Self {
        let items = world.event_queue.snapshot();
        let compat = items.iter().map(|it| (it.hour, it.eid)).collect();
        Self {
            clock_hour: world.clock.hour(),
            clock_turn: world.clock.turn(),
            clock_day: world.clock.day(),
            cfg: world.cfg.clone(),
            seed: world.rng.seed(),
            rng_state: Some(world.rng.get_state()),
            light_obs: world.light_obs.clone(),
            event_queue_items: items,
            scheduled_events: compat,
            place_count: world.place_count.max(1),
        }
    }
}

/// `clock` 分区的取态 / 回填两面：确保 `save_checkpoint -> resume` 真实续接 `turn`/`hour`/`day`。
fn clock_partition() -> CheckpointSpec<Aggregate> {
    CheckpointSpec {
        name: "clock",
        to_state: Box::new(|aggregate: &Aggregate| {
            Ok(serde_json::json!({
                "hour": aggregate.clock_hour,
                "turn": aggregate.clock_turn,
                "day": aggregate.clock_day,
            }))
        }),
        from_state: Box::new(|aggregate: &mut Aggregate, value: serde_json::Value| {
            let Some(obj) = value.as_object() else {
                return Err(kernel::store::Error::Fs(kernel::schema::fsio::Error::Io {
                    path: PathBuf::new(),
                    source: std::io::Error::other("clock 分区不是对象"),
                }));
            };
            aggregate.clock_hour = obj.get("hour").and_then(serde_json::Value::as_f64);
            aggregate.clock_turn = obj
                .get("turn")
                .and_then(serde_json::Value::as_i64)
                .unwrap_or(0);
            aggregate.clock_day = obj
                .get("day")
                .and_then(serde_json::Value::as_u64)
                .and_then(|v| u32::try_from(v).ok())
                .unwrap_or(0);
            Ok(())
        }),
    }
}

/// `cfg` 分区的取态 / 回填两面：八段业务配置随断点档走。
///
/// `S` 是本 crate 的快照聚合体（[`Aggregate`]）——`cfg` 取的是世界的八段配置快照，
/// 回填面把档内配置写回聚合体的 `cfg` 字段（恢复期的配置来源，见规格断点恢复口径条）。
///
/// **序列化面**：`crate::mech::config::Snapshot` 只有手写 `Deserialize`（`Arc<str>` 的
/// `Serialize` 挂在 serde 的 `rc` 特性下，本工作区未开），故取态面**手写**三张表的落盘形
/// （`values` / `numbers` / `flags`），与 `Snapshot` 的反序列化面逐键对称——不另立第二份键名表。
fn cfg_partition() -> CheckpointSpec<Aggregate> {
    CheckpointSpec {
        name: "cfg",
        to_state: Box::new(|aggregate: &Aggregate| {
            let mut values = serde_json::Map::new();
            for (k, v) in &aggregate.cfg.values {
                values.insert(k.clone(), serde_json::Value::String(v.as_ref().to_owned()));
            }
            let mut numbers = serde_json::Map::new();
            for (k, v) in &aggregate.cfg.numbers {
                numbers.insert(k.clone(), serde_json::Value::from(*v));
            }
            let mut flags = serde_json::Map::new();
            for (k, v) in &aggregate.cfg.flags {
                flags.insert(k.clone(), serde_json::Value::Bool(*v));
            }
            let mut out = serde_json::Map::new();
            out.insert("values".to_string(), serde_json::Value::Object(values));
            out.insert("numbers".to_string(), serde_json::Value::Object(numbers));
            out.insert("flags".to_string(), serde_json::Value::Object(flags));
            out.insert("seed".to_string(), serde_json::Value::from(aggregate.seed));
            if let Some(rng_state) = aggregate.rng_state.as_ref()
                && let Ok(encoded) = serde_json::to_value(rng_state)
            {
                out.insert("rng_state".to_string(), encoded);
            }
            if !aggregate.light_obs.is_empty()
                && let Ok(encoded) = serde_json::to_value(&aggregate.light_obs)
            {
                out.insert("light_obs".to_string(), encoded);
            }
            if !aggregate.event_queue_items.is_empty()
                && let Ok(encoded) = serde_json::to_value(&aggregate.event_queue_items)
            {
                out.insert("event_queue_items".to_string(), encoded);
            }
            if !aggregate.scheduled_events.is_empty()
                && let Ok(encoded) = serde_json::to_value(&aggregate.scheduled_events)
            {
                out.insert("scheduled_events".to_string(), encoded);
            }
            out.insert(
                "place_count".to_string(),
                serde_json::Value::from(u64::try_from(aggregate.place_count.max(1)).unwrap_or(1)),
            );
            Ok(serde_json::Value::Object(out))
        }),
        from_state: Box::new(|aggregate: &mut Aggregate, mut value: serde_json::Value| {
            // 附带键（非 Snapshot 三表形）先剥离；缺键按旧档兼容，键在但形坏则显式报错。
            let make_err = |msg: String| {
                kernel::store::Error::Fs(kernel::schema::fsio::Error::Io {
                    path: PathBuf::new(),
                    source: std::io::Error::other(msg),
                })
            };
            let seed = match value.as_object_mut().and_then(|o| o.remove("seed")) {
                None | Some(serde_json::Value::Null) => 0,
                Some(v) => v
                    .as_i64()
                    .ok_or_else(|| make_err("cfg 分区 seed 非整数".to_string()))?,
            };
            let rng_state: Option<kernel::engine::rng_book::State> =
                match value.as_object_mut().and_then(|o| o.remove("rng_state")) {
                    None | Some(serde_json::Value::Null) => None,
                    Some(v) => Some(
                        serde_json::from_value(v)
                            .map_err(|err| make_err(format!("cfg 分区 rng_state 损坏：{err}")))?,
                    ),
                };
            let light_obs: Vec<Row> =
                match value.as_object_mut().and_then(|o| o.remove("light_obs")) {
                    None | Some(serde_json::Value::Null) => Vec::new(),
                    Some(v) => serde_json::from_value(v)
                        .map_err(|err| make_err(format!("cfg 分区 light_obs 损坏：{err}")))?,
                };
            let event_queue_items: Vec<QueueItem> = match value
                .as_object_mut()
                .and_then(|o| o.remove("event_queue_items"))
            {
                None | Some(serde_json::Value::Null) => Vec::new(),
                Some(v) => serde_json::from_value(v)
                    .map_err(|err| make_err(format!("cfg 分区 event_queue_items 损坏：{err}")))?,
            };
            let scheduled_events: Vec<(f64, i64)> = match value
                .as_object_mut()
                .and_then(|o| o.remove("scheduled_events"))
            {
                None | Some(serde_json::Value::Null) => Vec::new(),
                Some(v) => serde_json::from_value(v)
                    .map_err(|err| make_err(format!("cfg 分区 scheduled_events 损坏：{err}")))?,
            };
            let place_count = match value.as_object_mut().and_then(|o| o.remove("place_count")) {
                None | Some(serde_json::Value::Null) => 1,
                Some(v) => v
                    .as_u64()
                    .and_then(|n| usize::try_from(n).ok())
                    .filter(|&n| n >= 1)
                    .ok_or_else(|| make_err("cfg 分区 place_count 非法".to_string()))?,
            };
            let snapshot: Snapshot = serde_json::from_value(value)
                .map_err(|err| make_err(format!("cfg 分区回填失败：{err}")))?;
            aggregate.cfg = snapshot;
            aggregate.seed = seed;
            aggregate.rng_state = rng_state;
            aggregate.light_obs = light_obs;
            aggregate.event_queue_items = event_queue_items;
            aggregate.scheduled_events = scheduled_events;
            aggregate.place_count = place_count;
            Ok(())
        }),
    }
}

/// 检查点旁路档：状态面副本与流件水位。回滚缺任一旁路即 fail-closed。
pub fn checkpoint_state_sidecar(checkpoint_file: &str) -> String {
    format!("{checkpoint_file}.state.json")
}

/// 检查点旁路档：`next_aid` / `next_eid` 水位。
pub fn checkpoint_cut_sidecar(checkpoint_file: &str) -> String {
    format!("{checkpoint_file}.cut.json")
}

/// 检查点旁路档：当时的 `cost.jsonl` 副本。
pub fn checkpoint_cost_sidecar(checkpoint_file: &str) -> String {
    format!("{checkpoint_file}.cost.jsonl")
}

/// 检查点旁路档：当时的 `degrade.jsonl` 副本。
pub fn checkpoint_degrade_sidecar(checkpoint_file: &str) -> String {
    format!("{checkpoint_file}.degrade.jsonl")
}

fn write_checkpoint_sidecars(
    checkpoint_path: &Path,
    run_dir: &Path,
    next_aid: i64,
    next_eid: i64,
) -> Result<(), Error> {
    let dir = checkpoint_path.parent().ok_or(Error::Io)?;
    let file_name = checkpoint_path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or(Error::Io)?;
    let state_src = run_dir.join(STATE_FILE);
    fs::copy(&state_src, dir.join(checkpoint_state_sidecar(file_name))).map_err(|_| Error::Io)?;
    let cut = serde_json::json!({
        "next_aid": next_aid,
        "next_eid": next_eid,
    });
    let cut_text = serde_json::to_string(&cut).map_err(|_| Error::Config)?;
    fs::write(dir.join(checkpoint_cut_sidecar(file_name)), cut_text).map_err(|_| Error::Io)?;
    copy_optional_file(
        &crate::mech::audit::cost_file_path(run_dir),
        &dir.join(checkpoint_cost_sidecar(file_name)),
    )?;
    copy_optional_file(
        &crate::mech::audit::degrade_file_path(run_dir),
        &dir.join(checkpoint_degrade_sidecar(file_name)),
    )?;
    Ok(())
}

fn copy_optional_file(src: &Path, dst: &Path) -> Result<(), Error> {
    if src.is_file() {
        fs::copy(src, dst).map_err(|_| Error::Io)?;
    } else if dst.exists() {
        fs::remove_file(dst).map_err(|_| Error::Io)?;
    }
    Ok(())
}

/// 快照器目录名（**当前工作目录下的单段相对名**）：L1 `kernel::schema::fsio::safe_dir`
/// 强制校验相对路径且不得越出 CWD，故本目录不可改为绝对路径或 `run_dir` 子目录。
///
/// 附加 `run_dir` 全路径的确定性 64-bit FNV-1a 摘要，避免不同父目录但同名 basename 的
/// `run_dir` 发生快照目录碰撞；写侧（`Checkpointer::new`）、读侧（`engine::read_checkpoint`）
/// 与测试共用本单一定义点。`chain` 与 `resume` 须在同一 CWD 下执行。
#[must_use]
pub fn snapshot_dir(run_dir: &Path) -> PathBuf {
    let name = run_dir
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "world".to_string());
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in run_dir.to_string_lossy().as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    PathBuf::from(format!("{name}_{hash:016x}_snapshot"))
}

/// `kernel_store` 错误面到本 crate 错误面的收口：IO 类落 `Io`，其余落 `Config`。
fn store_error(err: kernel::store::Error) -> Error {
    match err {
        kernel::store::Error::Fs(_) => Error::Io,
        _ => Error::Config,
    }
}

/// 装配第 ④ 步：装载世界背景（可读且非空；失败即 `Worldview`）。
fn mount_background(path: &Path) -> Result<(), Error> {
    let text = fs::read_to_string(path).map_err(|_| Error::Worldview)?;
    if text.trim().is_empty() {
        return Err(Error::Worldview);
    }
    Ok(())
}

/// 二维地图高度：`y = 0` 为露天街道（地点落位），`y = 2` 为围合内院。
const MAP_HEIGHT: i32 = 5;
/// 地点落位行（边界行，室内掩膜判室外）。
const PLACE_ROW: i32 = 0;
/// 围合内院行。
const COURT_ROW: i32 = 2;

/// 装配第 ⑤ 步：几何。
///
/// `Space` 契约不要求高度为 1。高度 1 的开敞行上未阻光格全在边界，室内掩膜会塌成全室外；
/// 这里改用高度 5 的二维网格：地点仍落在 `Cell(0, idx, 0)` 以保持注册与既有 `[z, x, y]`
/// 落盘，内院用墙围合，使室内格可被掩膜认出。
/// `roads.yaml` 若存在，移动只走这些道路；缺文件时仍用格子寻路。
fn road_hops(run_dir: &std::path::Path, from: &str, dest: &str) -> Option<usize> {
    let raw = std::fs::read_to_string(run_dir.join("roads.yaml")).ok()?;
    let roads: Vec<[String; 2]> = yaml_serde::from_str(&raw).ok()?;
    if roads.is_empty() {
        return None;
    }
    let mut adj: std::collections::BTreeMap<String, Vec<String>> = std::collections::BTreeMap::new();
    for [a, b] in roads {
        adj.entry(a.clone()).or_default().push(b.clone());
        adj.entry(b).or_default().push(a);
    }
    let mut seen = std::collections::BTreeSet::new();
    let mut queue = std::collections::VecDeque::from([(from.to_string(), 0usize)]);
    seen.insert(from.to_string());
    while let Some((here, hops)) = queue.pop_front() {
        if here == dest {
            return Some(hops.max(1));
        }
        if let Some(nexts) = adj.get(&here) {
            for next in nexts {
                if seen.insert(next.clone()) {
                    queue.push_back((next.clone(), hops + 1));
                }
            }
        }
    }
    Some(0)
}

fn build_space_with_places(place_count: usize, places: &[String]) -> Result<Space, Error> {
    let n = place_count.max(places.len()).max(1);
    // 内院至少要有一格不贴左右边界，故宽度下限为 3。
    let width = i32::try_from(n.max(3)).map_err(|_| Error::Config)?;
    let mut space = Space::new(width, MAP_HEIGHT, (0, 0));
    // `Space::new` 默认无层；确保层 0 存在，使 `sight::witnesses_of` / `light_field` 真正可用。
    {
        let layer = space.layer(0);
        for y in 0..MAP_HEIGHT {
            for x in 0..width {
                let wall = y == 1 || y == 3 || (y == COURT_ROW && (x == 0 || x == width - 1));
                if wall && let Some(idx) = layer.index(x, y) {
                    layer.blocked_mut()[idx] = true;
                }
            }
        }
    }
    space.invalidate();
    for (idx, place) in places.iter().enumerate() {
        let x = i32::try_from(idx).map_err(|_| Error::Config)?;
        space
            .set_place_cell(place, kernel::engine::space::Cell(0, x, PLACE_ROW))
            .map_err(|_| Error::Config)?;
    }
    Ok(space)
}

/// 将 `Weather` 当前尘面写回对应层的 `Space` 尘列。
fn sync_weather_dust_into(space: &mut Space, weather: &Weather) {
    for (z, cells) in weather.dust() {
        let dust = space.layer(*z).dust_mut();
        if dust.len() == cells.len() {
            dust.copy_from_slice(cells);
        }
    }
}

/// 候选 `sight.yaml` 路径：运行目录、世界背景旁、以及常见的 `worldsim/` 配置子目录。
fn sight_yaml_candidates(run_dir: &Path, af_world_path: Option<&Path>) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut push = |path: PathBuf| {
        if !out.iter().any(|seen| seen == &path) {
            out.push(path);
        }
    };
    push(run_dir.join("sight.yaml"));
    push(run_dir.join("worldsim").join("sight.yaml"));
    if let Some(parent) = run_dir.parent() {
        push(parent.join("worldsim").join("sight.yaml"));
        push(parent.join("configs").join("worldsim").join("sight.yaml"));
    }
    if let Some(af_world_path) = af_world_path
        && let Some(parent) = af_world_path.parent()
    {
        push(parent.join("sight.yaml"));
        push(parent.join("worldsim").join("sight.yaml"));
    }
    out
}

/// 从首个可解析的 `sight.yaml` 装载 10 键视线参数。
///
/// 缺件或仅有脚手架占位（不含 10 键）时用缺省；在档且已写出视线键但形坏则 fail-closed。
fn load_sight_params(run_dir: &Path, af_world_path: Option<&Path>) -> Result<sight::Params, Error> {
    for path in sight_yaml_candidates(run_dir, af_world_path) {
        if !path.is_file() {
            continue;
        }
        let text = fs::read_to_string(&path).map_err(|_| Error::Config)?;
        match parse_sight_params(&text)? {
            Some(params) => return Ok(params),
            None => continue,
        }
    }
    Ok(default_sight_params())
}

/// 10 键视线参数名（与 `sight::Params` 字段同名）。
const SIGHT_PARAM_KEYS: [&str; 10] = [
    "light_decay",
    "light_min",
    "fog_k",
    "dust_block",
    "daylight_default",
    "dark_light",
    "sight_range",
    "hear_radius",
    "floor_weight",
    "sight_dust_damp",
];

/// 映射是否带有任一视线参数键。
fn mapping_has_sight_keys(map: &yaml_serde::Mapping) -> bool {
    SIGHT_PARAM_KEYS.iter().any(|key| map.get(*key).is_some())
}

/// 接受扁平 10 键，或仅包裹一层 `sight:` 且内层仍是这 10 键。
///
/// 返回 `Ok(None)` 表示该件不是视线参数档（例如脚手架只写了 `sight.enabled`）。
fn parse_sight_params(text: &str) -> Result<Option<sight::Params>, Error> {
    if let Ok(params) = yaml_serde::from_str::<sight::Params>(text) {
        return Ok(Some(params));
    }
    let value: yaml_serde::Value = yaml_serde::from_str(text).map_err(|_| Error::Config)?;
    if let Some(map) = value.as_mapping() {
        if mapping_has_sight_keys(map) {
            return yaml_serde::from_value(value)
                .map(Some)
                .map_err(|_| Error::Config);
        }
        if let Some(inner) = map.get("sight").cloned() {
            if inner.as_mapping().is_some_and(mapping_has_sight_keys) {
                return yaml_serde::from_value(inner)
                    .map(Some)
                    .map_err(|_| Error::Config);
            }
            return Ok(None);
        }
    }
    Ok(None)
}

/// 装配第 ⑥ 步：角色建档与落位（空间 v1）。
///
/// 逐卡走 `crate::mech::agents::build_agent`：needs 基线由画像在场标记派生、状态八写落状态仓；
/// 若卡面携 `location`（须在 `places` 名单内），同步写 `agent/<名>/location` 与
/// `agent/<名>/cell`（`[0, idx, 0]`，供 `economy::cell_of` 与 `consistency::cell_of` 读取）；
/// 缺席即不落位（未知不编造）。
fn build_agents(
    spec: &Spec<'_>,
    agents_cfg: &crate::mech::config::Agents,
    store: &mut Store<Aggregate>,
    sink: &mut Ledger,
) -> Result<(Agent, Roster), Error> {
    let when = When {
        turn: START_TURN,
        hour: None,
        tick: 0,
        day: Some(0),
    };
    when.validate().map_err(|_| Error::Config)?;
    let mut names: Vec<String> = Vec::with_capacity(spec.cards.len());
    let mut last: Option<Agent> = None;
    for card in spec.cards {
        let agent = crate::mech::agents::build_agent(
            &card.name,
            &card.persona,
            &when,
            agents_cfg,
            store,
            sink,
        )
        .map_err(|_| Error::Config)?;
        if let Some(location) = &card.location {
            let Some(idx) = spec.places.iter().position(|place| place == location) else {
                return Err(Error::Config);
            };
            let x = i32::try_from(idx).map_err(|_| Error::Config)?;
            crate::mech::agents::place_agent(store, &card.name, location)
                .map_err(|_| Error::Config)?;
            write_agent_cell(store, &card.name, kernel::engine::space::Cell(0, x, 0))?;
        }
        names.push(card.name.clone());
        last = Some(agent);
    }
    // 角色注册表落状态仓（顶层键 `agents`，名单值）：settle 的全体衰减与恢复面
    // （名册为 None）都靠它枚举在册角色。名单在装配后不变（一人一地、无增减员机制）。
    let registry: Vec<serde_json::Value> = names
        .iter()
        .map(|name| serde_json::Value::from(name.as_str()))
        .collect();
    store
        .write_entry("agents", &serde_json::Value::Array(registry), "assembly")
        .map_err(|_| Error::Config)?;
    let places_json: Vec<serde_json::Value> = spec
        .places
        .iter()
        .map(|place| serde_json::Value::from(place.as_str()))
        .collect();
    store
        .write_entry("places", &serde_json::Value::Array(places_json), "assembly")
        .map_err(|_| Error::Config)?;
    let roster = Roster::new(names).map_err(|_| Error::Config)?;
    let agents = last.ok_or(Error::Config)?;
    Ok((agents, roster))
}

/// 将角色所在网格坐标写入状态仓 `agent/<名>/cell`（三元整数数组 `[z, x, y]`，
/// 与 `economy::cell_of` / `consistency::cell_of` 契约一致）。
fn write_agent_cell(
    store: &mut Store<Aggregate>,
    name: &str,
    cell: kernel::engine::space::Cell,
) -> Result<(), Error> {
    store
        .write_entry(
            &format!("agent/{name}/cell"),
            &serde_json::json!([cell.0, cell.1, cell.2]),
            name,
        )
        .map(|_| ())
        .map_err(|_| Error::Config)
}

/// 从状态仓读取字符串数组键（单源复用）。
fn read_string_list_from_store(store: &mut Store<Aggregate>, key: &str) -> Vec<String> {
    let Some(entry) = store.state_mut().read(key) else {
        return Vec::new();
    };
    let Some(items) = entry.value.as_array() else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| item.as_str().map(str::to_string))
        .collect()
}

/// 从状态仓读取 `"agents"` 注册表（供装配期构建轮转环序）。
fn roster_names_from_store(store: &mut Store<Aggregate>) -> Vec<String> {
    read_string_list_from_store(store, "agents")
}

/// 由角色名列表构造 `schedule::Order` 轮转环序。
fn build_ring(names: &[String]) -> Order {
    let mut ring = Order::new(ScheduleMode::RoundRobin);
    for name in names {
        if ring.add_actor(name).is_err() {
            // 重复角色名跳过，保持环序唯一性。
        }
    }
    ring
}

/// 从状态仓读取装配期落盘的地点表（供 `resume` 恢复格索引映射）。
fn read_places_from_store(store: &mut Store<Aggregate>) -> Vec<String> {
    read_string_list_from_store(store, "places")
}

/// 恢复期按 `run_dir/af_world.{yaml,json}` 重新装载四键世界观视图。
///
/// 某一候选文件在档但解析失败时继续尝试下一候选；全部失败或两档皆缺 ⇒
/// `Err(Error::Worldview)`，不落空视图。
fn load_worldview_from_run_dir(
    run_dir: &Path,
    sink: &mut Ledger,
) -> Result<worldview::View, Error> {
    for name in ["af_world.yaml", "af_world.json"] {
        let path = run_dir.join(name);
        if path.is_file()
            && let Ok(view) = worldview::load(&path, sink)
        {
            return Ok(view);
        }
    }
    Err(Error::Worldview)
}

/// 缺省视线参数（单源取自 `kernel::schema::tuning`，用于未单独提供 `sight.yaml` 时的确定性计算）。
fn default_sight_params() -> sight::Params {
    sight::Params {
        light_decay: 0.80,
        light_min: 0.05,
        fog_k: 0.32,
        dust_block: u16::from(kernel::schema::tuning::DUST_BLOCK),
        daylight_default: kernel::schema::tuning::DAYLIGHT,
        dark_light: kernel::schema::consts::DARK_LIGHT,
        sight_range: u32::try_from(kernel::schema::tuning::SIGHT_RANGE).unwrap_or(60),
        hear_radius: 12.0,
        floor_weight: 3.0,
        sight_dust_damp: kernel::schema::tuning::SIGHT_DUST_DAMP,
    }
}

/// 天气相位偏移的派生（2026-12-15 裁决）：新建一本 `seed` 的临时账、从 `weather`
/// 流抽一发乘 `TAU`——纯函数口径：同种子恒同值。装配与恢复两条路径走同一派生，
/// 故相位无需进档；流的第一发被消耗是确定性的，不影响回合内语义（天气机制本身
/// 不抽随机）。
fn weather_phase0(seed: i64) -> f64 {
    let mut book = Book::new(seed);
    let draw = book.draw("weather", 1.0).unwrap_or_else(|_| vec![0.0]);
    std::f64::consts::TAU * draw.first().copied().unwrap_or(0.0)
}

/// 恢复面（无配置）用的最小天气配置：`enabled = false`，四界取严格递增的占位。
fn minimal_weather_cfg() -> crate::mech::config::Weather {
    crate::mech::config::Weather {
        enabled: false,
        period: 0.0,
        speed: 0.0,
        peak: 0.0,
        indoor_factor: 0.0,
        dose_rate: 0.0,
        dose_decay: 0.0,
        band_w: 0.0,
        tier_bounds: [0.1, 0.3, 0.6, 0.9],
        canvas_cap: 0,
        forced_level: None,
    }
}

/// 恢复面（无配置）用的最小经济配置：全部阈值取零、账目来源空表。
fn minimal_economy() -> crate::mech::config::Economy {
    crate::mech::config::Economy {
        evidence_threshold: 0.0,
        attention_cost: 0.0,
        boost_per_round: 0.0,
        boost_max_stock: 0.0,
        deposit_rate: 0.0,
        loan_rate: 0.0,
        ledger_sources: Vec::new(),
        reputation_decay: 0.0,
        reputation_min: 0.0,
        reputation_max: 0.0,
        pitch_reward: 0.0,
        pitch_period_rounds: 0.0,
        pitch_vote_enabled: false,
        steal_hostility_threshold: 0.0,
        consume_per_agent: 0.0,
        upkeep_fee: 0.0,
        overdue_rep_penalty: 0.0,
    }
}

/// 恢复面（无配置）用的空快照：三张表皆空，读面一律 `Err`。
fn empty_snapshot() -> Snapshot {
    Snapshot {
        values: HashMap::new(),
        numbers: HashMap::new(),
        flags: HashMap::new(),
    }
}

/// 装配第 ⑧ 步：账本绑定（降级台账落运行目录的 `audit/`）。
fn bind_ledger(sink: &mut Ledger, run_dir: &Path) -> Result<(), Error> {
    let dir = run_dir.join("audit");
    fs::create_dir_all(&dir).map_err(|_| Error::Io)?;
    // 追加模式打开：确保 `resume` 续跑不会覆盖截断既有 `degrade.jsonl` 审计历史。
    let file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("degrade.jsonl"))
        .map_err(|_| Error::Io)?;
    sink.set_mirror(Box::new(file));
    Ok(())
}

/// 目标运行目录内是否已有本世界写出的流件（重入守卫的判据）。
fn stream_present(run_dir: &Path) -> bool {
    STREAM_FILES.iter().any(|name| run_dir.join(name).exists())
}

/// 目标运行目录内三流件的存在面（失败清理的基准）。
fn stream_presence(run_dir: &Path) -> [bool; 3] {
    [
        run_dir.join(STREAM_FILES[0]).exists(),
        run_dir.join(STREAM_FILES[1]).exists(),
        run_dir.join(STREAM_FILES[2]).exists(),
    ]
}

/// 清掉本次装配写出的流件（八步中任一步失败后的「不落半个世界」闸）。
///
/// 只清「装配前不存在、装配后存在」的那些流件；不碰本次装配之外的产物。状态面
/// （[`STATE_FILE`]）与三流件同等对待，一并清掉，使失败后目录里不残留任何本次产物。
fn remove_created(run_dir: &Path, pre: [bool; 3]) {
    for (name, existed) in STREAM_FILES.iter().zip(pre.iter()) {
        if !*existed {
            let _ = fs::remove_file(run_dir.join(name)); // 已申报 §11.16.9 #19
        }
    }
    let _ = fs::remove_file(run_dir.join(STATE_FILE)); // 已申报 §11.16.9 #20
}

/// RC15 / RC01 装配 leftover 的最小回归。
#[cfg(test)]
mod leftover_regression {
    #![expect(clippy::expect_used, reason = "测试断言用的期望")]

    use super::*;
    use crate::mech::config::Snapshot;
    use crate::mech::weather;
    use kernel::schema::material_pack::Persona;
    use kernel::schema::port::{Ask, Pending, Reply, Request};

    struct Fake;

    impl Ask for Fake {
        fn ask<'a>(&'a self, _req: &'a Request) -> Pending<'a> {
            Box::pin(async move {
                Ok(Reply {
                    text: "ok".to_string(),
                })
            })
        }
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "world_asm_leftover_{tag}_{}_{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("临时目录可创建");
        dir
    }

    fn snapshot() -> Snapshot {
        let mut values = HashMap::new();
        let mut numbers = HashMap::new();
        let mut flags = HashMap::new();
        let order = ["perceive", "judge", "act", "settle", "reflect"];
        for (i, name) in order.iter().enumerate() {
            values.insert(
                format!("schedule.component_order.default.{i}"),
                Arc::from(*name),
            );
        }
        for tier in ["regular", "reaction", "boost", "director", "attendee"] {
            for (i, name) in order.iter().enumerate() {
                values.insert(
                    format!("schedule.component_order.per_class.{tier}.{i}"),
                    Arc::from(*name),
                );
            }
        }
        values.insert("schedule.next_acting.mode".to_string(), Arc::from("fifo"));
        numbers.insert("schedule.next_acting.llm_select_threshold".to_string(), 0.5);
        flags.insert("weather.enabled".to_string(), true);
        for (key, value) in [
            ("weather.period", 3.0),
            ("weather.speed", 1.0),
            ("weather.peak", 1.0),
            ("weather.indoor_factor", 0.5),
            ("weather.dose_rate", 0.1),
            ("weather.dose_decay", 0.9),
            ("weather.band_w", 2.0),
            ("weather.canvas_cap", 1024.0),
            ("weather.forced_level", 1.0),
        ] {
            numbers.insert(key.to_string(), value);
        }
        for (i, bound) in [0.1, 0.3, 0.6, 0.9].iter().enumerate() {
            numbers.insert(format!("weather.tier_bounds.{i}"), *bound);
        }
        for (key, value) in [
            ("economy.evidence_threshold", 0.5),
            ("economy.attention_cost", 1.0),
            ("economy.boost_per_round", 2.0),
            ("economy.boost_max_stock", 3.0),
            ("economy.deposit_rate", 0.01),
            ("economy.loan_rate", 0.05),
            ("economy.reputation_decay", 0.1),
            ("economy.reputation_min", -100.0),
            ("economy.reputation_max", 100.0),
            ("economy.pitch_reward", 1.0),
            ("economy.pitch_period_rounds", 3.0),
            ("economy.steal_hostility_threshold", 0.8),
            ("economy.consume_per_agent", 1.0),
            ("economy.upkeep_fee", 0.5),
            ("economy.overdue_rep_penalty", 1.0),
        ] {
            numbers.insert(key.to_string(), value);
        }
        flags.insert("economy.pitch_vote_enabled".to_string(), false);
        values.insert("economy.ledger_sources.0".to_string(), Arc::from("cash"));
        for need in [
            "libido_supply",
            "narcissistic_supply",
            "safety",
            "superego_pressure",
        ] {
            numbers.insert(format!("agents.needs_baseline.{need}"), 0.5);
            numbers.insert(format!("agents.decay_per_hour.{need}"), 0.01);
            numbers.insert(format!("agents.threshold.{need}"), 0.2);
        }
        for (key, value) in [
            ("agents.goal_cap", 3.0),
            ("agents.anxiety_max", 1.0),
            ("agents.aggression_max", 1.0),
            ("agents.upkeep_safety_drop", 0.1),
            ("agents.upkeep_aggression_bump", 0.1),
        ] {
            numbers.insert(key.to_string(), value);
        }
        for tier in ["regular", "reaction", "boost", "director", "attendee"] {
            numbers.insert(format!("budget.tiers.{tier}.max_calls"), 4.0);
        }
        values.insert("budget.default_class".to_string(), Arc::from("regular"));
        for (index, name) in ["classify", "cause", "consequences", "agency"]
            .iter()
            .enumerate()
        {
            values.insert(format!("judge.steps.{index}"), Arc::from(*name));
        }
        flags.insert("judge.votes_high_enabled".to_string(), false);
        numbers.insert("judge.votes_high".to_string(), 3.0);
        numbers.insert("judge.drive_delta_limit".to_string(), 20.0);
        for (key, value) in [
            ("consistency.conf.时间线", 0.9),
            ("consistency.conf.事实", 0.8),
            ("consistency.conf.世界观", 0.7),
            ("consistency.conf.人物", 0.6),
            ("consistency.period_words.清晨.lo", 5.0),
            ("consistency.period_words.清晨.hi", 8.0),
            ("consistency.period_words.上午.lo", 8.0),
            ("consistency.period_words.上午.hi", 11.0),
            ("consistency.period_words.中午.lo", 11.0),
            ("consistency.period_words.中午.hi", 13.0),
            ("consistency.period_words.下午.lo", 13.0),
            ("consistency.period_words.下午.hi", 17.0),
            ("consistency.period_words.傍晚.lo", 17.0),
            ("consistency.period_words.傍晚.hi", 19.0),
            ("consistency.period_words.夜晚.lo", 19.0),
            ("consistency.period_words.夜晚.hi", 23.0),
            ("consistency.period_words.深夜.lo", 23.0),
            ("consistency.period_words.深夜.hi", 5.0),
            ("consistency.digest_cap", 8.0),
            ("limits.neighborhood_visits", 8.0),
            ("limits.cascade_passes", 3.0),
        ] {
            numbers.insert(key.to_string(), value);
        }
        Snapshot {
            values,
            numbers,
            flags,
        }
    }

    fn assemble(dir: &Path) -> World {
        let bg = dir.join("af_world.json");
        fs::write(
            &bg,
            "{\"version\":1,\"producer\":\"world_asm.test\",\"world_class\":{\"era\":\"架空\"},\
\"world_rules\":[],\"world_baseline\":{},\"world_chain\":\"\"}",
        )
        .expect("背景可写");
        let run = dir.join("run");
        let fake = Fake;
        let places = vec!["门厅".to_string(), "后院".to_string()];
        let cards = vec![Card {
            name: "阿澜".to_string(),
            persona: Persona {
                freud_id: "id".to_string(),
                freud_core_conflict: "conflict".to_string(),
                freud_defenses: vec!["rationalization".to_string()],
                jung_archetype: "sage".to_string(),
                jung_individuation_stage: "middle".to_string(),
                consistency_rules: vec!["rule".to_string()],
                freud_superego: None,
                jung_shadow: None,
            },
            location: Some("门厅".to_string()),
        }];
        let spec = Spec {
            af_world_path: &bg,
            run_dir: &run,
            seed: 7,
            llm: &fake,
            places: &places,
            cards: &cards,
            light_obs: None,
            cfg: snapshot(),
        };
        World::new(&spec).expect("装配成功")
    }

    #[test]
    fn new_world_starts_at_default_hour() {
        let dir = temp_dir("clock");
        let world = assemble(&dir);
        assert_eq!(
            world.clock_snapshot().1,
            Some(kernel::engine::daylight::DEFAULT_HOUR)
        );
    }

    #[test]
    fn assembled_map_keeps_places_and_indoor_court() {
        let dir = temp_dir("geom");
        let world = assemble(&dir);
        assert_eq!(
            world.space.place_cell("门厅"),
            Some(kernel::engine::space::Cell(0, 0, 0))
        );
        assert_eq!(
            world.space.place_cell("后院"),
            Some(kernel::engine::space::Cell(0, 1, 0))
        );
        let mask = weather::indoor_mask(&world.space, 0);
        let (w, _) = world.space.size();
        let court = world
            .space
            .layer_of(0)
            .and_then(|layer| layer.index(1, COURT_ROW))
            .expect("内院格");
        assert!(
            mask.get(court).copied().unwrap_or(false),
            "围合内院应判室内，宽={w} 掩膜={mask:?}"
        );
        let street = world
            .space
            .layer_of(0)
            .and_then(|layer| layer.index(0, PLACE_ROW))
            .expect("街道格");
        assert!(
            !mask.get(street).copied().unwrap_or(true),
            "地点街道应保持室外"
        );
    }

    #[test]
    fn weather_dust_is_written_back_into_space() {
        let dir = temp_dir("dust");
        let mut world = assemble(&dir);
        let sky = world.weather_mut().tick(1);
        assert!(sky.level > kernel::schema::tuning::STORM_ON);
        world.sync_weather_dust();
        let weather_dust = world.weather.dust().get(&0).cloned().expect("天气尘面");
        let space_dust = world
            .space
            .layer_of(0)
            .map(|layer| layer.dust().to_vec())
            .expect("空间尘列");
        assert_eq!(space_dust, weather_dust);
        assert!(
            space_dust.iter().any(|cell| *cell > 0),
            "风暴后空间尘不得仍全 0：{space_dust:?}"
        );
    }

    #[test]
    fn sight_yaml_overrides_default_range() {
        let dir = temp_dir("sight");
        let run = dir.join("run");
        fs::create_dir_all(&run).expect("run 目录");
        fs::write(
            run.join("sight.yaml"),
            "light_decay: 0.80\nlight_min: 0.05\nfog_k: 0.32\ndust_block: 225\n\
daylight_default: 0.55\ndark_light: 0.12\nsight_range: 7\nhear_radius: 12.0\n\
floor_weight: 3.0\nsight_dust_damp: 0.85\n",
        )
        .expect("sight.yaml 可写");
        let world = assemble(&dir);
        assert_eq!(world.sight_params().sight_range, 7);
    }
}
