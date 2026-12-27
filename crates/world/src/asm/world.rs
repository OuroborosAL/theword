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

/// 供行动规划器消费的单角色只读感知快照（阶段 C：`perceive_snapshot`）。
#[derive(Clone, Debug, PartialEq)]
pub struct Perception {
    /// 行动者名。
    pub actor: String,
    /// 当前位置（未落位时 `None`）。
    pub location: Option<String>,
    /// 全部合法地点名表。
    pub places: Vec<String>,
    /// 其他在册存活角色名表。
    pub other_agents: Vec<String>,
    /// 当前环境天光（未知时 `None`）。
    pub ambient_light: Option<f64>,
    /// 当前声誉值。
    pub reputation: f64,
    /// 该角色亲眼目击过的最近历史事件摘要。
    pub memories: Vec<String>,
    /// 世界观约束规则（来自 `af_world`）。
    pub world_rules: Vec<String>,
    /// 当前天况强度（0.0–1.0+，来自 `weather`）。
    pub weather_level: f64,
    /// 当前五档天况文案（如 `无风` / `扬沙` / `沙尘暴`）。
    pub weather_text: String,
    /// 当前回合号。
    pub turn: i64,
    /// 当前日内小时（未知时 `None`）。
    pub hour: Option<f64>,
}

/// 单角色全状态只读认知/身体/社交投影（Batch 1 增量出口；不影响现有 `Perception` 字段面）。
#[derive(Clone, Debug, PartialEq)]
pub struct ActorBrief {
    /// 行动者名。
    pub actor: String,
    /// 当前位置（未落位时 `None`）。
    pub location: Option<String>,
    /// 当前阵营（缺省 `None`）。
    pub faction: Option<String>,
    /// 与行动者同格的其他存活角色。
    pub co_located_agents: Vec<String>,
    /// 其他在册存活角色全集。
    pub other_agents: Vec<String>,
    /// 关键驱力值映射（`libido_supply` 等四键）。
    pub needs: std::collections::BTreeMap<String, f64>,
    /// 当前资产余额映射（`钱` / `粮食` / `物料`，及非零存款/贷款）。
    pub balances: std::collections::BTreeMap<String, i64>,
    /// 当前未清债务条目（含 `due_turn` 与 `status`）。
    pub debts: Vec<serde_json::Value>,
    /// 耳闻/谣言摘要。
    pub whispers: Vec<String>,
    /// 有向信任映射：`rel/{actor}/{other}/trust`。
    pub trust_map: std::collections::BTreeMap<String, f64>,
    /// 当前天气/沙尘暴露剂量。
    pub exposure_dose: f64,
    /// 当前声誉值。
    pub reputation: f64,
    /// 当前日序（0 起）。
    pub day: u32,
    /// 当前日内小时（未知时 `None`）。
    pub hour: Option<f64>,
    /// 当前回合号。
    pub turn: i64,
    /// 当前天况强度。
    pub weather_level: f64,
    /// 当前五档天况文案。
    pub weather_text: String,
    /// 当前环境天光（未知时 `None`）。
    pub ambient_light: Option<f64>,
}

/// 单回合轻量涌现计数器（供 Batch 2 接入 `metrics.rs`）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TurnMetrics {
    /// 本回合是否发生跨格移动。
    pub moved: bool,
    /// 本回合是否发生交易交割。
    pub traded: bool,
    /// 本回合新增债务条数。
    pub debts_added: u32,
    /// 本回合新触发逾期债务条数。
    pub debts_overdue: u32,
    /// 本回合是否产出重大事件。
    pub major_event: bool,
    /// 本回合死亡人数。
    pub deaths: u32,
    /// 本回合谣言传播条数。
    pub rumors_propagated: u32,
    /// 本回合天气暴露超阈扣减次数。
    pub exposure_penalties: u32,
}

/// 默认债务账期（回合数）。
const DEFAULT_DEBT_TERM_TURNS: i64 = 6;

/// 反应队列连续抢占上限（避免双角色乒乓饿死定时队列与主轮转环）。
const MAX_CONSECUTIVE_REACTIONS: u32 = 3;

/// 角色私有记忆结构化记录（供 `app` 经 `mind::sim::memory::rank_memories` 排序压实）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MemoryRecord {
    /// 事件号。
    pub eid: i64,
    /// 事件文本摘要。
    pub text: String,
    /// 事件发生回合号。
    pub turn: i64,
    /// 是否重大事件。
    pub is_major: bool,
    /// 来源标签（`"seen"` 或 `"heard"`）。
    pub source: String,
    /// 事件参与角色列表。
    pub actors: Vec<String>,
    /// 事件发生地点（未落位时 `None`）。
    pub location: Option<String>,
}

/// 暴露剂量超阈门槛（达到后扣减 `safety` 需求）。
const EXPOSURE_SAFETY_THRESHOLD: f64 = 1.0;

/// 信念表上限（每角色最多保留 32 条）。
const MAX_BELIEFS_PER_AGENT: usize = 32;

/// 谣言元数据上限（每角色最多保留 32 条）。
const MAX_RUMOR_META_PER_AGENT: usize = 32;

/// 谣言单跳置信度衰减因子。
const RUMOR_CONF_DECAY: f64 = 0.7;

/// 公共遗产兜底账户名（非虚口 `VOID`，保证转移守恒）。
const PUBLIC_ESTATE_ACCOUNT: &str = "world";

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
    /// 世界观四键只读视图（装配/恢复期由 `worldview::load` 解析；最小测试桩为 `None`）。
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
        // —— 入口校验（八步之前；任一命中即 Err 且未写任何文件）——
        if spec.places.is_empty() {
            return Err(Error::EmptyPlaces);
        }
        if spec.cards.is_empty() {
            return Err(Error::NoCards);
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
        // `04-世界推演.md:70`）。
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
        match Self::assemble(spec, &weather_params, &economy_params, &agents_params) {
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
        // `agents` 段随档重解析（装配期解析的派生面不进档，恢复后重建；
        // 缺段即配置不合，不兜底——与 cfg 分区自身的 fail-closed 同口径）。
        self.agents_cfg = Some(snapshot.agents().map_err(|_| Error::Config)?);
        // 空间网格随档重建并注册 `place_cells`，避免恢复后退化或让事实核查空转。
        self.space = build_space_with_places(place_count, &self.places)?;
        self.place_count = place_count;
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
        if let Ok(economy_params) = snapshot.economy() {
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
        }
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

    /// 取消句柄的克隆出口（`kernel::schema::port::Cancel` 是 `Clone`，
    /// `08-能力-底座与叙事侧.md:1432`–`:673`）。
    ///
    /// `app` 的 ctrl_c 处理器持一份、各消费方持一份（`08-能力-底座与叙事侧.md:670`–`:671`）。
    #[must_use]
    pub fn cancel_handle(&self) -> Cancel {
        self.cancel.clone()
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
        self.store
            .checkpoint_mut()
            .save(&aggregate, round_no)
            .map(|_| ())
            .map_err(|err| match err {
                kernel::store::Error::Fs(_) => Error::Io,
                _ => Error::Config,
            })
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

    /// 最近一回合的轻量涌现计数。
    #[must_use]
    pub fn last_turn_metrics(&self) -> &TurnMetrics {
        &self.last_metrics
    }

    /// 取出并重置最近一回合的轻量涌现计数（避免 `moved` 等跨回合残留）。
    pub fn take_turn_metrics(&mut self) -> TurnMetrics {
        std::mem::take(&mut self.last_metrics)
    }

    /// 写入角色演化后的画像 JSON（并同步 `consistency_rules` 字符串列表若存在）。
    pub fn set_agent_persona(
        &mut self,
        name: &str,
        persona: &serde_json::Value,
    ) -> Result<(), Error> {
        if name.trim().is_empty() {
            return Err(Error::Config);
        }
        self.store
            .write_entry(&format!("agent/{name}/persona"), persona, name)
            .map_err(|_| Error::Config)?;
        if let Some(rules) = persona
            .get("consistency_rules")
            .and_then(serde_json::Value::as_array)
        {
            let encoded: Vec<serde_json::Value> = rules
                .iter()
                .filter_map(serde_json::Value::as_str)
                .map(serde_json::Value::from)
                .collect();
            self.store
                .write_entry(
                    &format!("agent/{name}/consistency_rules"),
                    &serde_json::Value::Array(encoded),
                    name,
                )
                .map_err(|_| Error::Config)?;
        }
        Ok(())
    }

    /// 读取角色当前画像 JSON（未写入时 `None`）。
    pub fn agent_persona(&mut self, name: &str) -> Option<serde_json::Value> {
        self.store
            .state_mut()
            .read(&format!("agent/{name}/persona"))
            .map(|entry| entry.value.clone())
    }

    /// 持久化跨回合 `BdiSnapshot` JSON（`agent/<actor>/bdi`）。
    pub fn set_agent_bdi_json(
        &mut self,
        actor: &str,
        bdi: &serde_json::Value,
    ) -> Result<(), Error> {
        if actor.trim().is_empty() {
            return Err(Error::Config);
        }
        self.store
            .write_entry(&format!("agent/{actor}/bdi"), bdi, actor)
            .map(|_| ())
            .map_err(|_| Error::Config)
    }

    /// 读取角色持久化的 `BdiSnapshot` JSON（缺键返回 `None`）。
    pub fn agent_bdi_json(&mut self, actor: &str) -> Option<serde_json::Value> {
        self.store
            .state_mut()
            .read(&format!("agent/{actor}/bdi"))
            .map(|entry| entry.value.clone())
    }

    // —— 具名物品 / 所有权 ——

    /// 创建具名物品并持久化到 `item/<id>`。
    pub fn create_item(
        &mut self,
        id: &str,
        name: &str,
        owner: Option<&str>,
        location: Option<&str>,
        locked: bool,
        tags: &[String],
    ) -> Result<(), Error> {
        let id = id.trim();
        let name = name.trim();
        if id.is_empty() || name.is_empty() {
            return Err(Error::Config);
        }
        let payload = serde_json::json!({
            "id": id,
            "name": name,
            "owner": owner,
            "location": location,
            "locked": locked,
            "tags": tags,
        });
        self.store
            .write_entry(&format!("item/{id}"), &payload, "engine")
            .map(|_| ())
            .map_err(|_| Error::Config)
    }

    /// 读取单件物品信息（`item/<id>`）。
    pub fn item_info(&mut self, id: &str) -> Option<serde_json::Value> {
        self.store
            .state_mut()
            .read(&format!("item/{id}"))
            .map(|entry| entry.value.clone())
    }

    /// 按前缀枚举某个角色当前持有的全部具名物品。
    pub fn items_of(&mut self, owner: &str) -> Vec<serde_json::Value> {
        self.store
            .state_mut()
            .entries_with_prefix("item/")
            .into_iter()
            .filter_map(|(_, entry)| {
                let item_owner = entry.value.get("owner").and_then(serde_json::Value::as_str);
                (item_owner == Some(owner)).then_some(entry.value)
            })
            .collect()
    }

    /// 转移具名物品所有权（若物品已上锁则拒绝）。
    pub fn transfer_item(&mut self, id: &str, to_owner: &str) -> Result<(), Error> {
        let to_owner = to_owner.trim();
        if to_owner.is_empty() {
            return Err(Error::Config);
        }
        let Some(mut item) = self.item_info(id) else {
            return Err(Error::Config);
        };
        let Some(obj) = item.as_object_mut() else {
            return Err(Error::Config);
        };
        if obj.get("locked").and_then(serde_json::Value::as_bool) == Some(true) {
            return Err(Error::Config);
        }
        obj.insert("owner".to_string(), serde_json::Value::from(to_owner));
        self.store
            .write_entry(&format!("item/{id}"), &item, "engine")
            .map(|_| ())
            .map_err(|_| Error::Config)
    }

    /// 移动具名物品至新地点（若物品已上锁或地点不在册则拒绝）。
    pub fn move_item(&mut self, id: &str, location: &str) -> Result<(), Error> {
        if self.place_cell(location).is_none() {
            return Err(Error::Config);
        }
        let Some(mut item) = self.item_info(id) else {
            return Err(Error::Config);
        };
        let Some(obj) = item.as_object_mut() else {
            return Err(Error::Config);
        };
        if obj.get("locked").and_then(serde_json::Value::as_bool) == Some(true) {
            return Err(Error::Config);
        }
        obj.insert("location".to_string(), serde_json::Value::from(location));
        self.store
            .write_entry(&format!("item/{id}"), &item, "engine")
            .map(|_| ())
            .map_err(|_| Error::Config)
    }

    /// 设置具名物品的上锁状态。
    pub fn set_item_locked(&mut self, id: &str, locked: bool) -> Result<(), Error> {
        let Some(mut item) = self.item_info(id) else {
            return Err(Error::Config);
        };
        let Some(obj) = item.as_object_mut() else {
            return Err(Error::Config);
        };
        obj.insert("locked".to_string(), serde_json::Value::Bool(locked));
        self.store
            .write_entry(&format!("item/{id}"), &item, "engine")
            .map(|_| ())
            .map_err(|_| Error::Config)
    }

    // —— 派系动态组织 & 外交立场 ——

    /// 写入派系元信息（`faction/<name>`，如 `{leader, goals, treasury, motto}`）。
    pub fn set_faction_meta(&mut self, name: &str, meta: &serde_json::Value) -> Result<(), Error> {
        let name = name.trim();
        if name.is_empty() || !meta.is_object() {
            return Err(Error::Config);
        }
        self.store
            .write_entry(&format!("faction/{name}"), meta, "engine")
            .map(|_| ())
            .map_err(|_| Error::Config)
    }

    /// 读取派系元信息（`faction/<name>`）。
    pub fn faction_info(&mut self, name: &str) -> Option<serde_json::Value> {
        self.store
            .state_mut()
            .read(&format!("faction/{name}"))
            .map(|entry| entry.value.clone())
    }

    /// 设置两派系之间的有向外交立场（钳制至 `[-1.0, 1.0]`，存 `faction_stance/<a>/<b>`）。
    pub fn set_faction_stance(&mut self, a: &str, b: &str, stance: f64) -> Result<(), Error> {
        let a = a.trim();
        let b = b.trim();
        if a.is_empty() || b.is_empty() || a == b || !stance.is_finite() {
            return Err(Error::Config);
        }
        let clamped = stance.clamp(-1.0, 1.0);
        self.store
            .write_entry(
                &format!("faction_stance/{a}/{b}"),
                &serde_json::Value::from(clamped),
                "engine",
            )
            .map(|_| ())
            .map_err(|_| Error::Config)
    }

    /// 查询两派系之间的有向外交立场（缺键或非有限数返回 `0.0`）。
    pub fn faction_stance(&mut self, a: &str, b: &str) -> f64 {
        self.store
            .state_mut()
            .read(&format!("faction_stance/{a}/{b}"))
            .and_then(|entry| entry.value.as_f64())
            .filter(|v| v.is_finite())
            .unwrap_or(0.0)
    }

    /// 角色变更阵营（写状态并落一条正式事件留痕，不静默转派）。
    pub fn change_agent_faction(&mut self, agent: &str, new_faction: &str) -> Result<i64, Error> {
        let agent = agent.trim();
        let new_faction = new_faction.trim();
        if agent.is_empty() || new_faction.is_empty() {
            return Err(Error::Config);
        }
        let old_faction = self.agent_faction(agent);
        self.store
            .write_entry(
                &format!("agent/{agent}/faction"),
                &serde_json::Value::from(new_faction),
                "engine",
            )
            .map_err(|_| Error::Config)?;
        let text = match old_faction.as_deref() {
            Some(old) if old != new_faction => {
                format!("{agent} 脱离「{old}」转投「{new_faction}」")
            }
            Some(_) => format!("{agent} 确认隶属「{new_faction}」"),
            None => format!("{agent} 加入「{new_faction}」"),
        };
        self.inject_director_event(agent, &text, &[])
    }

    // —— ToM 主观信念与秘密层 ——

    /// 记录一条主观信念（`agent/<holder>/beliefs`，上限 32 条；`secret=true` 禁止经谣言传播）。
    pub fn record_belief(
        &mut self,
        holder: &str,
        subject: &str,
        claim: &str,
        confidence: f64,
        source: &str,
        secret: bool,
    ) -> Result<(), Error> {
        let holder = holder.trim();
        let claim = claim.trim();
        if holder.is_empty() || claim.is_empty() || !confidence.is_finite() {
            return Err(Error::Config);
        }
        let conf = confidence.clamp(0.0, 1.0);
        let turn = self.clock.turn();
        let mut beliefs = self.beliefs_of(holder);
        // 同主体+同主张覆写刷新，避免重复挤占容量。
        if let Some(existing) = beliefs.iter_mut().find(|item| {
            item.get("subject").and_then(serde_json::Value::as_str) == Some(subject)
                && item.get("claim").and_then(serde_json::Value::as_str) == Some(claim)
        }) {
            *existing = serde_json::json!({
                "subject": subject,
                "claim": claim,
                "confidence": conf,
                "source": source,
                "secret": secret,
                "turn": turn,
            });
        } else {
            beliefs.push(serde_json::json!({
                "subject": subject,
                "claim": claim,
                "confidence": conf,
                "source": source,
                "secret": secret,
                "turn": turn,
            }));
        }
        if beliefs.len() > MAX_BELIEFS_PER_AGENT {
            beliefs.sort_by(|a, b| {
                let ca = a
                    .get("confidence")
                    .and_then(serde_json::Value::as_f64)
                    .unwrap_or(0.0);
                let cb = b
                    .get("confidence")
                    .and_then(serde_json::Value::as_f64)
                    .unwrap_or(0.0);
                cb.total_cmp(&ca).then_with(|| {
                    let ta = a
                        .get("turn")
                        .and_then(serde_json::Value::as_i64)
                        .unwrap_or(0);
                    let tb = b
                        .get("turn")
                        .and_then(serde_json::Value::as_i64)
                        .unwrap_or(0);
                    tb.cmp(&ta)
                })
            });
            beliefs.truncate(MAX_BELIEFS_PER_AGENT);
        }
        self.store
            .write_entry(
                &format!("agent/{holder}/beliefs"),
                &serde_json::Value::Array(beliefs),
                "engine",
            )
            .map(|_| ())
            .map_err(|_| Error::Config)
    }

    /// 读取角色当前主观信念列表（`agent/<holder>/beliefs`）。
    pub fn beliefs_of(&mut self, holder: &str) -> Vec<serde_json::Value> {
        self.store
            .state_mut()
            .read(&format!("agent/{holder}/beliefs"))
            .and_then(|entry| entry.value.as_array().cloned())
            .unwrap_or_default()
    }

    /// 读取角色当前收到的结构化谣言元数据（`agent/<name>/rumor_meta`）。
    pub fn rumor_meta_of(&mut self, name: &str) -> Vec<serde_json::Value> {
        self.store
            .state_mut()
            .read(&format!("agent/{name}/rumor_meta"))
            .and_then(|entry| entry.value.as_array().cloned())
            .unwrap_or_default()
    }

    /// 通过正式 `eventlog` + `atomlog` 写口注入一条导演级/世界级事件，并同步目击记忆与反应队列。
    pub fn inject_director_event(
        &mut self,
        actor: &str,
        text: &str,
        others: &[String],
    ) -> Result<i64, Error> {
        let text = text.trim();
        if text.is_empty() {
            return Err(Error::Config);
        }
        let actor_clean = actor.trim();
        let mut who: Vec<String> = Vec::new();
        if !actor_clean.is_empty() {
            who.push(actor_clean.to_string());
        }
        for other in others {
            let trimmed = other.trim();
            if !trimmed.is_empty() && !who.iter().any(|w| w == trimmed) {
                who.push(trimmed.to_string());
            }
        }
        if who.is_empty() {
            who.push(PUBLIC_ESTATE_ACCOUNT.to_string());
        }
        let when = When {
            turn: self.clock.turn(),
            hour: self.clock.hour(),
            tick: 0,
            day: Some(self.clock.day()),
        };
        let where_ = if actor_clean.is_empty() {
            String::new()
        } else {
            self.agent_location(actor_clean).unwrap_or_default()
        };
        let event = kernel::schema::model::Event {
            eid: 0,
            kind: kernel::schema::consts::Axis::Act.as_str().to_string(),
            who: who.clone(),
            when: when.clone(),
            r#where: where_.clone(),
            text: text.to_string(),
            cause_eid: None,
            successors: Vec::new(),
            dependencies: Vec::new(),
            is_major: Some(true),
            death: Some(false),
        };
        let eid = self
            .store
            .events_mut()
            .append(&event)
            .map_err(|_| Error::Config)?;
        let atom = kernel::schema::model::Atom {
            aid: 0,
            kind: kernel::schema::consts::Type::Event.as_str().to_string(),
            who: if actor_clean.is_empty() {
                PUBLIC_ESTATE_ACCOUNT.to_string()
            } else {
                actor_clean.to_string()
            },
            when,
            r#where: where_,
            content: text.to_string(),
            prev: None,
            evidence: Vec::new(),
            tags: vec!["director".to_string()],
        };
        let aid = self.store.append_atom(&atom).map_err(|_| Error::Config)?;
        let aid_i64 = i64::try_from(aid).map_err(|_| Error::Config)?;
        self.store
            .write_entry(
                &format!("event/{eid}/aid"),
                &serde_json::Value::from(aid_i64),
                "engine",
            )
            .map_err(|_| Error::Config)?;
        self.last_metrics.major_event = true;
        for name in &who {
            if name == PUBLIC_ESTATE_ACCOUNT {
                continue;
            }
            let seen_key = format!("agent/{name}/seen_eids");
            let mut seen = self.read_eid_list(&seen_key);
            if !seen.contains(&eid) {
                seen.push(eid);
                if seen.len() > 64 {
                    let drop_n = seen.len().saturating_sub(64);
                    seen.drain(0..drop_n);
                }
                let encoded: Vec<serde_json::Value> =
                    seen.into_iter().map(serde_json::Value::from).collect();
                if self
                    .store
                    .write_entry(&seen_key, &serde_json::Value::Array(encoded), "engine")
                    .is_err()
                {
                    self.record_degrade(
                        kernel::schema::port::Kind::StoreCorruptRow,
                        &format!("director seen_eids write failed ({name})"),
                    );
                }
            }
            if name != actor_clean && self.agent_alive(name) {
                self.enqueue_reaction(name, eid);
            }
        }
        Ok(eid)
    }

    /// 读取角色当前天气/沙尘暴露剂量（缺键或非有限数按 `0.0`）。
    pub fn agent_exposure_dose(&mut self, name: &str) -> f64 {
        self.store
            .state_mut()
            .read(&format!("agent/{name}/exposure_dose"))
            .and_then(|entry| entry.value.as_f64())
            .filter(|v| v.is_finite() && *v >= 0.0)
            .unwrap_or(0.0)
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
        let clock = Clock::new(None, START_TURN).map_err(|_| Error::Config)?;
        let mut store = build_components(run_dir)?;
        let space = build_space_with_places(1, &[])?;
        let weather =
            Weather::from_config(&space, &minimal_weather_cfg(), 0.0).map_err(|_| Error::Config)?;
        let economy = Economy::new(minimal_economy());
        let mut sink = Ledger::new();
        bind_ledger(&mut sink, run_dir)?;
        let places = read_places_from_store(&mut store);
        let worldview = load_worldview_from_run_dir(run_dir, &mut sink);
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
        })
    }

    /// 八步装配序的落点（`World::new` 的第二步；失败即整体失败）。
    fn assemble(
        spec: &Spec<'_>,
        weather_params: &crate::mech::config::Weather,
        economy_params: &crate::mech::config::Economy,
        agents_params: &crate::mech::config::Agents,
    ) -> Result<World, Error> {
        let mut steps: Vec<&'static str> = Vec::with_capacity(8);

        // ① 权威钟。
        let clock = Clock::new(None, START_TURN).map_err(|_| Error::Config)?;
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
        let worldview = worldview::load(spec.af_world_path, &mut sink).ok();
        let mut weather_params = weather_params.clone();
        if let Some(view) = worldview.as_ref()
            && let Ok(ov) = obsface::climate_override(view, &mut sink)
            && let Some(&dose_rate) = ov.values.get("dose_rate")
        {
            weather_params.dose_rate = dose_rate;
        }

        // ⑤ 几何与天气（同步注册 `place_cells`，激活 `consistency::places_of` 事实核查）。
        let space = build_space_with_places(spec.places.len(), spec.places)?;
        let weather = Weather::from_config(&space, &weather_params, weather_phase0(seed))
            .map_err(|_| Error::Config)?;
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
        Ok(World {
            clock,
            rng,
            store,
            cfg: spec.cfg.clone(),
            sink,
            space,
            place_count: spec.places.len().max(1),
            places: spec.places.to_vec(),
            light_obs: spec.light_obs.unwrap_or(&[]).to_vec(),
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
        })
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

    /// 角色声誉（状态仓 `agent/<名>/reputation`）：缺键或非有限数按 `0.0` 处理。
    pub fn agent_reputation(&mut self, name: &str) -> f64 {
        self.store
            .state_mut()
            .read(&format!("agent/{name}/reputation"))
            .and_then(|entry| entry.value.as_f64())
            .filter(|value| value.is_finite())
            .unwrap_or(0.0)
    }

    /// 角色间信任度（状态仓 `rel/<from>/<to>/trust`）：缺键或非有限数按 `0.0` 处理。
    pub fn agent_trust(&mut self, from: &str, to: &str) -> f64 {
        self.store
            .state_mut()
            .read(&format!("rel/{from}/{to}/trust"))
            .and_then(|entry| entry.value.as_f64())
            .filter(|value| value.is_finite())
            .unwrap_or(0.0)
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

    /// 角色阵营（状态仓 `agent/<名>/faction`；缺键或空串即 `None`）。
    pub fn agent_faction(&mut self, name: &str) -> Option<String> {
        self.store
            .state_mut()
            .read(&format!("agent/{name}/faction"))
            .and_then(|entry| entry.value.as_str().map(str::to_string))
            .filter(|f| !f.trim().is_empty())
    }

    /// 设置角色阵营（写穿状态仓 `agent/<名>/faction`）。
    pub fn set_agent_faction(&mut self, name: &str, faction: &str) {
        let trimmed = faction.trim();
        if trimmed.is_empty() {
            return;
        }
        if self
            .store
            .write_entry(
                &format!("agent/{name}/faction"),
                &serde_json::Value::from(trimmed),
                "engine",
            )
            .is_err()
        {
            self.record_degrade(
                kernel::schema::port::Kind::StoreCorruptRow,
                &format!("faction write failed ({name})"),
            );
        }
    }

    /// 记录一条债务（写穿状态仓 `agent/<债务人>/debts`，含到期回合 `due_turn` 与 `status`）。
    pub fn record_debt(&mut self, debtor: &str, creditor: &str, good: &str, qty: i64) {
        if qty <= 0 || debtor.trim().is_empty() || creditor.trim().is_empty() {
            return;
        }
        let turn = self.clock.turn();
        let mut debts = self.agent_debts(debtor);
        debts.push(serde_json::json!({
            "creditor": creditor,
            "good": good,
            "qty": qty,
            "turn": turn,
            "due_turn": turn.saturating_add(DEFAULT_DEBT_TERM_TURNS),
            "status": "open",
        }));
        if self
            .store
            .write_entry(
                &format!("agent/{debtor}/debts"),
                &serde_json::Value::Array(debts),
                "engine",
            )
            .is_err()
        {
            self.record_degrade(
                kernel::schema::port::Kind::StoreCorruptRow,
                &format!("debt write failed ({debtor} -> {creditor})"),
            );
        } else {
            self.last_metrics.debts_added = self.last_metrics.debts_added.saturating_add(1);
        }
    }

    /// 读取角色当前债务列表（`agent/<名>/debts`）。
    pub fn agent_debts(&mut self, name: &str) -> Vec<serde_json::Value> {
        self.store
            .state_mut()
            .read(&format!("agent/{name}/debts"))
            .and_then(|entry| entry.value.as_array().cloned())
            .unwrap_or_default()
    }

    /// 谣言 / 耳闻多跳信息传播：发言者把亲眼目击过的最近 `seen_eids` 或已耳闻 `heard_eids`（最多 `limit` 条）
    /// 转述给同场听众（写入 `heard_eids` ≤64、`whispers` ≤32 与结构化 `rumor_meta` ≤32）。
    /// 每跳置信度乘以 `0.7`；匹配发言者 `secret=true` 主观信念的内容将被拦截不外传。
    pub fn propagate_rumor(&mut self, speaker: &str, listeners: &[String], limit: usize) -> usize {
        if limit == 0 || listeners.is_empty() {
            return 0;
        }
        let secret_claims: Vec<String> = self
            .beliefs_of(speaker)
            .into_iter()
            .filter(|b| b.get("secret").and_then(serde_json::Value::as_bool) == Some(true))
            .filter_map(|b| {
                b.get("claim")
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_string)
            })
            .filter(|c| !c.is_empty())
            .collect();
        let speaker_seen = self.read_eid_list(&format!("agent/{speaker}/seen_eids"));
        let speaker_heard = self.read_eid_list(&format!("agent/{speaker}/heard_eids"));
        let speaker_seen_set: std::collections::BTreeSet<i64> =
            speaker_seen.iter().copied().collect();
        let speaker_meta_by_eid: std::collections::BTreeMap<i64, (u32, f64)> = self
            .rumor_meta_of(speaker)
            .into_iter()
            .filter_map(|m| {
                let eid = m.get("eid").and_then(serde_json::Value::as_i64)?;
                let hops = m
                    .get("hops")
                    .and_then(serde_json::Value::as_u64)
                    .and_then(|v| u32::try_from(v).ok())
                    .unwrap_or(1);
                let conf = m
                    .get("conf")
                    .and_then(serde_json::Value::as_f64)
                    .filter(|v| v.is_finite())
                    .unwrap_or(RUMOR_CONF_DECAY);
                Some((eid, (hops, conf)))
            })
            .collect();
        let mut share_ids: Vec<i64> = speaker_seen.into_iter().rev().take(limit).collect();
        if share_ids.len() < limit {
            for eid in speaker_heard.into_iter().rev() {
                if !share_ids.contains(&eid) {
                    share_ids.push(eid);
                }
                if share_ids.len() >= limit {
                    break;
                }
            }
        }
        if share_ids.is_empty() {
            return 0;
        }
        let wanted: std::collections::BTreeSet<i64> = share_ids.iter().copied().collect();
        let mut text_by_eid: std::collections::BTreeMap<i64, String> =
            std::collections::BTreeMap::new();
        for ev in self.store.events_mut().events_by_eids(&wanted) {
            if secret_claims.iter().any(|secret| ev.text.contains(secret)) {
                continue;
            }
            text_by_eid.insert(ev.eid, ev.text);
        }
        let mut propagated = 0usize;
        for listener in listeners {
            if listener == speaker || !self.agent_alive(listener) {
                continue;
            }
            let heard_key = format!("agent/{listener}/heard_eids");
            let mut heard = self.read_eid_list(&heard_key);
            let seen = self.read_eid_list(&format!("agent/{listener}/seen_eids"));
            let whispers_key = format!("agent/{listener}/whispers");
            let mut whispers = self.read_string_list(&whispers_key);
            let meta_key = format!("agent/{listener}/rumor_meta");
            let mut rumor_meta = self.rumor_meta_of(listener);
            let mut changed = false;
            for eid in &share_ids {
                if seen.contains(eid) || heard.contains(eid) {
                    continue;
                }
                let Some(ev_text) = text_by_eid.get(eid) else {
                    continue;
                };
                let (hops, conf) = if speaker_seen_set.contains(eid) {
                    (1_u32, RUMOR_CONF_DECAY)
                } else if let Some(&(prev_hops, prev_conf)) = speaker_meta_by_eid.get(eid) {
                    (
                        prev_hops.saturating_add(1),
                        (prev_conf * RUMOR_CONF_DECAY).clamp(0.05, 1.0),
                    )
                } else {
                    (
                        2_u32,
                        (RUMOR_CONF_DECAY * RUMOR_CONF_DECAY).clamp(0.05, 1.0),
                    )
                };
                heard.push(*eid);
                if heard.len() > 64 {
                    let drop_n = heard.len().saturating_sub(64);
                    heard.drain(0..drop_n);
                }
                let whisper_text = if hops > 1 {
                    format!("{speaker} 转述（{hops}跳）: {ev_text}")
                } else {
                    format!("{speaker} 转述：{ev_text}")
                };
                whispers.push(whisper_text);
                if whispers.len() > 32 {
                    let drop_n = whispers.len().saturating_sub(32);
                    whispers.drain(0..drop_n);
                }
                rumor_meta.push(serde_json::json!({
                    "eid": eid,
                    "text": ev_text,
                    "hops": hops,
                    "conf": conf,
                    "from": speaker,
                }));
                if rumor_meta.len() > MAX_RUMOR_META_PER_AGENT {
                    let drop_n = rumor_meta.len().saturating_sub(MAX_RUMOR_META_PER_AGENT);
                    rumor_meta.drain(0..drop_n);
                }
                changed = true;
                propagated = propagated.saturating_add(1);
            }
            if changed {
                let encoded_ids: Vec<serde_json::Value> =
                    heard.into_iter().map(serde_json::Value::from).collect();
                if self
                    .store
                    .write_entry(&heard_key, &serde_json::Value::Array(encoded_ids), "engine")
                    .is_err()
                {
                    self.record_degrade(
                        kernel::schema::port::Kind::StoreCorruptRow,
                        &format!("heard_eids write failed ({listener})"),
                    );
                }
                let encoded_w: Vec<serde_json::Value> =
                    whispers.into_iter().map(serde_json::Value::from).collect();
                if self
                    .store
                    .write_entry(
                        &whispers_key,
                        &serde_json::Value::Array(encoded_w),
                        "engine",
                    )
                    .is_err()
                {
                    self.record_degrade(
                        kernel::schema::port::Kind::StoreCorruptRow,
                        &format!("whispers write failed ({listener})"),
                    );
                }
                if self
                    .store
                    .write_entry(&meta_key, &serde_json::Value::Array(rumor_meta), "engine")
                    .is_err()
                {
                    self.record_degrade(
                        kernel::schema::port::Kind::StoreCorruptRow,
                        &format!("rumor_meta write failed ({listener})"),
                    );
                }
            }
        }
        propagated
    }

    fn read_eid_list(&mut self, key: &str) -> Vec<i64> {
        self.store
            .state_mut()
            .read(key)
            .and_then(|entry| entry.value.as_array().cloned())
            .map(|items| items.iter().filter_map(serde_json::Value::as_i64).collect())
            .unwrap_or_default()
    }

    fn read_string_list(&mut self, key: &str) -> Vec<String> {
        self.store
            .state_mut()
            .read(key)
            .and_then(|entry| entry.value.as_array().cloned())
            .map(|items| {
                items
                    .iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// 根据本回合判定结果更新行动者声誉及在场/目击者**对行动者的信任度**
    /// （`rel/{other}/{actor}/trust`，含同/异阵营修正，钳制至 `[-1.0, 1.0]`）。
    pub(crate) fn update_reputation_and_social(
        &mut self,
        actor: &str,
        targets: &[String],
        verdict_ok: bool,
        superego_violation: bool,
    ) {
        let rep_delta = if superego_violation {
            -0.15
        } else if verdict_ok {
            0.05
        } else {
            -0.05
        };
        let next_rep = (self.agent_reputation(actor) + rep_delta).clamp(-1.0, 1.0);
        if self
            .store
            .write_entry(
                &format!("agent/{actor}/reputation"),
                &serde_json::Value::from(next_rep),
                "engine",
            )
            .is_err()
        {
            self.record_degrade(
                kernel::schema::port::Kind::StoreCorruptRow,
                &format!("reputation write failed ({actor})"),
            );
        }
        let base_trust_delta = if superego_violation {
            -0.20
        } else if verdict_ok {
            0.05
        } else {
            0.0
        };
        let actor_faction = self.agent_faction(actor);
        for other in targets {
            if other == actor {
                continue;
            }
            let other_faction = self.agent_faction(other);
            let faction_bonus = match (actor_faction.as_deref(), other_faction.as_deref()) {
                (Some(a), Some(b)) if a == b => 0.03,
                (Some(_), Some(_)) => -0.02,
                _ => 0.0,
            };
            let delta = base_trust_delta + faction_bonus;
            if delta == 0.0 {
                continue;
            }
            let next_trust = (self.agent_trust(other, actor) + delta).clamp(-1.0, 1.0);
            if self
                .store
                .write_entry(
                    &format!("rel/{other}/{actor}/trust"),
                    &serde_json::Value::from(next_trust),
                    "engine",
                )
                .is_err()
            {
                self.record_degrade(
                    kernel::schema::port::Kind::StoreCorruptRow,
                    &format!("trust edge write failed ({other} -> {actor})"),
                );
            }
        }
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
            let max_len = self.places.len().saturating_mul(2).max(2);
            match self.space.path(&from, &to, max_len) {
                Ok(Some(path)) => path.len().saturating_sub(1),
                _ => return Err(Error::Config),
            }
        } else {
            0
        };
        crate::mech::agents::place_agent(&mut self.store, name, dest).map_err(|_| Error::Config)?;
        write_agent_cell(&mut self.store, name, to)?;
        self.last_metrics.moved = true;
        Ok(steps)
    }

    /// 调度一条未来定时事件（按当前世界日序 `self.clock.day()` 走 `Queue::schedule_at`）。
    pub fn schedule_event(&mut self, evt_time: f64, eid: i64) -> Result<(), Error> {
        self.schedule_event_at(self.clock.day(), evt_time, eid)
    }

    /// 按绝对世界时刻 `(day, hour)` 调度未来定时事件（跨午夜安全，随检查点持久化）。
    pub fn schedule_event_at(&mut self, day: u32, hour: f64, eid: i64) -> Result<(), Error> {
        self.event_queue
            .schedule_at(day, hour, eid)
            .map_err(|_| Error::Config)?;
        if !self.scheduled_events.iter().any(|&(_, id)| id == eid) {
            self.scheduled_events.push((hour, eid));
        }
        Ok(())
    }

    /// 将一名存活目击者压入 `Reaction` 反应队列（持久化至 `schedule/reactions` 并去重）。
    pub fn enqueue_reaction(&mut self, actor: &str, cause_eid: i64) {
        if !self.agent_alive(actor) {
            return;
        }
        let mut items = self.read_reactions();
        if items.iter().any(|(a, c)| a == actor && *c == cause_eid) {
            return;
        }
        items.push((actor.to_string(), cause_eid));
        self.write_reactions(&items);
    }

    /// 按调度优先级返回下一回合 `(actor, class, cause_eid)`：
    /// ① `Reaction` 反应队列（连续抢占受 `MAX_CONSECUTIVE_REACTIONS` 限制，防乒乓饿死）
    /// → ② 定时 `event_queue`（保留其余到期项）→ ③ `RingOrder` 存活轮转。
    pub fn next_scheduled_turn(&mut self) -> Option<(String, Class, Option<i64>)> {
        if self.consecutive_reactions < MAX_CONSECUTIVE_REACTIONS {
            let mut reactions = self.read_reactions();
            let mut dirty = false;
            let mut picked: Option<(String, i64)> = None;
            while !reactions.is_empty() {
                let (actor, cause_eid) = reactions.remove(0);
                dirty = true;
                if self.agent_alive(&actor) {
                    picked = Some((actor, cause_eid));
                    break;
                }
            }
            if dirty {
                self.write_reactions(&reactions);
            }
            if let Some((actor, cause_eid)) = picked {
                self.consecutive_reactions = self.consecutive_reactions.saturating_add(1);
                return Some((actor, Class::Reaction, Some(cause_eid)));
            }
        }
        // 已达到连续反应上限或无可用反应：让出调度片给定时事件/常规轮转，重置连发计数。
        self.consecutive_reactions = 0;
        if let Some(hour) = self.clock.hour() {
            let day = self.clock.day();
            let before_items = self.event_queue.snapshot();
            let due = self.event_queue.pop_due_at(day, hour);
            if let Some(&eid) = due.first() {
                if let Some(actor) = self.ring.next().ok().map(str::to_string)
                    && self.agent_alive(&actor)
                {
                    // 将其余到期事件按原 `(day, hour)` 压回队列，避免静默丢失。
                    for &rest in due.iter().skip(1) {
                        if let Some(item) = before_items.iter().find(|it| it.eid == rest) {
                            let _ = self.event_queue.schedule_at(item.day, item.hour, rest);
                        } else {
                            let _ = self.event_queue.schedule_at(day, hour, rest);
                        }
                    }
                    self.scheduled_events = self
                        .event_queue
                        .snapshot()
                        .into_iter()
                        .map(|it| (it.hour, it.eid))
                        .collect();
                    return Some((actor, Class::Director, Some(eid)));
                }
                // 无可用存活行动者：全部到期事件按原 `(day, hour)` 保留在队列中。
                for &id in &due {
                    if let Some(item) = before_items.iter().find(|it| it.eid == id) {
                        let _ = self.event_queue.schedule_at(item.day, item.hour, id);
                    } else {
                        let _ = self.event_queue.schedule_at(day, hour, id);
                    }
                }
                self.scheduled_events = self
                    .event_queue
                    .snapshot()
                    .into_iter()
                    .map(|it| (it.hour, it.eid))
                    .collect();
            }
        }
        let total = self.ring.actors().len();
        for _ in 0..total {
            let Ok(candidate) = self.ring.next().map(str::to_string) else {
                break;
            };
            if self.agent_alive(&candidate) {
                return Some((candidate, Class::Regular, None));
            }
        }
        None
    }

    /// 检索角色私有记忆结构化记录（亲历优先，耳闻补位；供 `mind::sim::memory::rank_memories` 使用）。
    pub fn recall_agent_memory_records(
        &mut self,
        actor: &str,
        max_items: usize,
    ) -> Vec<MemoryRecord> {
        if max_items == 0 {
            return Vec::new();
        }
        let seen_ids = self.read_eid_list(&format!("agent/{actor}/seen_eids"));
        let heard_ids = self.read_eid_list(&format!("agent/{actor}/heard_eids"));
        if seen_ids.is_empty() && heard_ids.is_empty() {
            return Vec::new();
        }
        let mut selected: Vec<(i64, &'static str)> = Vec::with_capacity(max_items);
        let mut seen_picked: std::collections::BTreeSet<i64> = std::collections::BTreeSet::new();
        for eid in seen_ids.into_iter().rev() {
            if seen_picked.insert(eid) {
                selected.push((eid, "seen"));
                if selected.len() >= max_items {
                    break;
                }
            }
        }
        if selected.len() < max_items {
            let mut heard_picked: std::collections::BTreeSet<i64> =
                std::collections::BTreeSet::new();
            for eid in heard_ids.into_iter().rev() {
                if !seen_picked.contains(&eid) && heard_picked.insert(eid) {
                    selected.push((eid, "heard"));
                    if selected.len() >= max_items {
                        break;
                    }
                }
            }
        }
        let wanted: std::collections::BTreeSet<i64> =
            selected.iter().map(|&(eid, _)| eid).collect();
        let mut ev_by_eid: std::collections::BTreeMap<i64, kernel::schema::model::Event> =
            std::collections::BTreeMap::new();
        for ev in self.store.events_mut().events_by_eids(&wanted) {
            ev_by_eid.insert(ev.eid, ev);
        }
        let mut out = Vec::with_capacity(selected.len());
        for (eid, source) in selected {
            if let Some(ev) = ev_by_eid.remove(&eid) {
                out.push(MemoryRecord {
                    eid: ev.eid,
                    text: ev.text,
                    turn: ev.when.turn,
                    is_major: ev.is_major.unwrap_or(false),
                    source: source.to_string(),
                    actors: ev.who,
                    location: (!ev.r#where.is_empty()).then_some(ev.r#where),
                });
            }
        }
        out
    }

    /// 基于 `agent/<名>/seen_eids`（亲历优先，按最近倒序）与 `agent/<名>/heard_eids`（耳闻补位）检索角色私有记忆摘要。
    pub fn recall_agent_memory(&mut self, name: &str, limit: usize) -> Vec<String> {
        if limit == 0 {
            return Vec::new();
        }
        let seen_ids = self.read_eid_list(&format!("agent/{name}/seen_eids"));
        let heard_ids = self.read_eid_list(&format!("agent/{name}/heard_eids"));
        if seen_ids.is_empty() && heard_ids.is_empty() {
            return Vec::new();
        }
        // 先选定精确的 `limit` 个目标 eid（亲历优先，最近优先；剩余名额由耳闻补位）。
        let mut selected: Vec<(i64, bool)> = Vec::with_capacity(limit);
        let mut seen_picked: std::collections::BTreeSet<i64> = std::collections::BTreeSet::new();
        for eid in seen_ids.into_iter().rev() {
            if seen_picked.insert(eid) {
                selected.push((eid, false));
                if selected.len() >= limit {
                    break;
                }
            }
        }
        if selected.len() < limit {
            let mut heard_picked: std::collections::BTreeSet<i64> =
                std::collections::BTreeSet::new();
            for eid in heard_ids.into_iter().rev() {
                if !seen_picked.contains(&eid) && heard_picked.insert(eid) {
                    selected.push((eid, true));
                    if selected.len() >= limit {
                        break;
                    }
                }
            }
        }
        let wanted: std::collections::BTreeSet<i64> =
            selected.iter().map(|&(eid, _)| eid).collect();
        let mut text_by_eid: std::collections::BTreeMap<i64, String> =
            std::collections::BTreeMap::new();
        for ev in self.store.events_mut().events_by_eids(&wanted) {
            text_by_eid.insert(ev.eid, ev.text);
        }
        let mut out = Vec::with_capacity(selected.len());
        for (eid, is_heard) in selected {
            if let Some(text) = text_by_eid.remove(&eid) {
                if is_heard {
                    out.push(format!("[耳闻] {text}"));
                } else {
                    out.push(text);
                }
            }
        }
        out
    }

    /// 读取持久化反应队列 `schedule/reactions`。
    fn read_reactions(&mut self) -> Vec<(String, i64)> {
        let Some(entry) = self.store.state_mut().read("schedule/reactions") else {
            return Vec::new();
        };
        let Some(items) = entry.value.as_array() else {
            return Vec::new();
        };
        items
            .iter()
            .filter_map(|item| {
                let actor = item.get("actor").and_then(serde_json::Value::as_str)?;
                let cause = item.get("cause_eid").and_then(serde_json::Value::as_i64)?;
                Some((actor.to_string(), cause))
            })
            .collect()
    }

    /// 写回持久化反应队列 `schedule/reactions`。
    fn write_reactions(&mut self, items: &[(String, i64)]) {
        let encoded: Vec<serde_json::Value> = items
            .iter()
            .map(|(actor, cause)| serde_json::json!({ "actor": actor, "cause_eid": cause }))
            .collect();
        if self
            .store
            .write_entry(
                "schedule/reactions",
                &serde_json::Value::Array(encoded),
                "engine",
            )
            .is_err()
        {
            self.record_degrade(
                kernel::schema::port::Kind::StoreCorruptRow,
                "reactions queue write failed",
            );
        }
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

    /// 收集当前全部在册存活角色的网格落点（供 `sight::witnesses_of` 使用）。
    fn occupants_by_cell(
        &mut self,
    ) -> std::collections::BTreeMap<String, kernel::engine::space::Cell> {
        let mut out = std::collections::BTreeMap::new();
        for name in self.agent_registry() {
            if !self.agent_alive(&name) {
                continue;
            }
            if let Some(loc) = self.agent_location(&name)
                && let Some(cell) = self.place_cell(&loc)
            {
                out.insert(name, cell);
            }
        }
        out
    }

    /// 计算并持久化本事件的在场目击者（`sight::light_field` + `sight::witnesses_of`），
    /// 并同步追加进各目击者的 `agent/<名>/seen_eids`（最多保留最近 64 条，作为私有记忆底座）。
    pub(crate) fn record_witnesses(
        &mut self,
        eid: i64,
        actor: &str,
        location: &str,
        ambient_light: Option<f64>,
    ) -> Vec<String> {
        if location.is_empty() {
            return Vec::new();
        }
        let Some(at) = self.place_cell(location) else {
            return Vec::new();
        };
        let occupants = self.occupants_by_cell();
        if occupants.is_empty() {
            return Vec::new();
        }
        let params = default_sight_params();
        let field = sight::light_field(&self.space, &params, ambient_light);
        let Ok(result) = sight::witnesses_of(&self.space, &at, &occupants, Some(&field), None)
        else {
            return Vec::new();
        };
        // 按当前天气强度折减跨格有效视距（沙尘暴压低跨格目击距离，不改 `Space` 约束）。
        let weather_level = self.weather.level().clamp(0.0, 1.0);
        let eff_f = (f64::from(params.sight_range)
            * (1.0 - params.sight_dust_damp * weather_level))
            .round()
            .max(1.0);
        let effective_range = eff_f.to_string().parse::<i64>().unwrap_or(1).max(1);
        let mut witnesses: Vec<String> = result
            .observers
            .into_iter()
            .filter(|name| {
                if name == actor {
                    return false;
                }
                if weather_level <= kernel::schema::tuning::STORM_ON {
                    return true;
                }
                let Some(cell) = occupants.get(name) else {
                    return false;
                };
                let dist = (i64::from(cell.0) - i64::from(at.0)).abs()
                    + (i64::from(cell.1) - i64::from(at.1)).abs()
                    + (i64::from(cell.2) - i64::from(at.2)).abs();
                dist <= effective_range && !(weather_level >= 0.9 && dist > 1)
            })
            .chain(result.subjects.into_iter().filter(|name| name != actor))
            .collect();
        // 同格在场角色在非全黑环境下也是直接目击者（`sight::witnesses_of` 仅把跨格可见者计入 observers）。
        if ambient_light.unwrap_or(1.0) > kernel::schema::consts::DARK_LIGHT {
            for (name, cell) in &occupants {
                if name != actor && *cell == at {
                    witnesses.push(name.clone());
                }
            }
        }
        witnesses.sort();
        witnesses.dedup();
        if witnesses.is_empty() {
            return witnesses;
        }
        let values: Vec<serde_json::Value> = witnesses
            .iter()
            .map(|name| serde_json::Value::from(name.as_str()))
            .collect();
        if self
            .store
            .write_entry(
                &format!("event/{eid}/witnesses"),
                &serde_json::Value::Array(values),
                "engine",
            )
            .is_err()
        {
            self.record_degrade(
                kernel::schema::port::Kind::StoreCorruptRow,
                &format!("witnesses write failed (eid={eid})"),
            );
            return Vec::new();
        }
        for name in &witnesses {
            let key = format!("agent/{name}/seen_eids");
            let mut seen = self.read_eid_list(&key);
            if !seen.contains(&eid) {
                seen.push(eid);
                if seen.len() > 64 {
                    let drop_n = seen.len().saturating_sub(64);
                    seen.drain(0..drop_n);
                }
                let encoded: Vec<serde_json::Value> =
                    seen.into_iter().map(serde_json::Value::from).collect();
                if self
                    .store
                    .write_entry(&key, &serde_json::Value::Array(encoded), "engine")
                    .is_err()
                {
                    self.record_degrade(
                        kernel::schema::port::Kind::StoreCorruptRow,
                        &format!("seen_eids write failed ({name})"),
                    );
                }
            }
        }
        witnesses
    }

    /// 建档期开局资产注入（经 `crate::mech::economy::Deps::transact("import", ...)` 合法入账）。
    pub fn credit_opening_assets(
        &mut self,
        who: &str,
        money: i64,
        food: i64,
        material: i64,
    ) -> Result<(), Error> {
        let when = When {
            turn: self.clock.turn(),
            hour: self.clock.hour(),
            tick: 0,
            day: Some(self.clock.day()),
        };
        let mut deps = EconomyDeps {
            sink: &mut self.sink,
            store: &mut self.store,
            economy: &mut self.economy,
            space: Some(&self.space),
            worldview: self.worldview.as_ref(),
        };
        for (good, qty) in [
            (crate::mech::economy::MONEY, money),
            (crate::mech::economy::FOOD, food),
            (crate::mech::economy::MATERIAL, material),
        ] {
            if qty > 0 {
                deps.transact("import", "", who, good, qty, &when)
                    .map_err(|_| Error::Config)?;
            }
        }
        Ok(())
    }

    /// 检查并在生理/安全双枯竭（`libido_supply <= 0 && safety <= 0`）时落地死亡转移：
    /// 写 `agent/<名>/alive = false`、清算死者正余额遗产（先还债再转同阵营存活继承人或公共账户 `"world"`，
    /// 全程经 `Mode::Repay` / `Mode::Transfer` 保证守恒 0 差额）、并追加 `Axis::Death` 事件。
    pub(crate) fn check_and_apply_death(
        &mut self,
        name: &str,
        when: &When,
        where_: &str,
    ) -> Result<bool, Error> {
        if !self.agent_alive(name) {
            return Ok(false);
        }
        let libido = self
            .store
            .state_mut()
            .read(&format!("agent/{name}/libido_supply"))
            .and_then(|entry| entry.value.as_f64());
        let safety = self
            .store
            .state_mut()
            .read(&format!("agent/{name}/safety"))
            .and_then(|entry| entry.value.as_f64());
        let (Some(libido), Some(safety)) = (libido, safety) else {
            return Ok(false);
        };
        if !libido.is_finite() || !safety.is_finite() || libido > 0.0 || safety > 0.0 {
            return Ok(false);
        }
        self.store
            .write_entry(
                &format!("agent/{name}/alive"),
                &serde_json::Value::Bool(false),
                "engine",
            )
            .map_err(|_| Error::Config)?;
        if self.ring.remove_actor(name).is_err() {
            // 若角色本已不在轮转环中，保持幂等。
        }
        let estate_note = self.liquidate_estate(name, when);
        let text = if estate_note.is_empty() {
            format!("{name} 因身心枯竭倒下")
        } else {
            format!("{name} 因身心枯竭倒下（遗产：{estate_note}）")
        };
        let death_event = kernel::schema::model::Event {
            eid: 0,
            kind: kernel::schema::consts::Axis::Death.as_str().to_string(),
            who: vec![name.to_string()],
            when: when.clone(),
            r#where: where_.to_string(),
            text,
            cause_eid: None,
            successors: Vec::new(),
            dependencies: Vec::new(),
            is_major: Some(true),
            death: Some(true),
        };
        self.store
            .events_mut()
            .append(&death_event)
            .map_err(|_| Error::Config)?;
        Ok(true)
    }

    /// 死后遗产清算（严格守恒：先偿还存活债权人 `open`/`overdue` 债务，余产转同阵营存活继承人或 `"world"` 公共账户）。
    fn liquidate_estate(&mut self, deceased: &str, when: &When) -> String {
        let mut remaining: std::collections::BTreeMap<String, i64> = self
            .economy
            .balances_of(deceased)
            .into_iter()
            .filter(|(k, v)| *v > 0 && !k.starts_with("bank."))
            .collect();
        if remaining.is_empty() {
            return String::new();
        }
        let mut notes: Vec<String> = Vec::new();
        // 1. 按 (creditor, good) 汇总偿还存活债权人债务（避免同回合幂等键冲突）。
        let mut debts = self.agent_debts(deceased);
        let mut repay_plan: std::collections::BTreeMap<(String, String), i64> =
            std::collections::BTreeMap::new();
        let mut debts_changed = false;
        for item in &mut debts {
            let Some(obj) = item.as_object_mut() else {
                continue;
            };
            let status = obj
                .get("status")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("open");
            if status != "open" && status != "overdue" {
                continue;
            }
            let Some(creditor) = obj
                .get("creditor")
                .and_then(serde_json::Value::as_str)
                .map(str::to_string)
            else {
                continue;
            };
            let Some(good) = obj
                .get("good")
                .and_then(serde_json::Value::as_str)
                .map(str::to_string)
            else {
                continue;
            };
            let qty = obj
                .get("qty")
                .and_then(serde_json::Value::as_i64)
                .unwrap_or(0);
            if qty <= 0 || creditor == deceased || creditor == "bank" {
                continue;
            }
            let creditor_ok = creditor == PUBLIC_ESTATE_ACCOUNT || self.agent_alive(&creditor);
            if !creditor_ok {
                continue;
            }
            let avail = remaining.get(&good).copied().unwrap_or(0);
            if avail <= 0 {
                continue;
            }
            let pay = avail.min(qty);
            *remaining.entry(good.clone()).or_insert(0) -= pay;
            *repay_plan.entry((creditor, good)).or_insert(0) += pay;
            if pay == qty {
                obj.insert("status".to_string(), serde_json::Value::from("settled"));
            } else {
                obj.insert("qty".to_string(), serde_json::Value::from(qty - pay));
            }
            debts_changed = true;
        }
        for ((creditor, good), qty) in repay_plan {
            if qty <= 0 {
                continue;
            }
            let mut deps = EconomyDeps {
                sink: &mut self.sink,
                store: &mut self.store,
                economy: &mut self.economy,
                space: Some(&self.space),
                worldview: self.worldview.as_ref(),
            };
            if deps
                .transact("repay", deceased, &creditor, &good, qty, when)
                .is_ok()
            {
                notes.push(format!("还{creditor}{good}{qty}"));
            } else {
                *remaining.entry(good).or_insert(0) += qty;
            }
        }
        if debts_changed
            && self
                .store
                .write_entry(
                    &format!("agent/{deceased}/debts"),
                    &serde_json::Value::Array(debts),
                    "engine",
                )
                .is_err()
        {
            self.record_degrade(
                kernel::schema::port::Kind::StoreCorruptRow,
                &format!("estate debt update failed ({deceased})"),
            );
        }
        // 2. 确定剩余遗产继承人：同阵营存活角色，否则公共账户 `"world"`。
        let dead_faction = self.agent_faction(deceased);
        let mut heir = PUBLIC_ESTATE_ACCOUNT.to_string();
        if let Some(ref fac) = dead_faction {
            for candidate in self.agent_registry() {
                if candidate != deceased
                    && self.agent_alive(&candidate)
                    && self.agent_faction(&candidate).as_deref() == Some(fac.as_str())
                {
                    heir = candidate;
                    break;
                }
            }
        }
        for (good, qty) in remaining {
            if qty <= 0 {
                continue;
            }
            let mut deps = EconomyDeps {
                sink: &mut self.sink,
                store: &mut self.store,
                economy: &mut self.economy,
                space: Some(&self.space),
                worldview: self.worldview.as_ref(),
            };
            if deps
                .transact("transfer", deceased, &heir, &good, qty, when)
                .is_ok()
            {
                notes.push(format!("转{heir}{good}{qty}"));
            }
        }
        notes.join("，")
    }

    /// 天气暴露剂量更新（零 LLM 物理联动）：室外角色随 `dose_rate * sky_level * hours` 累积，
    /// 室内或无风时按 `dose_decay * hours` 衰减；达到阈值后扣减 `safety` 需求。
    pub(crate) fn apply_weather_exposure(&mut self, sky_level: f64, hours: f64) -> Vec<String> {
        let mut notes = Vec::new();
        let dt = hours.max(0.0);
        if dt == 0.0 || !dt.is_finite() {
            return notes;
        }
        let dose_rate = self.weather.dose_rate.max(0.0);
        let dose_decay = self.weather.dose_decay.max(0.0);
        let level = sky_level.clamp(0.0, 1.0);
        let indoor = crate::mech::weather::indoor_mask(&self.space, 0);
        let (w, _) = self.space.size();
        let wu = usize::try_from(w).unwrap_or(1).max(1);
        let safety_drop = self
            .agents_cfg
            .as_ref()
            .map_or(0.05, |cfg| cfg.upkeep_safety_drop.max(0.0));
        let registry = self.agent_registry();
        for name in registry {
            if !self.agent_alive(&name) {
                continue;
            }
            let is_indoor = self
                .agent_location(&name)
                .and_then(|loc| self.place_cell(&loc))
                .and_then(|cell| {
                    let x = usize::try_from(cell.1).ok()?;
                    let y = usize::try_from(cell.2).ok()?;
                    indoor.get(y.saturating_mul(wu).saturating_add(x)).copied()
                })
                .unwrap_or(false);
            let old = self.agent_exposure_dose(&name);
            let next = if !is_indoor && level > kernel::schema::tuning::STORM_ON {
                (old + dose_rate * level * dt).clamp(0.0, 10.0)
            } else {
                (old - dose_decay * dt).clamp(0.0, 10.0)
            };
            if (next - old).abs() > f64::EPSILON
                && self
                    .store
                    .write_entry(
                        &format!("agent/{name}/exposure_dose"),
                        &serde_json::Value::from(next),
                        "engine",
                    )
                    .is_err()
            {
                self.record_degrade(
                    kernel::schema::port::Kind::StoreCorruptRow,
                    &format!("exposure_dose write failed ({name})"),
                );
            }
            if next >= EXPOSURE_SAFETY_THRESHOLD && safety_drop > 0.0 {
                self.load_agent_cursor(&name);
                if let Some(safety_need) = kernel::schema::schema_actor::Need::ALL
                    .iter()
                    .copied()
                    .find(|n| n.as_str() == "safety")
                {
                    let delta = std::collections::BTreeMap::from([(safety_need, -safety_drop)]);
                    if self.apply_verdict_drive(&delta).is_ok() {
                        self.last_metrics.exposure_penalties =
                            self.last_metrics.exposure_penalties.saturating_add(1);
                        notes.push(format!("{name}:exposure={next:.2}"));
                    }
                }
            }
        }
        notes
    }

    /// 检查当前钟面下已到期的定时事件数量（按 `(day, hour)` 绝对时刻比较，只读不消费队列）。
    pub(crate) fn due_scheduled_count(&self) -> usize {
        let Some(hour) = self.clock.hour() else {
            return 0;
        };
        let now = f64::from(self.clock.day()) * 24.0 + hour;
        self.event_queue
            .snapshot()
            .into_iter()
            .filter(|it| f64::from(it.day) * 24.0 + it.hour <= now)
            .count()
    }

    /// 经济回合结算：驱动 `settle_detailed`，将断粮/欠费/欠息转化为驱力压、声誉罚与带到期日的债务，
    /// 并扫描全部在册存活角色的到期未清债务（逾期扣声誉、降债权人信任并唤醒债权人反应）。
    pub(crate) fn settle_economy(&mut self, when: &When) -> Result<Vec<String>, Error> {
        let report = {
            let mut deps = EconomyDeps {
                sink: &mut self.sink,
                store: &mut self.store,
                economy: &mut self.economy,
                space: Some(&self.space),
                worldview: self.worldview.as_ref(),
            };
            deps.settle_detailed(when).map_err(|_| Error::Config)?
        };
        let mut notes = report.notes;
        let safety_drop = self
            .agents_cfg
            .as_ref()
            .map_or(0.05, |cfg| cfg.upkeep_safety_drop.max(0.0));
        // 1. 断粮 → 实际扣减 `safety` / `libido_supply`。
        for name in report.food_short {
            if !self.agent_alive(&name) {
                continue;
            }
            self.load_agent_cursor(&name);
            let mut delta = std::collections::BTreeMap::new();
            for &need in kernel::schema::schema_actor::Need::ALL {
                if need.as_str() == "safety" || need.as_str() == "libido_supply" {
                    delta.insert(need, -safety_drop);
                }
            }
            if !delta.is_empty() && self.apply_verdict_drive(&delta).is_ok() {
                notes.push(format!("{name}:food_pressure"));
            }
        }
        // 2. 交不起维持费 → 记带到期日债务并扣声誉。
        for (name, shortfall) in report.upkeep_short {
            if !self.agent_alive(&name) || shortfall <= 0 {
                continue;
            }
            self.record_debt(&name, "world", crate::mech::economy::MONEY, shortfall);
            self.adjust_reputation(&name, -0.02);
            notes.push(format!("{name}:upkeep_debt={shortfall}"));
        }
        // 3. 贷息无力支付 → 记带到期日银行债务。
        for (name, unpaid) in report.loan_interest_short {
            if !self.agent_alive(&name) || unpaid <= 0 {
                continue;
            }
            self.record_debt(&name, "bank", crate::mech::economy::MONEY, unpaid);
            notes.push(format!("{name}:interest_debt={unpaid}"));
        }
        // 4. 扫描逾期未还债务 → 置 `overdue`、罚声誉、降债权人信任、唤醒债权人 Reaction。
        let overdue_penalty = {
            let configured = self.economy.cfg().overdue_rep_penalty.abs();
            if configured > 0.0 && configured.is_finite() {
                configured.min(1.0)
            } else {
                0.10
            }
        };
        let cur_turn = when.turn;
        let registry = self.agent_registry();
        for debtor in registry {
            if !self.agent_alive(&debtor) {
                continue;
            }
            let mut debts = self.agent_debts(&debtor);
            let mut changed = false;
            let mut overdue_creditors = Vec::new();
            for item in &mut debts {
                let Some(obj) = item.as_object_mut() else {
                    continue;
                };
                let status = obj
                    .get("status")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("open");
                if status != "open" {
                    continue;
                }
                let due_turn = obj
                    .get("due_turn")
                    .and_then(serde_json::Value::as_i64)
                    .or_else(|| {
                        obj.get("turn")
                            .and_then(serde_json::Value::as_i64)
                            .map(|t| t.saturating_add(DEFAULT_DEBT_TERM_TURNS))
                    });
                if due_turn.is_some_and(|due| cur_turn >= due) {
                    obj.insert("status".to_string(), serde_json::Value::from("overdue"));
                    changed = true;
                    if let Some(creditor) = obj
                        .get("creditor")
                        .and_then(serde_json::Value::as_str)
                        .map(str::to_string)
                    {
                        overdue_creditors.push(creditor);
                    }
                }
            }
            if changed {
                if self
                    .store
                    .write_entry(
                        &format!("agent/{debtor}/debts"),
                        &serde_json::Value::Array(debts),
                        "engine",
                    )
                    .is_err()
                {
                    self.record_degrade(
                        kernel::schema::port::Kind::StoreCorruptRow,
                        &format!("overdue debt write failed ({debtor})"),
                    );
                }
                for creditor in overdue_creditors {
                    self.adjust_reputation(&debtor, -overdue_penalty);
                    self.last_metrics.debts_overdue =
                        self.last_metrics.debts_overdue.saturating_add(1);
                    notes.push(format!("{debtor}:debt_overdue:{creditor}"));
                    if creditor != debtor
                        && creditor != "world"
                        && creditor != "bank"
                        && self.agent_alive(&creditor)
                    {
                        let next_trust =
                            (self.agent_trust(&creditor, &debtor) - 0.15).clamp(-1.0, 1.0);
                        if self
                            .store
                            .write_entry(
                                &format!("rel/{creditor}/{debtor}/trust"),
                                &serde_json::Value::from(next_trust),
                                "engine",
                            )
                            .is_err()
                        {
                            self.record_degrade(
                                kernel::schema::port::Kind::StoreCorruptRow,
                                &format!("overdue trust write failed ({creditor} -> {debtor})"),
                            );
                        }
                        self.enqueue_reaction(&creditor, 0);
                    }
                }
            }
        }
        // 5. 按配置对存活角色施加轻量声誉衰减（向 0 收敛，并钳制在 `[reputation_min, reputation_max]`）。
        let decay = self.economy.cfg().reputation_decay.abs();
        if decay.is_finite() && decay > 0.0 {
            let min_rep = self
                .economy
                .cfg()
                .reputation_min
                .min(self.economy.cfg().reputation_max);
            let max_rep = self
                .economy
                .cfg()
                .reputation_max
                .max(self.economy.cfg().reputation_min);
            let (lo, hi) = if min_rep.is_finite() && max_rep.is_finite() && min_rep < max_rep {
                (min_rep, max_rep)
            } else {
                (-1.0, 1.0)
            };
            for name in self.agent_registry() {
                if !self.agent_alive(&name) {
                    continue;
                }
                let cur = self.agent_reputation(&name);
                let decayed = if cur > 0.0 {
                    (cur - decay).max(0.0)
                } else if cur < 0.0 {
                    (cur + decay).min(0.0)
                } else {
                    0.0
                }
                .clamp(lo, hi);
                if (decayed - cur).abs() > f64::EPSILON
                    && self
                        .store
                        .write_entry(
                            &format!("agent/{name}/reputation"),
                            &serde_json::Value::from(decayed),
                            "engine",
                        )
                        .is_err()
                {
                    self.record_degrade(
                        kernel::schema::port::Kind::StoreCorruptRow,
                        &format!("reputation decay write failed ({name})"),
                    );
                }
            }
        }
        Ok(notes)
    }

    /// 增量调整声誉并钳制在配置区间（回退 `[-1.0, 1.0]`）。
    fn adjust_reputation(&mut self, actor: &str, delta: f64) {
        let min_rep = self
            .economy
            .cfg()
            .reputation_min
            .min(self.economy.cfg().reputation_max);
        let max_rep = self
            .economy
            .cfg()
            .reputation_max
            .max(self.economy.cfg().reputation_min);
        let (lo, hi) = if min_rep.is_finite() && max_rep.is_finite() && min_rep < max_rep {
            (min_rep.max(-1.0), max_rep.min(1.0))
        } else {
            (-1.0, 1.0)
        };
        let next = (self.agent_reputation(actor) + delta).clamp(lo, hi);
        if self
            .store
            .write_entry(
                &format!("agent/{actor}/reputation"),
                &serde_json::Value::from(next),
                "engine",
            )
            .is_err()
        {
            self.record_degrade(
                kernel::schema::port::Kind::StoreCorruptRow,
                &format!("reputation adjust failed ({actor})"),
            );
        }
    }

    /// 构造供 `judge::Ctx` 使用的只读环境与约束上下文（不新增 LLM 票）。
    pub(crate) fn judge_env_ctx(&mut self, actor: &str) -> crate::mech::judge::EnvCtx {
        let location = self.agent_location(actor);
        let ambient_light = self.ambient_light();
        let exposure_dose = self.agent_exposure_dose(actor);
        let debts_count = self
            .agent_debts(actor)
            .into_iter()
            .filter(|v| v.get("status").and_then(serde_json::Value::as_str) != Some("settled"))
            .count();
        let mut needs = std::collections::BTreeMap::new();
        for need in kernel::schema::schema_actor::Need::ALL {
            if let Some(v) = self
                .store
                .state_mut()
                .read(&format!("agent/{actor}/{}", need.as_str()))
                .and_then(|e| e.value.as_f64())
                .filter(|v| v.is_finite())
            {
                needs.insert(need.as_str().to_string(), v);
            }
        }
        let rules = self
            .worldview
            .as_ref()
            .map(|view| view.constraints().to_vec())
            .unwrap_or_default();
        crate::mech::judge::EnvCtx {
            location,
            weather_text: Some(self.weather.text()),
            ambient_light,
            rules,
            needs,
            exposure_dose: (exposure_dose > 0.0).then_some(exposure_dose),
            debts_count,
        }
    }

    /// 构造单角色全状态认知/身体/社交只读投影（使用 `entries_with_prefix` 单次前缀读取）。
    pub fn actor_brief(&mut self, actor: &str) -> ActorBrief {
        let prefix = format!("agent/{actor}/");
        let entries = self.store.state_mut().entries_with_prefix(&prefix);
        let mut by_suffix: std::collections::BTreeMap<&str, &serde_json::Value> =
            std::collections::BTreeMap::new();
        for (k, entry) in &entries {
            if let Some(suffix) = k.strip_prefix(&prefix) {
                by_suffix.insert(suffix, &entry.value);
            }
        }
        let location = by_suffix
            .get("location")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let faction = by_suffix
            .get("faction")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .map(str::to_string);
        let mut needs = std::collections::BTreeMap::new();
        for need in kernel::schema::schema_actor::Need::ALL {
            if let Some(v) = by_suffix
                .get(need.as_str())
                .and_then(|val| val.as_f64())
                .filter(|v| v.is_finite())
            {
                needs.insert(need.as_str().to_string(), v);
            }
        }
        let debts = by_suffix
            .get("debts")
            .and_then(|v| v.as_array())
            .map(|items| {
                items
                    .iter()
                    .filter(|v| {
                        v.get("status").and_then(serde_json::Value::as_str) != Some("settled")
                    })
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        let whispers = by_suffix
            .get("whispers")
            .and_then(|v| v.as_array())
            .map(|items| {
                items
                    .iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        let exposure_dose = by_suffix
            .get("exposure_dose")
            .and_then(|v| v.as_f64())
            .filter(|v| v.is_finite() && *v >= 0.0)
            .unwrap_or(0.0);
        let reputation = by_suffix
            .get("reputation")
            .and_then(|v| v.as_f64())
            .filter(|v| v.is_finite())
            .unwrap_or(0.0);
        let rel_prefix = format!("rel/{actor}/");
        let mut trust_map = std::collections::BTreeMap::new();
        for (k, entry) in self.store.state_mut().entries_with_prefix(&rel_prefix) {
            if let Some(rest) = k.strip_prefix(&rel_prefix)
                && let Some(other) = rest.strip_suffix("/trust")
                && let Some(v) = entry.value.as_f64()
                && v.is_finite()
            {
                trust_map.insert(other.to_string(), v);
            }
        }
        let mut other_agents = Vec::new();
        let mut co_located_agents = Vec::new();
        for name in self.agent_registry() {
            if name == actor || !self.agent_alive(&name) {
                continue;
            }
            if location.is_some() && self.agent_location(&name) == location {
                co_located_agents.push(name.clone());
            }
            trust_map.entry(name.clone()).or_insert(0.0);
            other_agents.push(name);
        }
        let balances = self.economy.balances_of(actor);
        let ambient_light = self.ambient_light();
        ActorBrief {
            actor: actor.to_string(),
            location,
            faction,
            co_located_agents,
            other_agents,
            needs,
            balances,
            debts,
            whispers,
            trust_map,
            exposure_dose,
            reputation,
            day: self.clock.day(),
            hour: self.clock.hour(),
            turn: self.clock.turn(),
            weather_level: self.weather.level(),
            weather_text: self.weather.text(),
            ambient_light,
        }
    }

    /// 构造供阶段 C 行动规划器消费的只读感知快照（严格基于私有记忆与环境真值）。
    pub fn perceive_snapshot(&mut self, actor: &str, mem_limit: usize) -> Perception {
        let location = self.agent_location(actor);
        let ambient_light = self.ambient_light();
        let reputation = self.agent_reputation(actor);
        let memories = self.recall_agent_memory(actor, mem_limit);
        let mut other_agents = Vec::new();
        for name in self.agent_registry() {
            if name != actor && self.agent_alive(&name) {
                other_agents.push(name);
            }
        }
        let world_rules = self
            .worldview
            .as_ref()
            .map(|view| view.constraints().to_vec())
            .unwrap_or_default();
        Perception {
            actor: actor.to_string(),
            location,
            places: self.places.clone(),
            other_agents,
            ambient_light,
            reputation,
            memories,
            world_rules,
            weather_level: self.weather.level(),
            weather_text: self.weather.text(),
            turn: self.clock.turn(),
            hour: self.clock.hour(),
        }
    }

    /// 执行一次由规划器提出并经判定通过的经济交易提案（`economy::Deps::transact`）。
    pub fn apply_trade(
        &mut self,
        mode: &str,
        src: &str,
        dst: &str,
        good: &str,
        qty: i64,
    ) -> Result<(), Error> {
        let when = When {
            turn: self.clock.turn(),
            hour: self.clock.hour(),
            tick: 0,
            day: Some(self.clock.day()),
        };
        let mut deps = EconomyDeps {
            sink: &mut self.sink,
            store: &mut self.store,
            economy: &mut self.economy,
            space: Some(&self.space),
            worldview: self.worldview.as_ref(),
        };
        deps.transact(mode, src, dst, good, qty, &when)
            .map_err(|_| Error::Config)?;
        self.last_metrics.traded = true;
        Ok(())
    }

    /// 经济守恒对账（委托 `world::mech::audit::Audit::check_conservation_inclusive` 唯一口径，
    /// 涵盖 `turn == 0` 建档期入账与首回合结算；事件流尚未创建时视为无账行 `Ok(())`）。
    pub fn check_conservation(&self) -> Result<(), Error> {
        if !self.run_dir.join("events.jsonl").exists() {
            return Ok(());
        }
        let hi_round = u64::try_from(self.clock.turn().max(0)).unwrap_or(0);
        crate::mech::audit::Audit::new(&self.run_dir)
            .check_conservation_inclusive(0, hi_round)
            .map_err(|_| Error::Config)
    }

    /// 将主干运行期可恢复拒绝/异常显式记入本世界降级账本（避免仅 `eprintln!` 留盲区）。
    ///
    /// 口径：L1 `Model` 闭集当前仅含 LLM 调用位点、无通用世界运维变体，故与
    /// `mech::agents::ctx`、`mech::economy::ctx` 对齐统一取世界域占位 `Model::WorldlayersPatch`
    /// （不再误标为 `Model::JudgeAgency`）。
    pub fn record_degrade(&mut self, kind: kernel::schema::port::Kind, note: &str) {
        let ctx = kernel::schema::port::Ctx {
            kind: kernel::schema::consts::Model::WorldlayersPatch,
            domain: kernel::schema::consts::Domain::Storygen,
            run_dir: Some(&self.run_dir),
        };
        kernel::schema::port::Sink::degrade(&mut self.sink, kind, ctx, note);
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

    /// 中止回合（异常路径的边界原子）：同 [`World::commit`] 的借用口径。
    pub(crate) fn abort(
        &mut self,
        machine: &mut Machine,
        reason: Abort,
        eids: &[i64],
    ) -> Result<(), Root> {
        machine.abort_turn(self.store.atoms_mut(), reason, eids)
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

/// 装配第 ⑤ 步：几何（地点数即网格宽，并经 `Space` 反序列化面注册 `place_cells` 以激活 `consistency::places_of`）。
fn build_space_with_places(place_count: usize, places: &[String]) -> Result<Space, Error> {
    let width = i32::try_from(place_count.max(places.len())).map_err(|_| Error::Config)?;
    let mut space = Space::new(width.max(1), 1, (0, 0));
    // `Space::new` 默认无层；确保层 0 存在，使 `sight::witnesses_of` / `light_field` 真正可用。
    space.layer(0);
    if places.is_empty() {
        return Ok(space);
    }
    let Ok(mut value) = serde_json::to_value(&space) else {
        return Ok(space);
    };
    if let Some(obj) = value.as_object_mut() {
        let mut place_cells = serde_json::Map::new();
        for (idx, place) in places.iter().enumerate() {
            if let Ok(x) = i32::try_from(idx) {
                place_cells.insert(place.clone(), serde_json::json!([0, x, 0]));
            }
        }
        obj.insert(
            "place_cells".to_string(),
            serde_json::Value::Object(place_cells),
        );
    }
    serde_json::from_value(value).or(Ok(space))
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

/// 恢复期按 `run_dir/af_world.{yaml,json}` 重新尝试装载四键世界观视图。
fn load_worldview_from_run_dir(run_dir: &Path, sink: &mut Ledger) -> Option<worldview::View> {
    for name in ["af_world.yaml", "af_world.json"] {
        let path = run_dir.join(name);
        if path.is_file() {
            return worldview::load(&path, sink).ok();
        }
    }
    None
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
