//! 权威钟：`hour` 与 `turn` 的两个唯一写点。
//!
//! 契约（逐条可断言）：
//! - `hour` / `turn` 两字段私有，构造只经 [`Clock::new`] 的校验路径，**不提供 `Default`**。
//! - [`Clock::advance`] / [`Clock::advance_to`] **只改 `hour`**；`turn` 的唯一写点是
//!   [`Clock::commit_turn`]（既有件 `rust/crates/kernel_engine/src/clock.rs:53` / `:60`
//!   的两处 `turn += 1` 已删）。
//! - 入参闸 fail-closed：`NaN` / `inf` / 负小时数 ⇒ [`Error::NotFinite`]。
//! - 倒退闸：`advance_to` 的前向距离超过 `crate::schema::consts::MAX_FORWARD_HOURS`
//!   ⇒ [`Error::Backwards`]。
//! - 帧的唯一来源是 `daylight::frame(hour)`：本文件不自己拼五键。
//! - 本文件零墙钟读点（不读系统墙钟，只推逻辑钟）。

use crate::schema::consts::{HOURS_PER_DAY, MAX_FORWARD_HOURS};
use crate::schema::frame::Frame;

use crate::engine::daylight;

/// 一拍的时长（小时）。[`Clock::advance`] 的 `None` 分支用它；缺省即「一整拍 = 一回合」。
pub use crate::schema::tuning::HOURS_PER_ROUND;

/// 时钟档键面：核心必填两键（`apply_dict` 另接受可选 `"day"` 键，缺省为 `0`）。
pub const CLOCK_KEYS: [&str; 2] = ["hour", "turn"];

/// 钟面结果别名：本模块的错误面只有一个（[`Error`]）。
pub type Fallible<T> = Result<T, Error>;

/// 契约错误根：三变体，枚举化（`01-契约与错误面.md:169`）。
#[derive(Clone, Copy, Debug, PartialEq, thiserror::Error)]
pub enum Error {
    /// 倒退闸：前向距离 > `MAX_FORWARD_HOURS`。
    #[error("backwards jump from {from} to {to}")]
    Backwards {
        /// 跳时前的当前小时。
        from: f64,
        /// 跳时的目标小时（已归一到 `[0, 24)`）。
        to: f64,
    },
    /// `Clock::new` / `apply_dict` 的校验路径拒收初值。
    #[error("bad initial value: {field}")]
    BadInitial {
        /// 被拒字段名（`"hour"` / `"turn"` / 多余键名）。
        field: &'static str,
    },
    /// `NaN` / `inf` / 负 `hours` 一律拒收。
    #[error("non-finite hours: {hours}")]
    NotFinite {
        /// 被拒的小时数。
        hours: f64,
    },
}

/// 权威钟：字段私有，构造只经 [`Clock::new`] 的校验路径，无 `Default`。
///
/// `hour` 是当前小时数（恒在 `[0, 24)`），`turn` 是回合号（恒 `>= 0`）。
/// 写点共三个：推进（[`Clock::advance`] / [`Clock::advance_to`]）只改 `hour`，
/// 回合提交（[`Clock::commit_turn`]）只改 `turn`，恢复（[`Clock::apply_dict`]）两者同落。
#[derive(Clone, Debug, PartialEq)]
pub struct Clock {
    /// 世界时间（日内小时）。构造时可为 `None`（未知）；[`Clock::advance`] 首次推进时
    /// 以 [`daylight::DEFAULT_HOUR`] 落位后再加步长，不再永远停在未知。
    hour: Option<f64>,
    turn: i64,
    /// 世界日序（0 起）：小时推进跨午夜即进位（2026-12-15 裁决——此前跨日丢日，
    /// 世界不知道自己处于第几天）。未知小时经 [`Clock::advance`] 落位后，跨午夜同样进位。
    day: u32,
}

impl Clock {
    /// 构造并校验：`hour ∈ [0, 24)` 且有限；`turn >= 0`。
    ///
    /// 初值不合分两路：
    /// - 小时数非有限（`NaN` / `inf`）⇒ [`Error::NotFinite`]（本模块的入参闸，
    ///   `04-世界推演.md:307`；`NaN` 一旦写进 `hour`，后续每次读数都不可信）。
    /// - 小时数越界（不在 `[0, 24)`）或回合号为负 ⇒ [`Error::BadInitial`]，
    ///   `field` 指名字段（`"hour"` / `"turn"`），与恢复面 [`Clock::apply_dict`] 同口径。
    pub fn new(hour: Option<f64>, turn: i64) -> Fallible<Self> {
        if let Some(hour) = hour {
            if !hour.is_finite() {
                return Err(Error::NotFinite { hours: hour });
            }
            if !(0.0..HOURS_PER_DAY).contains(&hour) {
                return Err(Error::BadInitial { field: "hour" });
            }
        }
        if turn < 0 {
            return Err(Error::BadInitial { field: "turn" });
        }
        Ok(Self { hour, turn, day: 0 })
    }

    /// 当前小时（只读；钟面读数唯一出处之一）。
    pub fn hour(&self) -> Option<f64> {
        self.hour
    }

    /// 当前回合号（只读；`turn` 的唯一写点是 [`Clock::commit_turn`]）。
    pub fn turn(&self) -> i64 {
        self.turn
    }

    /// 当前世界日序（只读；0 起，小时推进跨午夜进位）。
    pub fn day(&self) -> u32 {
        self.day
    }

    /// 推进一拍：`None` = 一整拍（[`HOURS_PER_ROUND`]）。**只改 `hour`**。
    ///
    /// 入参闸 fail-closed：`NaN` / `inf` / 负小时数 ⇒ [`Error::NotFinite`]（状态不变）。
    /// 小时未知（`None`）时先落到合法起点 [`daylight::DEFAULT_HOUR`]，再施加本拍步长，
    /// 使后续推进、跨午夜进位与帧装配走同一条已知小时路径。
    /// 返回推进后的五键帧（唯一装配点 `daylight::frame`）。
    pub fn advance(&mut self, hours: Option<f64>) -> Result<Option<Frame>, Error> {
        let step = hours.unwrap_or(HOURS_PER_ROUND);
        if !step.is_finite() || step < 0.0 {
            return Err(Error::NotFinite { hours: step });
        }
        // 未知小时不是零：从装配缺省起点落位，再加步长。已有 `Some(hour)` 的恢复面不改写。
        let hour = self.hour.unwrap_or(daylight::DEFAULT_HOUR);
        let total = hour + step;
        let next = daylight::wrap_hour(total);
        // 跨午夜进位：总小时数每满 24 即日序 +1（`wrap_hour` 同余口径下的整商）。
        let crossings = (total / HOURS_PER_DAY).floor();
        if crossings > 0.0 {
            self.day = self.day.saturating_add(saturating_floor_u32(crossings));
        }
        self.hour = Some(next);
        Ok(Some(daylight::frame(next)))
    }

    /// 绝对跳时：禁倒退、禁超距。**只改 `hour`**。
    ///
    /// 入参闸与 [`Clock::advance`] 同口径：`NaN` / `inf` / 负小时数 ⇒ [`Error::NotFinite`]
    /// （规格 §3 `clock.rs` 行为规则 3：「入参闸 fail-closed」，`04-世界推演.md:307`）。
    /// 其余目标小时先归一到 `[0, 24)`（按 `daylight::wrap_hour` 的口径），
    /// 前向距离 = `(target - hour).rem_euclid(HOURS_PER_DAY)`；距离超过
    /// `crate::schema::consts::MAX_FORWARD_HOURS` ⇒ [`Error::Backwards`]（状态不变）。
    /// 禁倒退由该闸承担。
    pub fn advance_to(&mut self, hour: f64) -> Result<Option<Frame>, Error> {
        if !hour.is_finite() || hour < 0.0 {
            return Err(Error::NotFinite { hours: hour });
        }
        let target = daylight::wrap_hour(hour);
        if let Some(current) = self.hour {
            let raw_forward = (target - current).rem_euclid(HOURS_PER_DAY);
            // Guard against tiny negative float drift where `(-1e-17).rem_euclid(24.0) == 24.0`.
            let forward = if raw_forward >= HOURS_PER_DAY {
                0.0
            } else {
                raw_forward
            };
            if forward > MAX_FORWARD_HOURS {
                return Err(Error::Backwards {
                    from: current,
                    to: target,
                });
            }
            // 前向跨越午夜即日序 +1（12h 上内：`target < current` 当且仅当跨日；
            // forward == 0 是同时刻不进位）。
            if forward > 0.0 && target < current {
                self.day = self.day.saturating_add(1);
            }
        }
        self.hour = Some(target);
        Ok(Some(daylight::frame(target)))
    }

    /// 从 checkpoint 的钟面原位恢复（必填 `hour` + `turn`，可选 `day` 缺省 `0`）。
    ///
    /// 缺键 / 多键 / 非对象 ⇒ [`Error::BadInitial`]，`field` 取缺失键名、未知键哨兵
    /// `"<unknown>"`（非对象时取 `"hour"`）；`hour` 非有限或越界 ⇒ `field = "hour"`；
    /// `turn < 0` ⇒ `field = "turn"`。全过才落状态（恢复后 [`Clock::turn`] 与档内一致）。
    pub fn apply_dict(&mut self, d: &serde_json::Value) -> Fallible<()> {
        let Some(obj) = d.as_object() else {
            return Err(Error::BadInitial { field: "hour" });
        };
        // 键面闭合：缺键取缺失键名，多键取未知键名。
        for key in CLOCK_KEYS {
            if !obj.contains_key(key) {
                return Err(Error::BadInitial { field: key });
            }
        }
        for key in obj.keys() {
            // `day` 是 2026-12-15 扩键的可选面：本轮之前的旧档无此键（缺席即 0），
            // 但它不是未知键—— present-but-invalid 才拒。
            if !CLOCK_KEYS.contains(&key.as_str()) && key != "day" {
                return Err(Error::BadInitial {
                    field: static_key(key),
                });
            }
        }
        // day：可选（缺省 0——旧档的诚实缺席）；非负整数外的值拒收。
        let day = match obj.get("day") {
            None | Some(serde_json::Value::Null) => 0,
            Some(value) => match value.as_u64().and_then(|v| u32::try_from(v).ok()) {
                Some(day) => day,
                None => return Err(Error::BadInitial { field: "day" }),
            },
        };
        // hour：值存在但非有限或越界（let-chain 组合判定）。
        let hour = match obj.get("hour") {
            Some(serde_json::Value::Null) => None,
            value => match value.and_then(serde_json::Value::as_f64) {
                Some(hour) if hour.is_finite() && (0.0..HOURS_PER_DAY).contains(&hour) => {
                    Some(hour)
                }
                _ => return Err(Error::BadInitial { field: "hour" }),
            },
        };
        // turn：值为负（let-chain 组合判定）。
        let turn = obj.get("turn").and_then(serde_json::Value::as_i64);
        if let Some(turn) = turn
            && turn < 0
        {
            return Err(Error::BadInitial { field: "turn" });
        }
        let Some(turn) = turn else {
            return Err(Error::BadInitial { field: "turn" });
        };
        self.hour = hour;
        self.turn = turn;
        self.day = day;
        Ok(())
    }

    /// 推进回合号（`turn` 的唯一写点）：返回推进后的回合号。
    ///
    /// 回合号越出 `u32` ⇒ [`Error::BadInitial`]（`field = "turn"`，状态不变——
    /// 闸在落状态之前，失败不留半个副作用）；`hour` 恒不变。
    pub fn commit_turn(&mut self) -> Result<u32, Error> {
        let Some(next) = self.turn.checked_add(1) else {
            return Err(Error::BadInitial { field: "turn" });
        };
        // 回合号必须落在 `u32` 值域（`i64` → `u32` 是真可失败转换，故用 `try_from`）。
        let Ok(number) = u32::try_from(next) else {
            return Err(Error::BadInitial { field: "turn" });
        };
        // 回写用 `From`（`u32` → `i64` 恒成立）：此处 `try_from` 会被
        // `clippy::unnecessary_fallible_conversions` 判红（工作区门禁是 `-D warnings`）。
        self.turn = i64::from(number);
        Ok(number)
    }
}

/// 未知键哨兵：避免在不可信输入上 `Box::leak` 造成无界内存泄漏。
const UNKNOWN_KEY: &str = "<unknown>";

/// 把运行期出现的未知键名映射为静态哨兵串（零分配、零泄漏）。
fn static_key(_name: &str) -> &'static str {
    UNKNOWN_KEY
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
