//! `Pack` 的**唯一**生产与导出：产出素材包并原子写到 `<run_dir>/material_pack.json`。
//!
//! 收口三条：
//!
//! 失败面只有两条（§1.7 口径注 2，不新增变体）：
//!
//! - `Error::Schema`：契约校验面（十三闸任一条不通过、状态面自闸不通过、装配入参越界）。
//!   闸诊断文本进载荷（`crate::schema::error::Error` 是 newtype String，诊断文本即载荷）。
//! - `Error::Fs`：落盘 IO 面（经 `crate::store::fsio::write_text` 出面）。
//!
//! **截断不是失败面**：`per_turn` 截断时 `pack.index.truncated == true`，且降级账本收到
//! 恰一条 `Kind::MaterialPackTailTruncated`（note 串固定 `material_pack.tail_truncated`）；
//! `per_turn = None` 时 `truncated == false` 且无该记账。

#![forbid(unsafe_code)]

use core::fmt::Write as _;
use std::num::NonZeroU32;
use std::path::Path;

use crate::schema::consts::{Domain, Model, SCHEMA_VERSION};
use crate::schema::material_pack::{Authority, Index, Pack, Row, Slot, project_log_tail};
use crate::schema::model::{Atom, Edge, Event, Snapshot, When};
use crate::schema::port::{Ctx, Kind, Sink};
use crate::schema::tuning::HOURS_PER_DAY;
use crate::schema::value::canonical_json;
use serde_json::Value;

use crate::store::Error;

/// 素材包档名（落点固定在 `Inputs::run_dir` 之下；规格 §11.4.8）。
const PACK_FILE: &str = "material_pack.json";

/// 尾部截断记账的 note 串（固定；规格 §11.4.8 / §3 `pack_export.rs`）。
const TRUNCATED_NOTE: &str = "material_pack.tail_truncated";

/// 素材导出所需的只读入参，由调用方（`world_asm`）从 `World` 借用后组装。
///
/// 每个字段都是共享借用（`&'a ..`）⇒ 只读性由类型层保证：本模块的签名里没有 `&mut S`、
/// 也没有任何 `&mut` 形参，唯一的 `&mut` 是降级账本 `sink`。
///
/// `kernel_store` 不认识 `World` 类型（`World` 属 L4，本 crate 对它无依赖边，见 §1.4 禁用），
/// 依赖方向由借用聚合 `Inputs<'_>` 承担。
#[derive(Clone, Copy, Debug)]
pub struct Inputs<'a> {
    /// 本次运行目录（素材包落点：`<run_dir>/material_pack.json`）。
    pub run_dir: &'a Path,
    /// 事件面（events 流件的内存面）。
    pub events: &'a [Event],
    /// 原子面（atoms 流件的内存面）。
    pub atoms: &'a [Atom],
    /// 边面（edges 流件的内存面）。
    pub edges: &'a [Edge],
    /// 世界状态面（`Snapshot`）。
    pub world_state: &'a Snapshot,
    /// 角色行面（16 键角色行；L1 `crate::schema::material_pack::Row`）。
    pub agent_rows: &'a [Row],
}

/// 产出素材包并原子写到 `inputs.run_dir` 下的 `material_pack.json`。
///
/// 内部顺序固定（§11.4.8 与 `04-世界推演.md` §7.10「导出流程」）：
/// 重放 `Snapshot` → `project_log_tail(events, per_turn)` → 算 `contract_digest` /
/// `material_digest` → 自跑 L1 `Pack::validate`（十三闸）→ canonical 原子写
/// （`crate::store::fsio::write_text`，`durable = true`）。
///
/// 两枚指纹由 L1 的 [`Pack::new`] 算出（生产方与校验方同一份实现，闸 3 / 闸 4 不可能分叉）；
/// 本件不自写第二份指纹算法。
///
/// 返回的 `pack` 与写进文件的是**同一份值**（先写后返回同一 `Pack`）。
///
/// 失败面：`Error::Schema`（十三闸任一条不通过 / 状态面自闸不通过）与 `Error::Fs`（落盘 IO）。
/// 截断不是失败面：截断时 `pack.index().truncated == true` 且降级账本收到一条
/// `Kind::MaterialPackTailTruncated` 记账。
pub fn export_pack(
    inputs: Inputs<'_>,
    per_turn: Option<NonZeroU32>,
    sink: &mut dyn Sink,
) -> Result<Pack, Error> {
    export_pack_with_day(inputs, per_turn, None, sink)
}

/// 产出素材包（带显式世界日序 `day`）并原子写到 `inputs.run_dir` 下的 `material_pack.json`。
///
/// 保持 [`Inputs`] 字段面冻结（避免破坏既有字面量构造方）；当世界日序已知时传 `Some(day)`，
/// 否则传 `None`（保持诚实缺席，不编造 `0`）。
pub fn export_pack_with_day(
    inputs: Inputs<'_>,
    per_turn: Option<NonZeroU32>,
    day: Option<u32>,
    sink: &mut dyn Sink,
) -> Result<Pack, Error> {
    // ① 重放 Snapshot：先把活钟条目盖到克隆快照上，再自闸（闸 8 的同源判据，
    //    提前 fail-closed：不过则零写入）。调用方即使递来开仓时的冻结 `turn = 0`，
    //    只要 `entries["clock"]` 已写下提交后的活钟，导出就跟活钟走。
    let mut snapshot = inputs.world_state.clone();
    let live = overlay_live_clock(&mut snapshot)?;
    snapshot
        .validate()
        .map_err(|err| schema_error("world_state", &err))?;
    refuse_events_past_clock(inputs.events, snapshot.turn)?;
    let day = resolve_export_day(day, live.as_ref().and_then(|clock| clock.day))?;

    // ② 事件投影：`log_tail` 的唯一真源（L1 `project_log_tail`，本件不写第二份投影）。
    let log_tail = project_log_tail(inputs.events, per_turn);

    // ③ 索引面（闸 12 的判据基准：四个计数 + 回合数 + 截断标记）。
    let index = build_index(&inputs, per_turn, &log_tail)?;

    // ④ 装配：两枚指纹由 L1 的 `Pack::new` 算出（单源）。
    let pack = Pack::new(
        SCHEMA_VERSION,
        Authority::Simulation,
        When {
            turn: snapshot.turn,
            hour: snapshot.hour,
            tick: snapshot.tick,
            day,
        },
        snapshot,
        inputs.agent_rows.to_vec(),
        inputs.events.to_vec(),
        inputs.edges.to_vec(),
        inputs.atoms.to_vec(),
        log_tail,
        index,
    )
    .map_err(|err| schema_error("pack_new", &err))?;

    // ⑤ 重放快照（L1 单源：`Pack::replay_world_state` 复核状态面与钟的同步面）。
    pack.replay_world_state()
        .map_err(|err| schema_error("replay_world_state", &err))?;

    // ⑥ 十三闸自跑（L1 `Pack::validate`；本件不自写第二份闸）。
    pack.validate()
        .map_err(|err| schema_error("validate", &err))?;

    // ⑦ canonical 原子写（durable）：字节序只经 `crate::schema::value::canonical_json`，
    //    写盘只经 `crate::store::fsio::write_text`（世界域唯一落盘薄壳）。
    let value = serde_json::to_value(&pack).map_err(|err| schema_error("serialize", &err))?;
    let text = canonical_json(&value).map_err(|err| schema_error("canonical_json", &err))?;
    let path = inputs.run_dir.join(PACK_FILE);
    crate::store::fsio::write_text(&path, &text, true, &mut *sink)?;

    // ⑧ 截断记账：截断不是失败面（降级账本记一条，主链仍 `Ok`）。
    //    记账排在落盘之后——被拒的导出不留截断账（重试不会双记）。
    if pack.index().truncated {
        sink.degrade(
            Kind::MaterialPackTailTruncated,
            pack_ctx(inputs.run_dir),
            TRUNCATED_NOTE,
        );
    }

    Ok(pack)
}

/// 索引面（13 键）：四个计数 + 去重回合数 + 起止回合 / 事件号 + 截断标记 + 两张读面。
///
/// 判据与 L1 闸 12 同口径：`n_*` 对四张内容行面；`n_turns` 对素材里的**去重回合数**
/// （截断时 `log_tail` 更短 ⇒ `truncated == true`）。
///
/// 起止回合取**投影出的槽**的回合区间（落进素材包的回合面）；事件起止号取全量事件的
/// 最小 / 最大 eid（事件面是全量，投影只作用于 `log_tail`）。
fn build_index(
    inputs: &Inputs<'_>,
    per_turn: Option<NonZeroU32>,
    log_tail: &[Slot],
) -> Result<Index, Error> {
    let n_agents = u32::try_from(inputs.agent_rows.len())
        .map_err(|err| schema_error("index.n_agents", &err))?;
    let n_events =
        u32::try_from(inputs.events.len()).map_err(|err| schema_error("index.n_events", &err))?;
    let n_edges =
        u32::try_from(inputs.edges.len()).map_err(|err| schema_error("index.n_edges", &err))?;
    let n_atoms =
        u32::try_from(inputs.atoms.len()).map_err(|err| schema_error("index.n_atoms", &err))?;

    // 去重回合数：排序去重后计数（与 L1 闸 12 的 `distinct_turns` 同口径）。
    let mut turns: Vec<i64> = inputs.events.iter().map(|event| event.when.turn).collect();
    turns.sort_unstable();
    turns.dedup();
    let n_turns = u32::try_from(turns.len()).map_err(|err| schema_error("index.n_turns", &err))?;

    // 起止回合：投影出的槽的回合区间（槽按回合升序）。
    let turn_from = log_tail.first().map_or(0, |slot| slot.turn);
    let turn_to = log_tail.last().map_or(0, |slot| slot.turn);

    let eid_from = inputs
        .events
        .iter()
        .map(|event| event.eid)
        .min()
        .unwrap_or(0);
    let eid_to = inputs
        .events
        .iter()
        .map(|event| event.eid)
        .max()
        .unwrap_or(0);

    // 截断标记：去重回合数多于投影出的槽数 ⇒ 尾部被截断（闸 12 的判据）。
    let truncated = usize::try_from(n_turns).unwrap_or(usize::MAX) > log_tail.len();

    Ok(Index {
        n_agents,
        n_events,
        n_edges,
        n_atoms,
        n_turns,
        turn_from,
        turn_to,
        eid_from,
        eid_to,
        per_turn,
        truncated,
        // 投影丢失面：生产侧不丢字段（角色行逐键装配），恒空。
        unmapped: Vec::new(),
        // 读面报告：生产侧不读盘（三流件内存面由调用方给），读面报告由消费侧产生，恒空。
        read_reports: Vec::new(),
    })
}

/// 降级记账用的 ctx。
///
/// 口径说明：`run_dir` 取素材包所在目录（账本落盘时能看出是哪一次运行留下的）。
fn pack_ctx<'a>(run_dir: &'a Path) -> Ctx<'a> {
    Ctx {
        kind: Model::JudgeClassify,
        domain: Domain::Storygen,
        run_dir: Some(run_dir),
    }
}

/// 活钟条目解析结果：快照五键没有 `day`，日序只从这条目或调用方来。
#[derive(Debug)]
struct LiveClock {
    /// 世界日序；条目未给则缺席。
    day: Option<u32>,
}

/// 若 `world_state.entries["clock"]` 存在，把它的 `turn` / `hour` / `tick` 盖到快照上。
///
/// 条目缺席：保持调用方快照（测试夹具与尚未提交回合的仓）。条目在但形状不合法：
/// fail-closed，不带着坏钟继续导出。
fn overlay_live_clock(snapshot: &mut Snapshot) -> Result<Option<LiveClock>, Error> {
    let Some(entry) = snapshot.entries.get("clock") else {
        return Ok(None);
    };
    let Some(map) = entry.value.as_object() else {
        return Err(schema_error("entries.clock", &"clock entry must be a map"));
    };
    let Some(turn) = map.get("turn").and_then(Value::as_i64) else {
        return Err(schema_error("entries.clock", &"clock.turn missing"));
    };
    if turn < 0 {
        return Err(schema_error("entries.clock", &"clock.turn must be >= 0"));
    }
    let hour = match map.get("hour") {
        None | Some(Value::Null) => None,
        Some(value) => {
            let Some(hour) = value.as_f64() else {
                return Err(schema_error(
                    "entries.clock",
                    &"clock.hour must be a number",
                ));
            };
            if !(0.0..=HOURS_PER_DAY).contains(&hour) {
                return Err(schema_error("entries.clock", &"clock.hour out of range"));
            }
            Some(hour)
        }
    };
    let tick = match map.get("tick") {
        None => 0,
        Some(value) => {
            let Some(tick) = value.as_i64() else {
                return Err(schema_error(
                    "entries.clock",
                    &"clock.tick must be an integer",
                ));
            };
            if tick < 0 {
                return Err(schema_error("entries.clock", &"clock.tick must be >= 0"));
            }
            tick
        }
    };
    let day = match map.get("day") {
        None | Some(Value::Null) => None,
        Some(value) => {
            let Some(raw) = value.as_u64() else {
                return Err(schema_error(
                    "entries.clock",
                    &"clock.day must be an integer",
                ));
            };
            Some(u32::try_from(raw).map_err(|err| schema_error("entries.clock", &err))?)
        }
    };
    snapshot.turn = turn;
    snapshot.hour = hour;
    snapshot.tick = tick;
    Ok(Some(LiveClock { day }))
}

/// 事件回合不得越过装配钟：提交后活钟是 `next_turn`，事件面停在本拍 `turn`，故只禁超前。
fn refuse_events_past_clock(events: &[Event], clock_turn: i64) -> Result<(), Error> {
    if let Some(max_turn) = events.iter().map(|event| event.when.turn).max()
        && max_turn > clock_turn
    {
        return Err(schema_error(
            "clock.turn",
            &format!("event turn {max_turn} exceeds clock turn {clock_turn}"),
        ));
    }
    Ok(())
}

/// 调用方未给日序时，从活钟条目取；两边都给出且不一致则 fail-closed。
fn resolve_export_day(caller: Option<u32>, persisted: Option<u32>) -> Result<Option<u32>, Error> {
    match (caller, persisted) {
        (Some(left), Some(right)) if left != right => Err(schema_error(
            "clock.day",
            &format!("caller day {left} disagrees with entries.clock.day {right}"),
        )),
        (Some(day), _) | (None, Some(day)) => Ok(Some(day)),
        (None, None) => Ok(None),
    }
}

/// 闸诊断文本 → crate 根错误根的契约校验面（`Error::Schema`）。
///
/// 契约错误根是 newtype（`crate::schema::error::Error(String)`），故诊断文本即载荷：
/// 本函数把「失败点 + 闸诊断文本」拼成一条可读的载荷。
fn schema_error(context: &str, err: &dyn std::fmt::Display) -> Error {
    let mut text = String::with_capacity(context.len() + 48);
    let _ = write!(text, "pack_export: {context}: {err}");
    Error::Schema(crate::schema::error::Error(text))
}
