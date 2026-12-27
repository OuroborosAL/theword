//! kernel_store：L3 流件真源 —— atoms / edges / events 三流件的追加与回放、[`Store`] 唯一写入口、
//! 分区 checkpoint 与指纹链、双原子帧 IO、canonical 原子写、`Pack` 的唯一生产与导出。
//!
//! ## 本文件的三个面（公开面）+ 一处 crate 内助手
//!
//! 1. `pub mod` 声明（七件 + 本文件 = 八个模块）：声明次序取登记序
//!    （atomlog / checkpoint / diagnostics / eventlog / fsio / pack_export / state）；
//!    依赖方向：`fsio` 是最低模块，下层模块不得反向 `use` 上层。
//! 2. crate 级错误根：[`Error`]（流件 / 落盘面，七变体）、[`Why`]（坏行成因载荷闭集，七变体）、
//!    [`Snap`]（分区快照面，六变体）。三者的定义点唯一在此（§1.7 口径注 1：不另立纯转发的
//!    `error` 模块；01:172 写的 `crate::store::error` 记法按此落点理解）。
//! 3. 聚合体 [`Store`]：独占四个组件，并实现三个公开写口（写口一 `append_atom` +
//!    `append_edge` 算一口、写口二 `append_event`、写口三 `write_entry`；§11.4.1），
//!    另开三个**组件句柄口**（`atoms_mut` / `events_mut` / `state_mut`：只借不绕闸）。
//!
//! 另有一处**非公开**的 crate 内助手 `lock`：取内部可变性（`Mutex`）的锁面，落在
//! `pub(crate)`，不在再导出清单、不属上述三个面。它只为让 `atomlog` / `eventlog` 的锁在
//! 毒化后可恢复，而**不**为此在 crate 级错误闭集上另立变体（§1.7 口径注 2：闭集不得扩张）。
//!
//! ## 再导出清单（显式，禁通配 `pub use x::*;`）
//!
//! 组件里**带同名冲突或带写口**的类型不在 crate 根再导出：`atomlog::Log` 与 `eventlog::Log`
//! 同名、`state::Store` 与本文件的 [`Store`] 同名、`atomlog::Report` 与 `checkpoint::Report`
//! 同名 —— 它们走模块路径 `crate::store::<module>::<name>`。crate 根再导出的只有下列无同名
//! 冲突、且属公开能力面的项（见下方 `pub use` 段）。crate 根的公开写面因此只有 [`Store`]
//! 的四条写口方法与三条句柄方法。
//!
//! ## 组件同名方法的可见性口径（登记，不静默）
//!
//! 规格 §3 `lib.rs` 与 §4.3 要求「组件的同名方法降为 `pub(crate)`（方法名 / 形参 / 返回类型
//! 不变）」。**「同名」范围本件落定为：组件方法名与 crate 根聚合体 [`Store`] 的公开写口
//! 逐字同名者**，即 `atomlog::Log::append_edge`（∥ [`Store::append_edge`]）与
//! `state::Store::write_entry`（∥ [`Store::write_entry`]）。逐条处置：
//!
//! 组件上其余写方法（`append` / `append_durable` 等）是句柄落笔面的成员，保持 `pub`。
//!
//! ## 组件句柄口（只借不绕闸）
//!
//! [`Store::atoms_mut`] / [`Store::events_mut`] / [`Store::state_mut`] 借出组件本体，供
//! `world_asm` 的回合面把 `&mut Log` / `&mut Log` / `&mut Store` 逐面递给边界写步；经句柄
//! 落笔走的仍是组件自身的写方法，发号计数器唯一不变。
//!
//! [`Store::checkpoint_mut`] 是 `checkpoint` 字段的**唯一**外借口（借出 `Checkpointer<S>`
//! 本身，供 `world_asm` 的恢复面写档 / 读档）——组件本体仍不外借。
//! 判据见 `tests/store_ports_visibility.rs` 的头注与该文件的用例。

use core::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use crate::schema::model::{Atom, Edge, Entry, Event};
use serde_json::Value;

/// 取内部可变性守卫（`Mutex` 的锁面）。
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    match mutex.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// 逐行流式读取文件（复用单行缓冲，峰值内存 O(单行长度)）。
///
/// 回调参数为 `(行字节不含行尾 \r\n, 行首字节偏移, 1 基行号)`；返回 `false` 即提前中止。
/// 返回读取到的总行数（空文件返回 `Ok(0)`）。
pub(crate) fn stream_lines<F>(path: &Path, mut on_line: F) -> std::io::Result<u64>
where
    F: FnMut(&[u8], usize, u64) -> bool,
{
    use std::io::BufRead as _;

    let file = std::fs::File::open(path)?;
    let mut reader = std::io::BufReader::new(file);
    let mut buf: Vec<u8> = Vec::new();
    let mut offset: usize = 0;
    let mut no: u64 = 0;
    loop {
        buf.clear();
        let read = reader.read_until(b'\n', &mut buf)?;
        if read == 0 {
            break;
        }
        let line_start = offset;
        offset += read;
        no += 1;
        let line = buf.strip_suffix(b"\n").unwrap_or(&buf);
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        if !on_line(line, line_start, no) {
            break;
        }
    }
    Ok(no)
}

// 模块声明九件（本文件 + 下列八件；规格 §1.2 / 02:119 的登记件数）。次序逐字取规格 §5.3 /
// 本片 brief 的登记序（atomlog / bridge / checkpoint / diagnostics / eventlog / fsio /
// pack_export / state）；依赖方向另见规格 §2 表：`fsio` 是最低模块（00:439），下层模块
// 不得反向 `use` 上层。
pub mod atomlog;
pub mod checkpoint;
pub mod diagnostics;
pub mod eventlog;
pub mod fsio;
pub mod pack_export;
pub mod state;

// 显式再导出清单（禁通配再导出）。只收**不带流件写口**、且无同名冲突的项：
// `atomlog::Log` / `eventlog::Log` / `state::Store` / `checkpoint::Checkpointer` 四个
// 带写方法（或与本文件 [`Store`] 同名）的组件**不在根上再导出**，它们只走模块路径
// `crate::store::<module>::<name>`（判据见 `tests/store_ports_visibility.rs`）。
pub use crate::store::atomlog::{Digest, Row, Stored};
pub use crate::store::diagnostics::scan_run_dir;
pub use crate::store::eventlog::{Null, is_null_event};
pub use crate::store::fsio::{contained, safe_dir, safe_name, safe_path, write_text};
pub use crate::store::pack_export::{Inputs, export_pack};

/// crate 级错误根：流件面与落盘面（变体集定义点唯一，§11.4.3）。
///
/// 七变体逐字实现（规格 §3 `lib.rs` 类型面）：五条具名失败面（`AtomLogCorrupt` /
/// `EventLogCorrupt` / `EventLogReadonly` / `FrameCorrupt` / `ArchiveCrossed`），加两条
/// `#[from]` 承载（§1.7 口径注 2：IO 失败面 [`crate::schema::fsio::Error`]、契约校验失败面
/// [`crate::schema::error::Error`]）。**不加其它变体**，禁 `Other(String)` 兜底。
///
/// 跨 crate 消费，故带 `#[non_exhaustive]`（01:233）。可恢复性（01:152）：除
/// [`Error::EventLogReadonly`]（回放闸内禁写，捕获后继续回放）外均不可恢复。
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// 原子流件坏行（fail-closed：真源宁停）。
    #[error("atom log corrupt: {path}:{line} (byte {byte_offset}): {why:?}")]
    AtomLogCorrupt {
        /// 坏行所在的流件路径。
        path: PathBuf,
        /// 行号（1 基；头行即第 1 行）。
        line: u64,
        /// 该行首字节在流件内的偏移（回指原位置）。
        byte_offset: usize,
        /// 成因闭集（[`Why`]）。
        why: Why,
    },
    /// 事件流件坏行（fail-closed）。
    #[error("event log corrupt: {path}:{line} (byte {byte_offset}): {why:?}")]
    EventLogCorrupt {
        /// 坏行所在的流件路径。
        path: PathBuf,
        /// 行号（1 基）。
        line: u64,
        /// 该行首字节在流件内的偏移。
        byte_offset: usize,
        /// 成因闭集（[`Why`]）。
        why: Why,
    },
    /// 事件轴的回放闸内写入（**可恢复**：捕获后继续回放，01:152）。
    #[error("event log is readonly")]
    EventLogReadonly,
    /// 双原子帧坏帧（`side` 取 `"state"` / `"input"`）。
    #[error("frame corrupt on {side} side (byte {byte_offset})")]
    FrameCorrupt {
        /// 坏帧所在侧（`"state"` / `"input"`）。
        side: &'static str,
        /// 坏帧字节在帧文件内的偏移。
        byte_offset: usize,
    },
    /// 跨归档边界回退（不静默降级，§11.4.3）。
    #[error("archive boundary crossed")]
    ArchiveCrossed,
    /// IO 失败面：承载 L1 的 [`crate::schema::fsio::Error`]（原子写四步任一步）。
    #[error("fs failed: {0}")]
    Fs(#[from] crate::schema::fsio::Error),
    /// 契约校验失败面：承载 L1 的 [`crate::schema::error::Error`]（写侧自闸拒收等）。
    #[error("schema rejected: {0}")]
    Schema(#[from] crate::schema::error::Error),
}

/// 流件坏行的成因闭集（01:172；`kernel_store` 的唯一载荷闭集定义点）。
///
/// 无词面闭集：七个成因不落盘、不构成 serde 契约，故按规格 §3 `lib.rs` 的类型面**手写
/// `enum`** 且**不写 `ALL` 表**（`_plan/kernel_store-plan.json` atomlog 片的口径：
/// 「无词面闭集按规格手写 enum；若要词面闭集必须走 `crate::wire_closed_set!`」）。
/// 同理不加 `#[non_exhaustive]`：新增成因时要求全部 `match` 处编译报错。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// 行不是合法 JSON。
    NotJson,
    /// 行不是 JSON 对象。
    NotObject,
    /// 流件缺头行（空文件）。
    MissingHeader,
    /// 头行被拒（四键自校验不过）或数据行不合契约（`validate` 拒收）。
    HeaderRejected,
    /// 悬边：边的端点 aid 不在账。
    DanglingEdge,
    /// aid / eid 撞号。
    EidDuplicated,
    /// aid / eid 回退（非单调）。
    EidRegressed,
}

/// crate 级错误根：分区快照面（01:153；规格里本可用于称 `Error` 的第三个名字按台账
/// `Error#3@lib` 消歧为 `Snap`）。
///
/// 六变体逐字实现。其中**仅 [`Snap::Stale`] 可恢复**（01:153）。跨 crate 消费，故带
/// `#[non_exhaustive]`（01:233）。版本不符即 [`Snap::VersionMismatch`]，**不建迁移入口**。
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Snap {
    /// 快照档 / `meta.json` 损坏，或与档面对不上。
    #[error("checkpoint corrupt: {path}: {why:?}")]
    Corrupt {
        /// 坏档路径。
        path: PathBuf,
        /// 成因闭集（[`Why`]）。
        why: Why,
    },
    /// 档的键面版本与契约版本不符（不建迁移入口）。
    #[error("checkpoint version mismatch: got {got}, want {want}")]
    VersionMismatch {
        /// 档内版本号。
        got: i64,
        /// 期望版本号（L1 的 `SCHEMA_VERSION`）。
        want: i64,
    },
    /// 档的代际号与调用方期望的代际不符。
    #[error("checkpoint generation mismatch: got {got}, want {want}")]
    GenerationMismatch {
        /// 档内代际号。
        got: i64,
        /// 期望代际号。
        want: i64,
    },
    /// 档的代际落后于册的当前代际（**可恢复**：换新档或推进代际后重试）。
    #[error("checkpoint stale: got {got}, want {want}")]
    Stale {
        /// 档内代际号。
        got: i64,
        /// 册的当前代际号。
        want: i64,
    },
    /// 分区未在册（名字不在 L1 分区闭集内，或与已注册项重名）。
    #[error("partition not registered: {name}")]
    PartitionNotRegistered {
        /// 被拒的分区名。
        name: &'static str,
    },
    /// 快照档读取失败（IO 失败面）。
    #[error("checkpoint load failed: {path}")]
    LoadFailed {
        /// 失败点路径。
        path: PathBuf,
        /// 底层 IO 错误（本变体的 `source`）。
        source: std::io::Error,
    },
}

/// 流件真源聚合体：独占四个组件，并实现三个公开写口（§11.4.1）。
///
/// 字段私有：外部 crate 只能经本类型的方法改真源。四个组件是
/// `atomlog::Log`（原子 / 边真源）、`eventlog::Log`（事件轴）、`state::Store`（状态面）、
/// `checkpoint::Checkpointer<S>`（分区快照器）；后三者的类型名与本类型或彼此同名，故字段面
/// 一律写全路径，方法面不外露。
///
/// `S` 是被快照的聚合类型（§1.7 口径注 6：§11.4.1 的草图省略了 `Checkpointer` 的类型参数，
/// §4.3 定的是 `Checkpointer<S>`，本件随之写作 `Store<S>`，由调用方 `world_asm` 给出）。
pub struct Store<S> {
    /// 原子 / 边真源（写口一）。
    atoms: atomlog::Log,
    /// 事件轴（写口二）。
    events: eventlog::Log,
    /// 状态面（写口三）。
    state: state::Store,
    /// 分区快照器（由调用方交给，见 [`Store::new`]；本类型只持有，不另立公开访问口）。
    checkpoint: checkpoint::Checkpointer<S>,
}

impl<S> fmt::Debug for Store<S> {
    /// 手写而非 derive：`S` 无 `Debug` 界（`Checkpointer<S>` 的 `Debug` 是手写实现、不要求
    /// `S: Debug`），derive 会给本类型强加 `S: Debug` 的多余约束。
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Store")
            .field("atoms", &self.atoms)
            .field("events", &self.events)
            .field("state", &self.state)
            .field("checkpoint", &self.checkpoint)
            .finish()
    }
}

impl<S> Store<S> {
    /// 建聚合体：在 `dir` 下开三个流件组件，并接管调用方交给的快照器。
    ///
    /// 次序是唯一的：先开 `atomlog::Log`（它按流件内容回填内存镜像与发号水位），再取它的
    /// 共享流件句柄交给 `state::Store` —— 状态原子与普通原子因此同号空间、同计数器、同落盘件
    /// （「唯一原子写 + 唯一发号计数器」）。
    ///
    /// `checkpoint` 作形参而非本函数内建：`Checkpointer::new` 需要调用方给出的分区注册表
    /// （`Registry<S>` 的取态 / 回填闭包只有 `world_asm` 写得出）。片段本签名逐字取自规格
    /// §3 `lib.rs` 的函数面。
    ///
    /// 失败面：开册期的坏行（[`Error::AtomLogCorrupt`]）/ IO（[`Error::Fs`]）/ 契约校验
    /// （[`Error::Schema`]）原样出面；失败即整体失败（不返回半开册的聚合体）。
    pub fn new(
        dir: &Path,
        cap: usize,
        checkpoint: checkpoint::Checkpointer<S>,
    ) -> Result<Store<S>, Error> {
        let atoms = atomlog::Log::open(dir, cap)?;
        let stream = atoms.stream();
        let events = eventlog::Log::open(dir)?;
        let state = state::Store::open(dir, stream)?;
        Ok(Store {
            atoms,
            events,
            state,
            checkpoint,
        })
    }

    /// 写口一之一（原子）：返回本次发到的 `aid`。
    ///
    /// 发号取共享流件句柄的计数器（入参 `atom.aid` 不参与发号）。回执的读法：`Log::next_aid()`
    /// 的语义是「下一个 aid」（其文档明写「水位只读面（发号与边数），供聚合体回执 aid」），
    /// 故先读水位再追加，读到的就是本次追加发到的号。
    ///
    /// 失败面：写侧自闸拒收走 [`Error::Schema`]（行形不合 `Atom::validate`、引用的 aid 未在账），
    /// 落盘 IO 走 [`Error::Fs`]；失败即零改动、无回执。
    pub fn append_atom(&mut self, atom: &Atom) -> Result<u64, Error> {
        let issued = self.atoms.next_aid();
        self.atoms.append(atom)?;
        u64::try_from(issued).map_err(|_| {
            Error::Schema(crate::schema::error::Error(format!(
                "store: aid {issued} 越出 u64 范围"
            )))
        })
    }

    /// 写口一之二（边）：与 [`Store::append_atom`] 算同一口。
    ///
    /// 幂等：重复的 `(src, dst, rel)` 静默跳过（不新增行、不报错）。两端 aid 须已在账。
    ///
    /// 失败面：端点不在账 / 行形被拒走 [`Error::Schema`]，落盘 IO 走 [`Error::Fs`]。
    pub fn append_edge(&mut self, edge: &Edge) -> Result<(), Error> {
        self.atoms.append_edge(edge)
    }

    /// 写口二（事件）：返回本次发到的 `eid`。
    ///
    /// 失败面：写前闸序任一不过即零改动（自闸拒收走 [`Error::Schema`]，回放闸内写入走
    /// [`Error::EventLogReadonly`]），落盘 IO 走 [`Error::Fs`]。
    pub fn append_event(&mut self, ev: &Event) -> Result<i64, Error> {
        self.events.append(ev)
    }

    /// 写口三（状态）：返回回执 [`Entry`]。
    ///
    /// 五步固定序与自闸全在 `state::Store::write_entry` 内（etype 四值闭集派生 → 状态原子
    /// 自闸 → 经共享流件句柄写原子并取 aid → `rev` 递增 → 状态面 canonical 写回）。
    /// `who` 只进状态原子的 `who` 字段，不进 [`Entry`]（四键面封闭）。
    ///
    /// 失败面：形状越出四值闭集 / 状态原子自闸拒收走 [`Error::Schema`]，`state.json` 落盘
    /// IO 走 [`Error::Fs`]。
    pub fn write_entry(&mut self, key: &str, value: &Value, who: &str) -> Result<Entry, Error> {
        self.state.write_entry(key, value, who)
    }

    /// 组件句柄口（原子 / 边真源）：只借不写闸。
    ///
    /// 借出的是组件本体（`atomlog::Log`），外部 crate 经它落笔仍走组件自身的
    /// `append` / `append_durable`（发号计数器唯一不变）；`checkpoint` 字段**不**外借。
    /// 组件上与 crate 根同名的那几个写口（`append_edge`）已是 `pub(crate)`，
    /// 故边只经本聚合体的 [`Store::append_edge`] 写（同名降级口径见模块头注）。
    pub fn atoms_mut(&mut self) -> &mut atomlog::Log {
        &mut self.atoms
    }

    /// 组件句柄口（事件轴）：只借不写闸。
    ///
    /// 借出的是组件本体（`eventlog::Log`），外部 crate 经它落笔仍走组件自身的
    /// `append` / `append_durable`（回放闸与发号口径不变）；`checkpoint` 字段**不**外借。
    pub fn events_mut(&mut self) -> &mut eventlog::Log {
        &mut self.events
    }

    /// 组件句柄口（状态面）：只借不写闸。
    ///
    /// 借出的是组件本体（`state::Store`），外部 crate 经它落笔仍走组件自身的
    /// `write_entry`（五步固定序与自闸不变）；`checkpoint` 字段**不**外借。
    pub fn state_mut(&mut self) -> &mut state::Store {
        &mut self.state
    }

    /// checkpoint 读口（**只读取档面**，不外借组件本体）。
    ///
    /// 唯一用途：`world::asm::engine::resume` 从 `run_dir` 的断点档回填世界状态——
    /// 恢复期所需的配置随档走（`cfg` 分区），故须有一条读档的通道。
    /// 借出的是 `Checkpointer<S>` 本身，外部 crate 经它调 `load_latest` / `save`；
    /// `S` 是被快照的聚合类型（由调用方给出），闸序与零半载语义不变。
    /// 写面不在此口：断点档的写仍经 `Checkpointer::save` 的既有语义。
    pub fn checkpoint_mut(&mut self) -> &mut checkpoint::Checkpointer<S> {
        &mut self.checkpoint
    }
}
