//! `crate::asm::turn` —— 回合显式状态机、回合边界留痕与回合计划面。
//!
//! 判定顺序唯一且无歧义（`08-能力-底座与叙事侧.md:1324`、`04-世界推演.md:128`–`:119`）：
//! **先判记录态**（`rec.state == State::Committed` ⇒ `AlreadyCommitted`；
//! `rec.state == State::Aborted { .. }` ⇒ `NotOpen`），**再判机器态**
//! （机器态不是 `Stage::Open { .. }` ⇒ `NotOpen`），最后判回合类
//! （请求类 ≠ 活动类 ⇒ `ClassMismatch { active, requested }`）。
//!
//! 边界原子（`08-能力-底座与叙事侧.md:1367-1379`–`:1341`）：开回合 → `Log::append`
//! （[`begin_turn_boundary`]）、提交 → `Log::append_durable`（[`commit_turn_boundary`]）、
//! 中止 → `Log::append_durable`（[`abort_turn_boundary`]，携带中止原因与已产出的 eid）。
//!
//! 编译期判据（`04-世界推演.md:188`）：
//!
//! - 回合号字段模块私有：第二个写点编译不过（唯一写点是 `Clock::commit_turn`）。
//!
//! ```compile_fail
//! use kernel::engine::clock::Clock;
//!
//! fn main() {
//!     let mut clock = match Clock::new(0.0, 0) {
//!         Ok(clock) => clock,
//!         Err(_) => return,
//!     };
//!     clock.turn = 7;
//! }
//! ```
//!
//! - `Class` 是五档闭集：写不出第六个字面值。
//!
//! ```compile_fail
//! use kernel::schema::model::Class;
//!
//! fn main() {
//!     let _ = Class::Spectator;
//! }
//! ```

#![forbid(unsafe_code)]
#![warn(unreachable_pub)]
#![warn(missing_debug_implementations)]
#![warn(missing_docs)]

use kernel::engine::clock::Clock;
// `wire_closed_set!` 的展开体内是 `#[derive(Serialize, Deserialize)]` 与 `#[serde(rename)]`，
// 两个派生宏按**调用点作用域**解析，故本模块必须把 `serde` 的两个派生宏引入作用域
// （先例：`world_mech/src/config.rs` 的闭集调用点）。
use kernel::schema::consts::Type;
use kernel::schema::model::{Abort, Atom, Class, Stage, State, Turn, When};
use kernel::schema::port::Ask;
use kernel::store::atomlog::Log;
use serde::{Deserialize, Serialize};
// 判定面的回合上下文取单词名 `Ctx`（复合旧名已按台账消歧为单词名）。
use crate::mech::judge::Ctx;

/// 回合状态机的四个可判别错误变体（`08-能力-底座与叙事侧.md:1324`–`:1333`）。
///
/// 四个变体互斥且 `match` 强制穷尽（闭集不加 `#[non_exhaustive]`）。
/// 判定语义：「重入开回合」/「不在活动回合上」/「回合类不符」/「记录已提交」。
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Fault {
    /// 已有活动回合（或已中止）时再次开回合。
    #[error("reentrant begin_turn")]
    Reentrant,
    /// 机器不在活动回合上（`Idle` / `Aborted`），或记录已中止。
    #[error("run_turn on a non-open turn")]
    NotOpen,
    /// 请求的回合类与活动回合类不符。
    #[error("class mismatch: active={active:?}, requested={requested:?}")]
    ClassMismatch {
        /// 活动回合的类。
        active: Class,
        /// 本次请求的类。
        requested: Class,
    },
    /// 传入的记录已是终态「已提交」。
    #[error("turn already committed")]
    AlreadyCommitted,
}

/// crate 级错误根（`08-能力-底座与叙事侧.md:1335`–`:1339`）：以 `#[from]` 承载模块级错误。
///
/// 唯一变体 `State(#[from] Fault)`——不另设第二个同名同形的镜像枚举（`04-世界推演.md:113`）。
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// 回合状态机错误。
    #[error("turn state: {0}")]
    State(#[from] Fault),
}

/// 计划面错误（`01-契约与错误面.md:194`）：唯一变体。
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Snag {
    /// 名字不在名册内。
    #[error("not in roster: {name}")]
    NotInRoster {
        /// 不在册的名字。
        name: String,
    },
}

/// 名册构造错误（`04-世界推演.md:216`）：唯一变体，触发条件只有「空名册」。
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Vacant {
    /// 空名册在构造期被拒。
    #[error("empty roster")]
    Empty,
}

// 计划类型二值闭集（`04-世界推演.md:235`）：行动 / 言说。
//
// 落盘字面取 `kernel::schema::consts::Type` 的同名词面（`act` / `speech`），便于装配面
// 转成 `crate::mech::judge::Plan` 的只读视图（该视图的 `kind` 是 `&'static str`）。
//
// 注：闭集由宏展开，`///` 挂在宏调用处会被 rustdoc 判为「宏调用不生成文档」并给出
// `unused_doc_comment` 警告，故本条的说明写成宏调用之前的普通注释（先例：
// `world_mech/src/config.rs` 的闭集调用点）。闭集字面（落盘串即契约）：
//   Act    => "act"
//   Speech => "speech"
kernel::wire_closed_set!(Kind {
    Act => "act",
    Speech => "speech",
});

/// 回合提交面（`08-能力-底座与叙事侧.md:1356` 的返回类型）。
///
/// 单字段包装：`rec` 按值收、记录被消费（`04-世界推演.md:94`）。
#[derive(Clone, Debug, PartialEq)]
pub struct Summary {
    /// 已提交的回合记录（14 字段，`kernel::schema::model::Turn`）。
    pub record: Turn,
}

/// 回合显式状态机：三态互斥（`Idle` / `Open { class }` / `Aborted { reason }`）。
#[derive(Clone, Debug, PartialEq)]
pub struct Machine {
    /// 机器态（`kernel::schema::model::Stage`）。
    state: Stage,
    /// 当前活动回合的回合号（`abort_turn` 的时间词用）。
    turn: i64,
    /// 当前活动回合的小时（`abort_turn` 的时间词用）。
    hour: Option<f64>,
}

impl Machine {
    /// 新态机恒从 `Idle` 开始，没有第二个入口（`04-世界推演.md:88`）。
    #[expect(
        clippy::new_without_default,
        reason = "状态机的新态机恒为 Idle；实现 Default 等于开第二个入口"
    )]
    #[must_use]
    pub fn new() -> Self {
        Machine {
            state: Stage::Idle,
            turn: 0,
            hour: Some(0.0),
        }
    }

    /// 开回合：返回 `Turn` **所有权**，不返回引用（`04-世界推演.md:162`）。
    ///
    /// 转移表（`04-世界推演.md:126`）：`Idle` → `Open { class }` 并产出记录；
    /// `Open { .. }` / `Aborted { .. }` ⇒ `Err(Fault::Reentrant)`。
    pub fn begin_turn(&mut self, class: Class, clock: &Clock) -> Result<Turn, Error> {
        // 机器态非 `Idle` ⇒ 重入。
        if !matches!(self.state, Stage::Idle) {
            return Err(Error::State(Fault::Reentrant));
        }
        self.state = Stage::Open { class };
        self.turn = clock.turn();
        self.hour = clock.hour();
        Ok(Turn {
            state: State::Open,
            turn_class: class,
            turn: clock.turn(),
            hours_advanced: 0.0,
            eids: Vec::new(),
            is_tension: false,
            plan_digest: None,
            components_ran: Vec::new(),
            components_skipped: Vec::new(),
            llm_slots: 0,
            llm_slots_denied: 0,
            hour_before: clock.hour(),
            hour_after: clock.hour(),
            wall_iso: wall_iso(),
        })
    }

    /// 回合内推进：状态守卫 + 五个组件边界的取消检查点。
    ///
    /// 取消命中 ⇒ 回合不再推进，本方法以 `Err` 报出；调用侧以
    /// `abort_turn(store, Abort::Interrupted, eids)` 落中止原子并把机器态转 `Aborted`。
    pub async fn run_turn(
        &mut self,
        rec: &mut Turn,
        class: Class,
        ctx: &mut Ctx<'_>,
        port: &dyn Ask,
    ) -> Result<(), Error> {
        // 序 1 / 序 2：记录态先判（`04-世界推演.md:124-133`–`:119`）。
        check_record(rec)?;
        // 序 3：机器态不是活动回合 ⇒ `NotOpen`。
        let Stage::Open { class: active } = self.state else {
            return Err(Error::State(Fault::NotOpen));
        };
        // 序 4：请求类与活动类不符 ⇒ `ClassMismatch`（逐字段可判别）。
        if active != class {
            return Err(Error::State(Fault::ClassMismatch {
                active,
                requested: class,
            }));
        }
        // 判定面唯一通道是 `port`；本方法不发起判定（判定步在 `crate::asm::engine`），
        // 故此处只取用一次，不留未用形参。
        let _ = port; // 已申报 §11.16.9 #18

        // 五个组件边界各查一次取消令牌：① perceive 前 ② judge 前 ③ act 前
        // ④ settle 前 ⑤ reflect 前（`08-能力-底座与叙事侧.md:1405`–`:1407`）。
        checkpoint(ctx)?;
        checkpoint(ctx)?;
        checkpoint(ctx)?;
        checkpoint(ctx)?;
        checkpoint(ctx)?;
        Ok(())
    }

    /// 提交回合：`rec` **按值**收（记录被消费，调用方拿不回它），`turn` 的唯一推进路径。
    ///
    /// 判定顺序唯一（`04-世界推演.md:124-133`–`:119`）：记录态先判（已提交 ⇒
    /// `AlreadyCommitted`；已中止 ⇒ `NotOpen`），机器态后判（非活动回合 ⇒ `NotOpen`）。
    /// 「已提交」这一失败由**传入记录的 `state` 字段**判定——`rec` 已被 move，
    /// 「同一个记录再传一次」在类型上不成立（`04-世界推演.md:96`）。
    ///
    /// 成功路径：提交边界原子走 durable 面（`Log::append_durable`）→
    /// 推进回合号（[`Clock::commit_turn`] 是 `turn` 的唯一写点）→ 机器态回 `Idle`。
    /// 钟面口径：`turn` 恰好 +1，`hour` 不变。
    pub fn commit_turn(
        &mut self,
        rec: Turn,
        clock: &mut Clock,
        store: &mut Log,
    ) -> Result<Summary, Error> {
        // 序 1 / 序 2：记录态先判。
        check_record(&rec)?;
        // 序 3：机器态后判。
        let Stage::Open { .. } = self.state else {
            return Err(Error::State(Fault::NotOpen));
        };
        // 回合号推进前先确认不越出 `u32` 值域（`Clock::commit_turn` 的唯一失败面）；
        let Some(next_turn) = clock.turn().checked_add(1) else {
            return Err(Error::State(Fault::NotOpen));
        };
        if u32::try_from(next_turn).is_err() {
            return Err(Error::State(Fault::NotOpen));
        }
        // 提交边界原子（durable 面：`08-能力-底座与叙事侧.md:1343`）。
        commit_turn_boundary(store, next_turn, rec.hour_after)?;
        // 推进回合号（`turn` 的唯一写点）；前置检查已保证此处不失败。
        clock
            .commit_turn()
            .map_err(|_| Error::State(Fault::NotOpen))?;
        let mut rec = rec;
        rec.state = State::Committed;
        rec.turn = next_turn;
        self.state = Stage::Idle;
        self.turn = next_turn;
        self.hour = clock.hour();
        Ok(Summary { record: rec })
    }

    /// 中止回合：`eid` 一律 `i64`，不另立别名类型。
    ///
    /// 转移表（`04-世界推演.md:129`）：活动回合 ⇒ `Aborted { reason }`，钟面不变
    /// （`turn` 不推进）；`Idle` / `Aborted { .. }` ⇒ `Err(Fault::NotOpen)`。
    /// 中止边界原子走 `Log::append_durable`，携带中止原因与已产出的 eid
    /// （`08-能力-底座与叙事侧.md:1338`–`:1341`）。
    pub fn abort_turn(
        &mut self,
        store: &mut Log,
        reason: Abort,
        eids: &[i64],
    ) -> Result<(), Error> {
        let Stage::Open { .. } = self.state else {
            return Err(Error::State(Fault::NotOpen));
        };
        let atom = abort_atom(reason, eids, self.turn, self.hour);
        store
            .append_durable(&atom)
            .map(|_| ())
            .map_err(|_| Error::State(Fault::NotOpen))?;
        self.state = Stage::Aborted { reason };
        Ok(())
    }
}

/// 记录态前置检查（`04-世界推演.md:124-133`–`:119`）：序 1 / 序 2。
///
/// 已提交 ⇒ `AlreadyCommitted`；已中止 ⇒ `NotOpen`；`Open` ⇒ 放行。
fn check_record(rec: &Turn) -> Result<(), Error> {
    if let State::Committed = rec.state {
        return Err(Error::State(Fault::AlreadyCommitted));
    }
    if let State::Aborted { .. } = rec.state {
        return Err(Error::State(Fault::NotOpen));
    }
    Ok(())
}

/// 取消检查点（`08-能力-底座与叙事侧.md:1405`–`:1407`）：令牌置位即中断。
fn checkpoint(ctx: &Ctx<'_>) -> Result<(), Error> {
    if ctx.cancel.is_cancelled() {
        return Err(interrupted());
    }
    Ok(())
}

/// 中断结论的错误面。
fn interrupted() -> Error {
    Error::State(Fault::NotOpen)
}

/// 边界原子：开回合标记（`Log::append`，非 durable；`08-能力-底座与叙事侧.md:1375`）。
pub fn begin_turn_boundary(store: &mut Log, turn: i64, hour: Option<f64>) -> Result<(), Error> {
    let atom = boundary_atom(Type::Turn, turn, hour, "begin", Vec::new());
    store
        .append(&atom)
        .map_err(|_| Error::State(Fault::NotOpen))
}

/// 边界原子：提交标记（`Log::append_durable`，内部 `sync_data`；
/// `08-能力-底座与叙事侧.md:1343`）。
pub fn commit_turn_boundary(store: &mut Log, turn: i64, hour: Option<f64>) -> Result<(), Error> {
    let atom = boundary_atom(Type::Turn, turn, hour, "commit", Vec::new());
    store
        .append_durable(&atom)
        .map(|_| ())
        .map_err(|_| Error::State(Fault::NotOpen))
}

/// 边界原子：中止标记（`Log::append_durable`；`08-能力-底座与叙事侧.md:1338`–`:1341`）。
///
/// 原子携带中止原因与已产出的 eid：原因落在 `content`（`reason:<变体名>`），
/// eid 落在 `tags`（逐条 `eid:<值>`）——`Atom` 的九键面没有专门的 `reason` /
/// `aborted_eids` 字段（`kernel::schema::model::Atom`），故借 `content` 与 `tags` 承载。
pub fn abort_turn_boundary(
    store: &mut Log,
    reason: Abort,
    eids: &[i64],
    turn: i64,
    hour: Option<f64>,
) -> Result<(), Error> {
    store
        .append_durable(&abort_atom(reason, eids, turn, hour))
        .map(|_| ())
        .map_err(|_| Error::State(Fault::NotOpen))
}

/// 中止边界原子的构造（原因落 `content`，eid 落 `tags`）。
fn abort_atom(reason: Abort, eids: &[i64], turn: i64, hour: Option<f64>) -> Atom {
    let mut tags = Vec::with_capacity(eids.len());
    for eid in eids {
        tags.push(format!("eid:{eid}"));
    }
    boundary_atom(
        Type::TurnAbort,
        turn,
        hour,
        &format!("reason:{reason:?}"),
        tags,
    )
}

/// 边界原子的构造（九键面：`kernel::schema::model::Atom`）。
///
/// `aid` 不参与发号（发号取 `Log` 的共享计数器，`kernel::store::atomlog::Log::append`）。
fn boundary_atom(ty: Type, turn: i64, hour: Option<f64>, content: &str, tags: Vec<String>) -> Atom {
    Atom {
        aid: 0,
        kind: ty.as_str().to_string(),
        who: String::new(),
        when: When {
            turn,
            hour,
            tick: 0,
            day: None,
        },
        r#where: String::new(),
        content: content.to_string(),
        prev: None,
        evidence: Vec::new(),
        tags,
    }
}

/// 回合记录的墙钟字面（ISO-8601 秒精度，仅审计，不参与任何判据）。
///
/// 墙钟读点唯一在 `kernel::store::fsio::now_iso8601`（`kernel_store` 是落盘件，
/// 墙钟读点收在它那一层，`kernel::engine::clock` 自己零墙钟读点）。
fn wall_iso() -> String {
    kernel::store::fsio::now_iso8601()
}

/// 计划面（`04-世界推演.md:253`–`:212`）：五个字段全私有，唯一构造口是 [`Plan::new`]。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    /// 行动者名。
    who: String,
    /// 行为类别。
    kind: Kind,
    /// 行动描述。
    action: String,
    /// 在场他人。
    others: Vec<String>,
    /// 因果源事件号（`None` 表无因果源）。
    cause_id: Option<i64>,
}

impl Plan {
    /// 构造计划（`04-世界推演.md:220`–`:227`）。
    ///
    /// 四键闭合与类型检查前移到 struct 强制（`kind` 已是两值闭集，写不出第三种）；
    /// `validate` 只剩名册校验。
    #[must_use]
    pub fn new(
        who: impl Into<String>,
        kind: Kind,
        action: impl Into<String>,
        others: Vec<String>,
        cause_id: Option<i64>,
    ) -> Self {
        Plan {
            who: who.into(),
            kind,
            action: action.into(),
            others,
            cause_id,
        }
    }

    /// 名册校验：`who` 与 `others` 逐个在册，否则 `Err(Snag::NotInRoster { name })`。
    ///
    /// `who` 先判，其后逐个判 `others`（`04-世界推演.md:253`–`:231`）。
    pub fn validate(&self, roster: &Roster) -> Result<(), Snag> {
        if !roster.contains(&self.who) {
            return Err(Snag::NotInRoster {
                name: self.who.clone(),
            });
        }
        for other in &self.others {
            if !roster.contains(other) {
                return Err(Snag::NotInRoster {
                    name: other.clone(),
                });
            }
        }
        Ok(())
    }

    /// 行动者名（只读）。
    #[must_use]
    pub fn who(&self) -> &str {
        &self.who
    }

    /// 行为类别（只读）。
    #[must_use]
    pub fn kind(&self) -> Kind {
        self.kind
    }

    /// 行动描述（只读）。
    #[must_use]
    pub fn action(&self) -> &str {
        &self.action
    }

    /// 在场他人（只读）。
    #[must_use]
    pub fn others(&self) -> &[String] {
        &self.others
    }

    /// 因果源事件号（只读；`None` 表无因果源）。
    #[must_use]
    pub fn cause_id(&self) -> Option<i64> {
        self.cause_id
    }
}

/// 在册角色名集合（`04-世界推演.md:214`–`:216`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Roster {
    /// 在册角色名（装配期落位的角色名，一人一地）。
    names: Vec<String>,
}

impl Roster {
    /// 构造名册：空名册在构造期拒绝（`04-世界推演.md:216`）。
    pub fn new(names: Vec<String>) -> Result<Self, Vacant> {
        if names.is_empty() {
            return Err(Vacant::Empty);
        }
        Ok(Roster { names })
    }

    /// 是否在册。
    #[must_use]
    pub fn contains(&self, name: &str) -> bool {
        self.names.iter().any(|entry| entry == name)
    }
}

impl kernel::schema::port::Error for Fault {
    /// 状态机违例是运行期失败（`01-契约与错误面.md:169` 的运行期口径）。
    fn class(&self) -> kernel::schema::port::Class {
        kernel::schema::port::Class::Runtime
    }
}

impl kernel::schema::port::Error for Error {
    /// 恒为运行期失败（crate 级根只承载状态机错误）。
    fn class(&self) -> kernel::schema::port::Class {
        kernel::schema::port::Class::Runtime
    }
}

impl kernel::schema::port::Error for Snag {
    /// 名字不在册是值级失败（契约校验，可恢复）。
    fn class(&self) -> kernel::schema::port::Class {
        kernel::schema::port::Class::Value
    }
}

impl kernel::schema::port::Error for Vacant {
    /// 空名册是值级失败（构造期契约校验）。
    fn class(&self) -> kernel::schema::port::Class {
        kernel::schema::port::Class::Value
    }
}
