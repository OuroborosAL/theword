//! `crate::asm::engine` —— 回合装配器与回合主口。
//!
//! 纪律：
//!
//! - 五组件序在**本文件内固定**（perceive → judge → act → settle → reflect），是固定顺序的
//!   静态调用；**禁**组件的 trait object 化（`04-世界推演.md:178`）。
//!   配置给出的序与引擎固定序不符时由**装配期** fail-closed（`world::Error::Config`，
//!   `src/world.rs` 负责），运行期不悄悄换序。
//! - 出站计数只有一份：[`Counter`]（回合账 `llm_slots` / `llm_slots_denied` 的唯一口径）。
//! - 判定面只有 `&dyn kernel::schema::port::Ask` 一条通道；本 crate 不持端口、不引 `llm_client`。
//! - 端口**随形参进入**：`run_round` / `resume` / `Engine::new` 各带一个 `&dyn Ask` 形参，
//!   `World` 内存端口（`02-crate与目标文件.md:190` 的层级纪律）。
//!
//! ## 跨片依赖口径（与 `src/world.rs` 第 3 片对齐）
//!
//! 1. `cfg(&self) -> &Snapshot`——装配期快照（回合内 0 次解析）。
//! 2. `roster(&self) -> Option<&Roster>`——名册（T0.1 计划校验的输入；恢复面为 `None`）。
//! 3. `schedule(&self) -> Option<&ScheduleConfig>`——调度侧配置（T1.2 预算取档）。
//! 4. `clock_mut(&mut self) -> &mut Clock`——权威钟。
//! 5. `agents`（crate 内字段）——行动者游标（act 步驱力落账 / settle 步 needs 衰减 /
//!    reflect 步一致性判据），每回合由 `load_agent_cursor` 从状态仓载入。
//! 6. `weather_mut(&mut self) -> &mut Weather`——天气（settle 步 tick）。
//! 7. `cost(&self) -> &Counters`——成本累计面（T4.4 成本落账）。
//! 8. `sink(&self) -> &Ledger`——世界域降级账本（`degrade_n` 的来源）。
//! 9. `run_dir(&self) -> &Path`——运行目录（成本台账落盘面）。
//! 10. `restore(run_dir: &Path, port: &dyn Ask) -> Result<World, world::Error>`——恢复面
//!     （「档 → 世界」；钟面由 `World::apply_checkpoint_clock` 落）。
//! 11. `commit(&mut self, &mut Machine, Turn)` / `abort(&mut self, &mut Machine, Abort, &[i64])`
//!     ——提交 / 中止的边界原子（钟面与原子写口一次性分字段借齐）。
//!
//! reflect 步不需要一次性取齐多个借用：它只读行动者游标、状态面与几何、钟面，
//! 游标在 act 步载入后本回合不再变（settle 的衰减写穿状态仓，游标同步持有新值）。
//!
//! ## 口径登记（实现期定夺处）

#![forbid(unsafe_code)]
#![warn(unreachable_pub)]
#![warn(missing_debug_implementations)]
#![warn(missing_docs)]

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

// `Time` 是钟面错误（`kernel::engine::clock::Error`）：台账旧名（复合名）不再出现，
// 故用单词别名 `Time` 引入。
use kernel::engine::clock::Error as Time;
use kernel::engine::schedule;
use kernel::schema::consts::{Axis, Bond, MAX_FORWARD_HOURS, Type};
use kernel::schema::model::{Atom, Class, Digest, Edge, Event, Part, Turn, When};
use kernel::schema::port::{Ask, Pending, Request};
use kernel::schema::tuning::HOURS_PER_ROUND;
use kernel::schema::value::canonical_json;
// `world_mech` 的 crate 级错误根取单词名 `Error`（复合旧名已按台账消歧为单词名）。
// 本 crate 的 crate 级错误根是 `crate::asm::turn::Error`，本文件内一律以全路径
// `crate::asm::turn::Error` 引用，故此处直接引入 `crate::mech::Error` 不撞名。
use crate::mech::Error;
use crate::mech::audit::Counters;
use crate::mech::config::Snapshot;
use crate::mech::consistency::{self, Finding};
// `Kind` 是判定类型闭集（胜 / 败）：定义在 `crate::mech::judge`，旧名复合名 `VerdictType`
// 说明，台账先例 `"VerdictKind": "Kind"`）。本文件不引入第二个 `Kind`：本 crate 的
// `crate::asm::turn::Kind` 一律以全路径 `crate::asm::turn::Kind` 引用，故此处单词名 `Kind`
// 无歧义。
use crate::mech::judge::{Ctx, Judge, Kind, Plan as JudgePlan, Voted};

use crate::asm::turn::{Fault, Machine, Plan};
use crate::asm::world::World;

/// 引擎固定五组件序：perceive → judge → act → settle → reflect。
const FIXED_ORDER: [Part; 5] = [
    Part::Perceive,
    Part::Judge,
    Part::Act,
    Part::Settle,
    Part::Reflect,
];

/// 回合摘要面（六字段）。
///
/// - `judge_state` 的类型是 `crate::mech::judge::Voted`（**回合判定态**：`Ok` / `NoJudgement`）；
///   `crate::mech::judge::State` 是**票态**（`Ok` / `Failed`），两者不混用
///   （台账消歧 `State#2@judge` → `Voted`）。本 crate 只透传该闭集，不复制第二份。
/// - `findings` 的类型是 `crate::mech::consistency::Finding`（唯一定义点在 `consistency` 模块）；
///   本 crate 只透传，不复制闭集。
/// - **无 `round` 字段**（`04-世界推演.md:264`：`round` 键退场，回合号由 `turn_record` 承接）。
#[derive(Debug)]
pub struct Summary {
    /// 本回合是否真的跑完（`false` 表示回合被中止或未开启）。
    pub ran: bool,
    /// 回合号（与 `turn_record.turn` 同值）。
    pub turn: i64,
    /// 回合判定态（`Ok` / `NoJudgement`）。
    pub judge_state: Voted,
    /// reflect 步产出的一致性发现。
    pub findings: Vec<Finding>,
    /// settle 步的结算备注（人读的一行摘要）。
    pub settle_notes: String,
    /// 回合记录（14 字段，`kernel::schema::model::Turn`）。
    pub turn_record: Turn,
}

/// 回合主口的错误面（三变体）。
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Refuse {
    /// 回合状态面失败（重入 / 未开启 / 类不匹配 / 已提交）。
    #[error("turn state: {0}")]
    State(#[from] Fault),
    /// 预算面拒绝本回合（档位未登记或槽位耗尽）。
    #[error("budget: turn_class={turn_class:?}")]
    Budget {
        /// 回合类（L1 `kernel::schema::model::Class` 五档）。
        turn_class: Class,
    },
    /// 钟面失败（跳时 / 倒退闸 / 恢复）。
    #[error("clock: {0}")]
    Clock(#[from] Time),
}

/// 断点恢复的错误面（三变体）。
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Rewind {
    /// 运行目录内没有断点档。
    #[error("no checkpoint in run_dir")]
    MissingCheckpoint,
    /// 断点档的契约版本与当前不符。
    #[error("checkpoint version mismatch: found={found}, want={want}")]
    VersionMismatch {
        /// 档内版本。
        found: u32,
        /// 当前契约版本。
        want: u32,
    },
    /// 流件 / 落盘面失败（`kernel_store` 的 crate 级错误根）。
    #[error(transparent)]
    Store(#[from] kernel::store::Error),
}

/// 出站计数面：回合账 `llm_slots` / `llm_slots_denied` 的**唯一**口径。
///
/// 字段：`inner` 是被包裹的端口；`used` / `denied` 是计数。计数用原子量承载——[`Ask::ask`]
/// 的收件面是 `&self`（`kernel::schema::port::Ask` 的对象安全形状），而 `Ask` 要求实现者
/// `Send + Sync`，故计数字段不能用非 `Sync` 的 `Cell`。
pub struct Counter<'a> {
    /// 被包裹的端口。
    inner: &'a dyn Ask,
    /// 出站次数。
    used: AtomicU32,
    /// 被预算闸拒掉的次数。
    denied: AtomicU32,
}

impl std::fmt::Debug for Counter<'_> {
    /// 手写实现：被包裹的端口是 `dyn Ask`，不带 `Debug`。
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Counter")
            .field("used", &self.used())
            .field("denied", &self.denied())
            .finish_non_exhaustive()
    }
}

impl<'a> Counter<'a> {
    /// 新计数面：包裹一个端口。
    #[must_use]
    pub fn new(inner: &'a dyn Ask) -> Self {
        Counter {
            inner,
            used: AtomicU32::new(0),
            denied: AtomicU32::new(0),
        }
    }

    /// 出站次数。
    #[must_use]
    pub fn used(&self) -> u32 {
        self.used.load(Ordering::Relaxed)
    }

    /// 被预算闸拒掉的次数。
    #[must_use]
    pub fn denied(&self) -> u32 {
        self.denied.load(Ordering::Relaxed)
    }

    /// 记一笔「被预算闸拒掉」。
    pub fn note_budget_denied(&mut self) {
        saturating_incr(&self.denied);
    }
}

impl Ask for Counter<'_> {
    /// 出站计数 + 透传给被包裹的端口。
    fn ask<'a>(&'a self, req: &'a Request) -> Pending<'a> {
        Box::pin(async move {
            saturating_incr(&self.used);
            self.inner.ask(req).await
        })
    }
}

/// 原子计数器的饱和自增（禁 `as` 截断；饱和语义与 `u32::saturating_add` 同）。
fn saturating_incr(counter: &AtomicU32) {
    let mut current = counter.load(Ordering::Relaxed);
    loop {
        let next = current.saturating_add(1);
        match counter.compare_exchange_weak(current, next, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => return,
            Err(actual) => current = actual,
        }
    }
}

/// 回合装配器：只持 `&mut World` 驱动一回合（五组件固定序静态调用）。
pub struct Engine<'a> {
    /// 世界值（唯一权威世界；两个 `Engine` 各自持一个，互不影响）。
    world: &'a mut World,
    /// 五组件序（固定序；配置序不符时在装配期 fail-closed）。
    order: [Part; 5],
    /// 回合状态机（三态互斥 + 四变体错误）。
    machine: Machine,
    /// 出站计数面。
    usage: Counter<'a>,
}

impl std::fmt::Debug for Engine<'_> {
    /// 手写实现：`World` 与 `Counter` 都不带 `Debug` 契约之外的字段面。
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Engine")
            .field("order", &self.order)
            .field("usage", &self.usage)
            .finish_non_exhaustive()
    }
}

impl<'a> Engine<'a> {
    /// 构造回合装配器：组件序取固定五组件序（perceive → judge → act → settle → reflect）。
    #[must_use]
    pub fn new(world: &'a mut World, port: &'a dyn Ask) -> Engine<'a> {
        Engine {
            world,
            order: FIXED_ORDER,
            machine: Machine::new(),
            usage: Counter::new(port),
        }
    }

    /// 五组件序的只读视图。
    #[must_use]
    pub fn order(&self) -> &[Part; 5] {
        &self.order
    }

    /// 驱动一回合（内部按固定序静态调用五个组件）。
    pub async fn run(&mut self, plan: &Plan, class: Class) -> Result<Summary, Refuse> {
        match self.run_inner(plan, class).await {
            Ok(summary) => Ok(summary),
            Err(aborted) => {
                // 异常路径：写中止原子（`Type::TurnAbort`），原错误继续上抛。
                let world = &mut *self.world;
                let machine = &mut self.machine;
                let _ = world.abort(machine, aborted.reason, &aborted.eids); // 已申报 §11.16.9 #15
                Err(aborted.error)
            }
        }
    }

    /// 回合主体（T0.1–T4.5）。
    async fn run_inner(&mut self, plan: &Plan, class: Class) -> Result<Summary, Aborted> {
        let Engine {
            world,
            order,
            machine,
            usage,
        } = self;
        let world = &mut **world;
        // `Counter<'_>` 自身实现 `Ask`，故直接按 trait object 借用（不再解引用一层）。
        let port: &dyn Ask = &*usage;

        // —— 组件序自检：固定序必须逐对等于引擎固定序 ——
        // 两条相邻遍历都用 `array_windows::<2>`，不手写下标（`RUST-FEATURES.md` 铁律）。
        if !order
            .array_windows::<2>()
            .zip(FIXED_ORDER.array_windows::<2>())
            .all(|(window, expected)| window == expected)
        {
            return Err(Aborted::rejected(Refuse::State(Fault::NotOpen)));
        }

        // —— 装配期读面取一次（回合内 0 次配置解析）——
        let snapshot = world.cfg().clone();
        // 恢复出的世界没有装配期配置，故以固定序 + 判定步数槽数的兜底配置驱动
        // （待定口径，见 `crate::asm::world::fallback_schedule`）。
        let schedule_cfg = match world.schedule() {
            Some(cfg) => cfg.clone(),
            None => crate::asm::world::fallback_schedule(),
        };
        let cancel = world.cancel_handle();

        // —— T0.1 计划校验 ——
        // 恢复出的世界没有装配期名册（`resume` 拿不到 `Spec`），此时无名册可校，故跳过
        // 名册校验（待定口径：见 `crate::asm::world::World::restore`）。
        if let Some(roster) = world.roster()
            && plan.validate(roster).is_err()
        {
            return Err(Aborted::rejected(Refuse::State(Fault::NotOpen)));
        }

        // —— T1.1 开回合（边界原子由回合面写）——
        let mut rec = match machine.begin_turn(class, world.clock_mut()) {
            Ok(rec) => rec,
            Err(err) => return Err(Aborted::rejected(turn_to_refuse(err))),
        };

        // —— T1.2 预算取档（档位未登记 ⇒ 预算面拒收）——
        if schedule::budget_for(&schedule_cfg, class).is_err() {
            return Err(Aborted::rejected(Refuse::Budget { turn_class: class }));
        }

        // —— T2.1 跳时（先跳时、后跑组件）——
        let old_hour = world.clock_mut().hour();
        let old_day = world.clock_mut().day();
        if world.clock_mut().advance(None).is_err() {
            return Err(Aborted::rejected(Refuse::Clock(Time::NotFinite {
                hours: 0.0,
            })));
        }
        let new_hour = world.clock_mut().hour();
        let new_day = world.clock_mut().day();

        // —— T2.2 倒退闸与经过时间（两端小时都已知才比较）——
        // 世界小时未知时，本回合的经过时间取回合时长（回合时间不等于世界时间）。
        // 2026-12-15 日坐标裁决：经过时间以日差精确结算——`rem_euclid(24)` 只量
        // 日内钟点距离，跨午夜进位由日差补齐；单回合推进在 12h 上限内时两口径
        // 同值，此改是纯精确化无行为回退。
        let hours_advanced = match (old_hour, new_hour) {
            (Some(from), Some(to)) => {
                let elapsed = f64::from(new_day.saturating_sub(old_day)) * 24.0 + (to - from);
                if !(0.0..=MAX_FORWARD_HOURS).contains(&elapsed) {
                    return Err(Aborted::rejected(Refuse::Clock(Time::Backwards {
                        from,
                        to,
                    })));
                }
                elapsed
            }
            _ => HOURS_PER_ROUND,
        };

        // —— T3.1 perceive（零 LLM）——
        if cancel.is_cancelled() {
            return Err(Aborted::interrupted(Refuse::State(Fault::NotOpen)));
        }
        let plan_digest = Digest::of_text(plan.action());
        let reputation = world.agent_reputation(plan.who());
        let recalled_count = world.recall_agent_memory(plan.who(), 5).len();
        let ctx = Ctx {
            time: world.clock_mut().hour(),
            reputation,
            digest: plan_digest.clone(),
            cfg: &snapshot,
            schedule: &schedule_cfg,
            cancel: cancel.clone(),
            class,
        };
        rec.plan_digest = Some(plan_digest);
        rec.components_ran.push(Part::Perceive);

        // —— T3.2 judge（唯一 LLM 位点；每回合 0–4 次出站）——
        if cancel.is_cancelled() {
            return Err(Aborted::interrupted(Refuse::State(Fault::NotOpen)));
        }
        let judge_plan = JudgePlan {
            who: plan.who().to_string(),
            kind: plan.kind().as_str(),
            action: plan.action().to_string(),
            others: plan.others().to_vec(),
        };
        let verdict = match Judge.resolve(&ctx, &judge_plan, port).await {
            Ok(verdict) => Some(verdict),
            Err(Error::BudgetExhausted { turn_class }) => {
                return Err(Aborted::rejected(Refuse::Budget { turn_class }));
            }
            // 失败票不折常态票：其余判定失败 ⇒ 判定缺席（不冒充默认判定）。
            Err(_) => None,
        };
        let judge_state = if verdict.is_some() {
            Voted::Ok
        } else {
            Voted::NoJudgement
        };
        rec.components_ran.push(Part::Judge);
        let calls_used = u64::from(usage.used());
        let cost = world.cost_mut();
        if calls_used > 0 {
            let entry = cost.calls_by_task.entry("judge".to_string()).or_insert(0);
            *entry = entry.saturating_add(calls_used);
            cost.budget_spent = cost.budget_spent.saturating_add(calls_used);
        }
        if verdict.is_some() {
            cost.judge_ok = cost.judge_ok.saturating_add(1);
        } else {
            cost.judge_failed = cost.judge_failed.saturating_add(1);
        }

        // —— T3.3 act（写 events.jsonl 11 键行 + atoms.jsonl 事件原子）——
        if cancel.is_cancelled() {
            return Err(Aborted::interrupted(Refuse::State(Fault::NotOpen)));
        }
        let is_major = verdict
            .as_ref()
            .map(|verdict| verdict.r#type == Kind::Defeat || verdict.superego_violation);
        let when = When {
            turn: rec.turn,
            hour: world.clock_mut().hour(),
            tick: 0,
            day: Some(world.clock_mut().day()),
        };
        let mut text = plan.action().to_string();
        if text.is_empty()
            && let Some(verdict) = verdict.as_ref()
        {
            text = verdict.text.clone();
        }
        // 落点（空间 v1）：事件发生的地点 = 行动者的最后已知位置；未落位即空串
        // （诚实缺席）。行动描述是否构成移动、落点是否因此改变，当前无判定机制
        // （规格级特性，已登记）——位置在回合内是静态初始面。
        let where_ = world.agent_location(plan.who()).unwrap_or_default();
        let dependencies = plan.cause_id().into_iter().collect();
        let event = Event {
            eid: 0,
            kind: event_kind(plan).as_str().to_string(),
            who: vec![plan.who().to_string()],
            when: when.clone(),
            r#where: where_.clone(),
            text: text.clone(),
            cause_eid: plan.cause_id(),
            successors: Vec::new(),
            dependencies,
            is_major,
            death: Some(false),
        };
        let event_eid = match world.store.events_mut().append(&event) {
            Ok(eid) => {
                rec.eids.push(eid);
                eid
            }
            Err(_) => return Err(Aborted::rejected(Refuse::State(Fault::NotOpen))),
        };
        let atom = Atom {
            aid: 0,
            kind: Type::Event.as_str().to_string(),
            who: plan.who().to_string(),
            when: when.clone(),
            r#where: where_.clone(),
            content: text.clone(),
            prev: None,
            evidence: Vec::new(),
            tags: Vec::new(),
        };
        let event_aid = match world.store.append_atom(&atom) {
            Ok(aid) => i64::try_from(aid)
                .map_err(|_| Aborted::rejected(Refuse::State(Fault::NotOpen)))?,
            Err(_) => return Err(Aborted::rejected(Refuse::State(Fault::NotOpen))),
        };
        // 记录事件 `eid -> atom.aid` 映射，便于后续因果边跨回合/跨 `resume` 精准落入 `edges.jsonl`。
        if world
            .store
            .write_entry(
                &format!("event/{event_eid}/aid"),
                &serde_json::Value::from(event_aid),
                "engine",
            )
            .is_err()
        {
            return Err(Aborted::rejected(Refuse::State(Fault::NotOpen)));
        }
        if let Some(cause_eid) = plan.cause_id()
            && let Some(src_aid) = world
                .store
                .state_mut()
                .read(&format!("event/{cause_eid}/aid"))
                .and_then(|entry| entry.value.as_i64())
            && src_aid != event_aid
            && world
                .store
                .append_edge(&Edge {
                    src: src_aid,
                    dst: event_aid,
                    rel: Bond::Causes.as_str().to_string(),
                    conf: 1.0,
                })
                .is_err()
        {
            return Err(Aborted::rejected(Refuse::State(Fault::NotOpen)));
        }

        // 行动者游标载入（状态仓是真源）：本回合的驱力落账与 needs 衰减都作用在
        // 行动者身上；非行动者不衰减（规格 T3.4 输入为单 `&mut Agent`，逐字口径；
        // 多角色全时衰减的物理口径已登记待决）。
        world.load_agent_cursor(plan.who());

        // 驱力落账（`04-世界推演.md:451`）：判定在场才把 `drive_delta` 写进 needs——
        // 判定缺席（`NoJudgement`）不冒充零增量，什么也不落。
        if let Some(verdict) = verdict.as_ref()
            && world.apply_verdict_drive(&verdict.drive_delta).is_err()
        {
            return Err(Aborted::rejected(Refuse::State(Fault::NotOpen)));
        }
        rec.components_ran.push(Part::Act);

        // —— T3.4 settle（天气 tick + 经济结算 + 天光/目击者记录 + needs 衰减 + 死亡判定）——
        if cancel.is_cancelled() {
            return Err(Aborted::interrupted(Refuse::State(Fault::NotOpen)));
        }
        let ambient_light = world.ambient_light();
        let witnesses = world.record_witnesses(event_eid, plan.who(), &where_, ambient_light);
        let Ok(round_no) = u64::try_from(rec.turn) else {
            return Err(Aborted::rejected(Refuse::State(Fault::NotOpen)));
        };
        // 天况推进：返回的 `Sky` 进 settle_notes（五档文案是回合的人读产出面），
        // 不再是「推进了就丢」。
        let sky = world.weather_mut().tick(round_no);
        let mut settle_notes = String::with_capacity(64);
        let _ = write!(
            settle_notes,
            "settle hours={hours_advanced} sky={}",
            sky.text
        );
        if let Some(light) = ambient_light {
            let _ = write!(settle_notes, " light={light:.2}");
        }
        if recalled_count > 0 {
            let _ = write!(settle_notes, " mem={recalled_count}");
        }
        if !witnesses.is_empty() {
            let _ = write!(settle_notes, " witnesses={}", witnesses.len());
            for witness in &witnesses {
                world.enqueue_reaction(witness, event_eid);
            }
        }
        let mut social_targets: Vec<String> = plan.others().to_vec();
        for w in &witnesses {
            if !social_targets.contains(w) {
                social_targets.push(w.clone());
            }
        }
        let superego_violation = verdict
            .as_ref()
            .is_some_and(|v| v.superego_violation);
        if matches!(plan.kind(), crate::asm::turn::Kind::Speech) && !social_targets.is_empty() {
            let rumor_n = world.propagate_rumor(plan.who(), &social_targets, 3);
            if rumor_n > 0 {
                let _ = write!(settle_notes, " rumor={rumor_n}");
            }
        }
        world.update_reputation_and_social(
            plan.who(),
            &social_targets,
            verdict.is_some(),
            superego_violation,
        );
        // 仅在极端风暴（强沙尘暴，tier >= 5）放大生理衰减并记入 settle_notes，常规天况保持 1.0× 基线。
        let weather_decay_mult = if sky.tier >= 5 {
            let mult = 1.0 + sky.level.clamp(0.0, 1.0) * 0.25;
            let _ = write!(settle_notes, " storm_decay={mult:.2}");
            mult
        } else {
            1.0
        };
        let effective_decay_hours = hours_advanced * weather_decay_mult;
        // needs 衰减（`04-世界推演.md:251`）：**全体在册存活角色**（物理口径：时间对
        // 所有人流逝；规格单 `&mut Agent` 是逐次输入型，衰减范围按注册表迭代——2026-12-15
        // 裁定）。死者不衰减（`alive` 显式 false）。注册表缺键（旧档）⇒ 退化到只衰减行动者
        // 并注记，不装作全员衰减过。
        // 其它跳过口径（都是「没有就是没有」，不拿 0.0 冒充）：
        //   - `agents` 配置缺（恢复面未带档配置）⇒ 无衰减率可据，跳过并注记；
        //   - 某角色 needs 全缺（未建档）⇒ 该角色跳过并注记。
        match world.agents_cfg().cloned() {
            Some(agents_cfg) => {
                let mut registry = world.agent_registry();
                if registry.is_empty() {
                    registry.push(plan.who().to_string());
                    let _ = write!(settle_notes, " needs-registry:missing(acting-only)");
                }
                for name in &registry {
                    if !world.agent_alive(name) {
                        let _ = write!(settle_notes, " {name}:needs-skip:dead");
                        continue;
                    }
                    world.load_agent_cursor(name);
                    if world.agents.needs.is_empty() {
                        let _ = write!(settle_notes, " {name}:needs-skip:unbuilt");
                        continue;
                    }
                    match world.tick_acting_needs(effective_decay_hours, &agents_cfg) {
                        Ok(notes) => {
                            for note in notes {
                                let _ = write!(settle_notes, " {name}:{note}");
                            }
                        }
                        Err(_) => {
                            return Err(Aborted::rejected(Refuse::State(Fault::NotOpen)));
                        }
                    }
                    if matches!(world.check_and_apply_death(name, &when, &where_), Ok(true)) {
                        let _ = write!(settle_notes, " {name}:dead");
                    }
                }
                // 衰减迭代结束时游标停在注册表末位；reflect 步判的是行动者，载回。
                world.load_agent_cursor(plan.who());
            }
            None => {
                let _ = write!(settle_notes, " needs-skip:no-cfg");
            }
        }
        match world.settle_economy(&when) {
            Ok(econ_notes) => {
                for note in econ_notes {
                    let _ = write!(settle_notes, " econ:{note}");
                }
            }
            Err(_) => {
                let _ = write!(settle_notes, " econ:skip");
            }
        }
        rec.components_ran.push(Part::Settle);

        // —— T3.5 reflect（零 LLM 的纯函数；产出 findings）——
        if cancel.is_cancelled() {
            return Err(Aborted::interrupted(Refuse::State(Fault::NotOpen)));
        }
        let findings = reflect(world, &snapshot, &text);
        for finding in &findings {
            let event = Event {
                eid: 0,
                kind: Axis::Finding.as_str().to_string(),
                who: vec![plan.who().to_string()],
                when: when.clone(),
                r#where: where_.clone(),
                text: format!("{finding:?}"),
                cause_eid: None,
                successors: Vec::new(),
                dependencies: Vec::new(),
                is_major: Some(false),
                death: Some(false),
            };
            match world.store.events_mut().append(&event) {
                Ok(eid) => rec.eids.push(eid),
                Err(_) => return Err(Aborted::rejected(Refuse::State(Fault::NotOpen))),
            }
        }

        rec.components_ran.push(Part::Reflect);
        rec.llm_slots = usage.used();
        rec.llm_slots_denied = usage.denied();
        rec.hours_advanced = hours_advanced;
        rec.hour_after = new_hour;

        // —— T4.1 提交原子 + T4.2 推进回合号（`turn` 的唯一写点在回合面）——
        let committed = match world.commit(machine, rec) {
            Ok(summary) => summary,
            Err(err) => return Err(Aborted::rejected(turn_to_refuse(err))),
        };
        let turn_record = committed.record;

        // —— T4.3 状态同步（`Type::State` 原子）——
        let mut clock_state = serde_json::Map::new();
        clock_state.insert(
            "turn".to_string(),
            serde_json::Value::from(turn_record.turn),
        );
        clock_state.insert(
            "hour".to_string(),
            serde_json::Value::from(world.clock_mut().hour()),
        );
        clock_state.insert(
            "day".to_string(),
            serde_json::Value::from(world.clock_mut().day()),
        );
        clock_state.insert("tick".to_string(), serde_json::Value::from(0));
        if world
            .store
            .write_entry("clock", &serde_json::Value::Object(clock_state), "engine")
            .is_err()
        {
            return Err(Aborted::rejected(Refuse::State(Fault::NotOpen)));
        }

        // —— T4.4 成本落账（七键；只落增量）——
        if write_cost_row(world, turn_record.turn).await.is_err() {
            return Err(Aborted::rejected(Refuse::State(Fault::NotOpen)));
        }

        // —— T4.5 出摘要 ——
        Ok(Summary {
            ran: true,
            turn: turn_record.turn,
            judge_state,
            findings,
            settle_notes,
            turn_record,
        })
    }
}

/// 回合主口：跑一回合并给出六键摘要。
///
/// `turn_class` 为 `None` 时取缺省档 `Class::Regular`（L1 `kernel::schema::model::Class`）。
pub async fn run_round(
    world: &mut World,
    plan: &Plan,
    turn_class: Option<Class>,
    port: &dyn Ask,
) -> Result<Summary, Refuse> {
    let class = turn_class.unwrap_or(Class::Regular);
    let mut engine = Engine::new(world, port);
    engine.run(plan, class).await
}

/// 断点恢复：从 `run_dir` 的断点档恢复出一个世界。
pub async fn resume(run_dir: &Path, port: &dyn Ask) -> Result<World, Rewind> {
    let document = read_checkpoint(run_dir)?;
    // 档内版本键与契约版本同型（`i64`）：直接取全仓唯一定义点，不再做无谓的
    // `u32` 往返转换（`u32 → i64` 恒成功，那层转换是 clippy 的
    // `unnecessary_fallible_conversions`）。
    let want = kernel::schema::consts::SCHEMA_VERSION;
    let found = document
        .get("version")
        .and_then(serde_json::Value::as_i64)
        .unwrap_or(-1);
    if found != want {
        return Err(Rewind::VersionMismatch {
            found: u32::try_from(found).unwrap_or(u32::MAX),
            want: u32::try_from(want).unwrap_or(u32::MAX),
        });
    }
    let mut world =
        World::restore(run_dir, port).map_err(|err| store_error(run_dir, &err.to_string()))?;
    let clock = document
        .get("partitions")
        .and_then(|partitions| partitions.get("clock"))
        .cloned()
        .unwrap_or(serde_json::Value::Null);
    if clock.is_object() {
        world
            .apply_checkpoint_clock(&clock)
            .map_err(|err| store_error(run_dir, &err.to_string()))?;
    }
    // 八段配置随档走（`partitions.cfg` 分区）：档内无该分区 ⇒ 恢复不成立，失败出面，
    // 不以空配置兜底（兜底即假恢复——恢复出的世界带着空配置继续跑）。
    let cfg = document
        .get("partitions")
        .and_then(|partitions| partitions.get("cfg"))
        .cloned()
        .unwrap_or(serde_json::Value::Null);
    if !cfg.is_object() {
        return Err(store_error(
            run_dir,
            "断点档缺 cfg 分区：恢复期八段配置随档走，无档即无法恢复",
        ));
    }
    world
        .apply_checkpoint_cfg(&cfg)
        .map_err(|err| store_error(run_dir, &err.to_string()))?;
    Ok(world)
}

/// 中止面：回合中途失败时的「原错误 + 中止原因」。
struct Aborted {
    /// 原错误（继续上抛）。
    error: Refuse,
    /// 中止原因（写 `Type::TurnAbort` 原子）。
    reason: kernel::schema::model::Abort,
    /// 本回合已产出的 eid。
    eids: Vec<i64>,
}

impl Aborted {
    /// 被拒绝（上游拒绝 / 配置不合）：中止原因 `Abort::Rejected`。
    fn rejected(error: Refuse) -> Self {
        Aborted {
            error,
            reason: kernel::schema::model::Abort::Rejected,
            eids: Vec::new(),
        }
    }

    /// 被取消令牌打断：中止原因 `Abort::Interrupted`。
    fn interrupted(error: Refuse) -> Self {
        Aborted {
            error,
            reason: kernel::schema::model::Abort::Interrupted,
            eids: Vec::new(),
        }
    }
}

/// 回合面错误 → 回合主口错误面（crate 级根 `turn::Error` 的唯一变体是 `State(Fault)`）。
fn turn_to_refuse(err: crate::asm::turn::Error) -> Refuse {
    match err {
        crate::asm::turn::Error::State(fault) => Refuse::State(fault),
    }
}

/// 事件类别：计划的行为类别 → L1 `Axis` 六值闭集之一。
fn event_kind(plan: &Plan) -> Axis {
    match plan.kind() {
        crate::asm::turn::Kind::Act => Axis::Act,
        crate::asm::turn::Kind::Speech => Axis::Speech,
    }
}

/// reflect 步：一致性哨兵（纯函数、零 LLM、零副作用）。
///
/// `consistency` 段读不出来 ⇒ 空发现（不冒充判据，`04-世界推演.md:15` 的「失败不折常态」
/// 同口径）；判据本体在 `crate::mech::consistency`，本 crate 只传四个只读输入。
fn reflect(world: &mut World, snapshot: &Snapshot, turn_text: &str) -> Vec<Finding> {
    let Ok(cfg) = snapshot.consistency() else {
        return Vec::new();
    };
    let ctx = consistency::Ctx {
        cfg: &cfg,
        state: world.store.state_mut(),
        space: &world.space,
        worldview: world.worldview.as_ref(),
        clock: Some(&world.clock),
    };
    consistency::check_turn(&world.agents, turn_text, &ctx)
}

/// 成本落账：七键成本行追加到 `run_dir/audit/cost.jsonl`（只落增量）。
///
/// 行键恰七项：`{round, calls_by_task, chars_by_task, degrade_n, judge_ok, judge_failed,
/// budget_spent}`（`04-世界推演.md:268`）。增量口径：与上一行的差（累计面之差）。
async fn write_cost_row(world: &mut World, turn_no: i64) -> Result<(), ()> {
    let Ok(round_no) = u64::try_from(turn_no) else {
        return Err(());
    };
    let counters: &Counters = world.cost();
    let degrade_n = degrade_count(world);
    let mut row = serde_json::Map::new();
    row.insert("round".to_string(), serde_json::Value::from(round_no));
    row.insert(
        "calls_by_task".to_string(),
        serde_json::to_value(&counters.calls_by_task).map_err(|_| ())?,
    );
    row.insert(
        "chars_by_task".to_string(),
        serde_json::to_value(&counters.chars_by_task).map_err(|_| ())?,
    );
    row.insert("degrade_n".to_string(), serde_json::Value::from(degrade_n));
    row.insert(
        "judge_ok".to_string(),
        serde_json::to_value(counters.judge_ok).map_err(|_| ())?,
    );
    row.insert(
        "judge_failed".to_string(),
        serde_json::to_value(counters.judge_failed).map_err(|_| ())?,
    );
    row.insert(
        "budget_spent".to_string(),
        serde_json::to_value(counters.budget_spent).map_err(|_| ())?,
    );
    let mut value = serde_json::Value::Object(row);
    // 增量口径：与上一行的差（只落增量，不重记）。
    let path = cost_path(world.run_dir());
    if let Some(previous) = last_cost_row(&path) {
        value = delta_row(&value, &previous);
    }
    let text = canonical_json(&value).map_err(|_| ())?;
    let line = format!("{text}\n");
    let dir = world.run_dir().join("audit");
    // 阻塞写走 `spawn_blocking`（禁在 async 上下文直接阻塞 IO；禁 `block_on`、禁自建 Runtime）。
    tokio::task::spawn_blocking(move || -> Result<(), ()> {
        fs::create_dir_all(&dir).map_err(|_| ())?;
        use std::io::Write as _;
        let mut file = fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(&path)
            .map_err(|_| ())?;
        file.write_all(line.as_bytes()).map_err(|_| ())?;
        file.flush().map_err(|_| ())?;
        Ok(())
    })
    .await
    .map_err(|_| ())??;
    Ok(())
}

/// 成本台账路径：`run_dir/audit/cost.jsonl`（`04-世界推演.md:268`）。
fn cost_path(run_dir: &Path) -> PathBuf {
    run_dir.join("audit").join("cost.jsonl")
}

/// 汇总既有成本台账各行（增量行还原为累计基准；无行 ⇒ `None`）。
fn last_cost_row(path: &Path) -> Option<serde_json::Value> {
    let text = fs::read_to_string(path).ok()?;
    let mut total = serde_json::Map::new();
    let mut saw_any = false;
    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let Ok(serde_json::Value::Object(map)) = serde_json::from_str::<serde_json::Value>(line)
        else {
            continue;
        };
        saw_any = true;
        for (key, value) in map {
            if key == "round" {
                continue;
            }
            match value {
                serde_json::Value::Number(n) => {
                    let prev = total
                        .get(&key)
                        .and_then(serde_json::Value::as_u64)
                        .unwrap_or(0);
                    let add = n.as_u64().unwrap_or(0);
                    total.insert(key, serde_json::Value::from(prev.saturating_add(add)));
                }
                serde_json::Value::Object(sub) => {
                    let entry = total
                        .entry(key)
                        .or_insert_with(|| serde_json::Value::Object(serde_json::Map::new()));
                    if let Some(acc) = entry.as_object_mut() {
                        for (k, v) in sub {
                            let prev = acc.get(&k).and_then(serde_json::Value::as_u64).unwrap_or(0);
                            let add = v.as_u64().unwrap_or(0);
                            acc.insert(k, serde_json::Value::from(prev.saturating_add(add)));
                        }
                    }
                }
                _ => {}
            }
        }
    }
    saw_any.then_some(serde_json::Value::Object(total))
}

/// 增量口径：`round` 保持当前回合号，其余标量键/映射键对累计基准取差。
fn delta_row(current: &serde_json::Value, previous: &serde_json::Value) -> serde_json::Value {
    let Some(current) = current.as_object() else {
        return current.clone();
    };
    let empty = serde_json::Map::new();
    let previous = previous.as_object().unwrap_or(&empty);
    let mut out = serde_json::Map::new();
    for (key, value) in current {
        if key == "round" {
            out.insert(key.clone(), value.clone());
            continue;
        }
        let prior = previous.get(key);
        let diff = match (value, prior) {
            (serde_json::Value::Object(now), Some(serde_json::Value::Object(before))) => {
                let mut map = serde_json::Map::new();
                for (name, item) in now {
                    let old = before
                        .get(name)
                        .and_then(serde_json::Value::as_u64)
                        .unwrap_or(0);
                    let new = item.as_u64().unwrap_or(0);
                    map.insert(
                        name.clone(),
                        serde_json::Value::from(new.saturating_sub(old)),
                    );
                }
                serde_json::Value::Object(map)
            }
            (serde_json::Value::Number(now), Some(prior)) => {
                let old = prior.as_u64().unwrap_or(0);
                serde_json::Value::from(now.as_u64().unwrap_or(0).saturating_sub(old))
            }
            _ => value.clone(),
        };
        out.insert(key.clone(), diff);
    }
    serde_json::Value::Object(out)
}

/// 降级笔数：世界域降级账本里 `degrade` 命名空间的计数合计。
fn degrade_count(world: &World) -> u64 {
    let mut total = 0_u64;
    for ((namespace, _kind), count) in world.sink().counts() {
        if *namespace == kernel::schema::port::Ns::Degrade.as_str() {
            total = total.saturating_add(*count);
        }
    }
    total
}

/// 读断点档：取快照器目录（`<run_dir 名>_snapshot`）内最新的
/// `checkpoint-<generation>-<round>.json`。
///
/// 目录与档名前缀都取**写侧口径**（`kernel::store::checkpoint` 的落盘面：
/// `meta.json` + `checkpoint-<gen>-<round>.json`，落在 `Checkpointer::new` 给的目录里）。
/// 读写两侧必须同一口径——写侧落 `<run_dir>_snapshot/checkpoint-*.json`、读侧却去
/// `run_dir` 找 `snapshot-*.json`，则写出的档永远读不回来（E24 写读不闭合）。
fn read_checkpoint(run_dir: &Path) -> Result<serde_json::Value, Rewind> {
    let dir = crate::asm::world::snapshot_dir(run_dir);
    let entries = fs::read_dir(&dir).map_err(|_| Rewind::MissingCheckpoint)?;
    let mut best: Option<(i64, i64, PathBuf)> = None;
    for entry in entries.flatten() {
        let raw = entry.file_name();
        let Some(raw) = raw.to_str() else {
            continue;
        };
        let Some(rest) = raw
            .strip_prefix("checkpoint-")
            .and_then(|rest| rest.strip_suffix(".json"))
        else {
            continue;
        };
        let Some((generation, round)) = rest.split_once('-') else {
            continue;
        };
        let (Ok(generation), Ok(round)) = (generation.parse::<i64>(), round.parse::<i64>()) else {
            continue;
        };
        let candidate = (generation, round, entry.path());
        if best
            .as_ref()
            .is_none_or(|current| (generation, round) > (current.0, current.1))
        {
            best = Some(candidate);
        }
    }
    let Some((_, _, path)) = best else {
        return Err(Rewind::MissingCheckpoint);
    };
    let text = fs::read_to_string(&path).map_err(|_| Rewind::MissingCheckpoint)?;
    serde_json::from_str(&text).map_err(|_| Rewind::MissingCheckpoint)
}

/// 落盘 / 流件失败的折面：`kernel::store::Error`（crate 级错误根，`Fs` 变体承载 IO 面）。
fn store_error(path: &Path, message: &str) -> Rewind {
    Rewind::Store(kernel::store::Error::Fs(kernel::schema::fsio::Error::Io {
        path: path.to_path_buf(),
        source: std::io::Error::other(message.to_string()),
    }))
}
