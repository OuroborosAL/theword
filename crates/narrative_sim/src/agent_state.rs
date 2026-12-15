//! 角色数值状态的唯一写入口。
//!
//! 1. **键面校验退化为类型**：[`Key`] 是闭集，新增一个隐式状态键必须在闭集表里加变体
//!    （`kernel_schema::wire_closed_set!` 一张表同时展开 `ALL` / `WIRE` / `as_str` /
//!    `TryFrom<&str>`，变体数不另写）。`_slip` / `_unconscious_acc` 两个隐式状态键落在
//!    [`Key::Slip`] / [`Key::UnconsciousAcc`] 上，不散在状态袋里。
//! 2. **写入口只有 [`States::write`] 与 [`States::bump`] 两处**：钳制到取值域 `0..=1`、
//!    按 [`ND`] 位取整，返回落库后的实际值。坏值不是失败面——它被收敛成钳制后的值。
//! 3. **读入口容错**：[`States::read`] 缺值返回 `None`（不返回默认表，§8.4 降级纪律：
//!    `Option<T>` 的 `T` 不实现 `Default`）。
//!
//! 本模块零错误面（§3.2.1 表二未登记 `agent_state` 的错误类型），也零模块级状态：
//! 可变状态归 [`States`] 的实例字段。

use std::collections::HashMap;

// `wire_closed_set!` 的展开点需要这两个 derive 名字在作用域内可解析（`#[serde(rename)]`
// 同理），与 `kernel_schema::consts` 内各闭集展开点的做法一致。
use serde::{Deserialize, Serialize};

// 驱力 / 焦虑 / 需求 / 情绪 / 态度 / 无意识蓄积 / 口误。变体名按 §3 `agent_state.rs`
// 的签名块逐字取定（`UnconsciousAcc` 是隐式状态键 `_unconscious_acc` 的可判别变体名）。
kernel_schema::wire_closed_set!(Key {
    Drive => "drive",
    Anxiety => "anxiety",
    Need => "need",
    Emotion => "emotion",
    Attitude => "attitude",
    UnconsciousAcc => "unconscious_acc",
    Slip => "slip",
});

/// 小数位常量：写入路径按 `ND` 位取整（§8.5「小数位 `const ND: u32 = 10`」）。
///
/// `const` 无地址，不受 §4.0「模块级只读登记表」约束。
pub use kernel_schema::tuning::ND;

/// 角色数值状态仓。`(agent, Key) -> f32`。
///
/// 可变状态归实例字段（§4.0：禁一切模块级可变状态），因此本模块不提供自由函数形态的
/// `write` / `bump` / `read`。外层键是角色名，内层是键面到数值的映射——读路径因此不需要
/// 为查询键另做一次字符串拷贝。
#[derive(Debug, Default)]
pub struct States {
    entries: HashMap<String, HashMap<Key, f32>>,
}

impl States {
    /// 写入口：钳制到取值域并按 [`ND`] 位取整，返回落库后的实际值。
    ///
    /// `NaN` 收敛为 `0.0`；`±inf` 与越界值由 `f32::clamp` 收敛到 `0.0` / `1.0`。
    pub fn write(&mut self, agent: &str, key: Key, value: f32) -> f32 {
        let stored = quantize(value);
        self.entries
            .entry(agent.to_owned())
            .or_default()
            .insert(key, stored);
        stored
    }

    /// 增量写入口：读当前值 → 加增量 → 走同一套钳制与取整，返回落库后的实际值。
    ///
    /// 缺值按 `0.0` 起算（增量语义的零点），但仍走 [`States::write`]——写入路径只有一条。
    pub fn bump(&mut self, agent: &str, key: Key, delta: f32) -> f32 {
        let current = self.read(agent, key).unwrap_or(0.0);
        self.write(agent, key, current + delta)
    }

    /// 读入口：容错，缺值返回 `None`（不返回默认表）。
    #[must_use]
    pub fn read(&self, agent: &str, key: Key) -> Option<f32> {
        self.entries
            .get(agent)
            .and_then(|row| row.get(&key))
            .copied()
    }
}

/// 钳制 + 取整的唯一实现：写入路径只有它一套口径。
fn quantize(value: f32) -> f32 {
    if value.is_nan() {
        return 0.0;
    }
    let clamped = value.clamp(0.0, 1.0);
    let exponent = i32::try_from(ND).unwrap_or(0);
    let factor = 10_f32.powi(exponent);
    if !factor.is_finite() || factor < 1.0 {
        return clamped;
    }
    let rounded = (clamped * factor).round() / factor;
    if rounded.is_finite() {
        rounded
    } else {
        clamped
    }
}

#[cfg(test)]
#[expect(clippy::unwrap_used, reason = "测试")]
mod tests {
    use super::{Key, ND, States};

    #[test]
    fn key_set_has_seven_variants_and_wire_strings() {
        assert_eq!(Key::ALL.len(), 7, "§8.5 的七个隐式状态键各一个变体");
        assert_eq!(Key::Slip.as_str(), "slip");
        assert_eq!(Key::UnconsciousAcc.as_str(), "unconscious_acc");
        // 表外串在 TryFrom 期即拒（闭集不可透传字面）。
        assert!(Key::try_from("unknown_key").is_err());
        assert_eq!(Key::try_from("drive").unwrap(), Key::Drive);
        assert_eq!(
            Key::try_from("unconscious_acc").unwrap(),
            Key::UnconsciousAcc
        );
    }

    #[test]
    fn every_key_goes_through_the_single_write_entry() {
        let mut states = States::default();
        for key in Key::ALL {
            let stored = states.write("甲", *key, 0.5);
            assert_eq!(states.read("甲", *key), Some(stored));
        }
        assert_eq!(states.read("乙", Key::Drive), None);
    }

    #[test]
    fn write_clamps_out_of_range_values() {
        let mut states = States::default();
        assert_eq!(states.write("甲", Key::Drive, 2.5), 1.0);
        assert_eq!(states.read("甲", Key::Drive), Some(1.0));
        assert_eq!(states.write("甲", Key::Drive, -0.5), 0.0);
        assert_eq!(states.read("甲", Key::Drive), Some(0.0));
        assert_eq!(states.write("甲", Key::Anxiety, f32::INFINITY), 1.0);
        assert_eq!(states.write("甲", Key::Anxiety, f32::NEG_INFINITY), 0.0);
        assert_eq!(states.write("甲", Key::Anxiety, f32::NAN), 0.0);
    }

    #[test]
    fn bump_reads_then_writes_through_the_same_path() {
        let mut states = States::default();
        assert_eq!(states.bump("乙", Key::Attitude, 0.25), 0.25);
        assert_eq!(states.bump("乙", Key::Attitude, 0.25), 0.5);
        // 缺值按 0.0 起算后仍然钳制：连续压负值不会下溢。
        assert_eq!(states.bump("乙", Key::Attitude, -2.0), 0.0);
        // 越上界后停在上界。
        assert_eq!(states.bump("乙", Key::Attitude, 3.0), 1.0);
    }

    #[test]
    fn read_returns_none_for_missing_values() {
        let states = States::default();
        assert_eq!(states.read("丙", Key::Slip), None);
        assert_eq!(states.read("丙", Key::UnconsciousAcc), None);
    }

    #[test]
    fn writes_are_reproducible_bit_for_bit() {
        let mut a = States::default();
        let mut b = States::default();
        // 取一个非二进制整齐值（0.5 / 0.25 之类会被精确表示，测不出取整路径）。
        // 位数取到 `f32` 能区分的最后一位：`f32` 尾数 24 位 ≈ 7 位十进制有效数字，
        // 多写位数只会被编译器按最近可表示值截断（`clippy::excessive_precision`），
        // 故写 `0.123_456_79`——与本模块 `quantize` 的 `f32` 落库载体一致。
        let first = a.write("丁", Key::Emotion, 0.123_456_79);
        let second = b.write("丁", Key::Emotion, 0.123_456_79);
        assert_eq!(first.to_bits(), second.to_bits());
        assert_eq!(ND, 10);
    }
}
