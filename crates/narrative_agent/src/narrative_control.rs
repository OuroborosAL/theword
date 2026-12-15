//! 叙事控制 + 节拍依赖：以**本 crate 内**的类型接收节拍 / 张力面，按张力地板选切章点。
//!
//! 两条硬纪律：
//!
//! - **不 `use narrative_sim::`**：依赖方向是 `narrative_sim → narrative_agent`，反向无边
//!   （`00-实施总纲.md:416-417-378`、`05-涌现叙事与小说构造.md:124`）；节拍依赖以本 crate 内的
//!   类型面接收（`spec:250-251`）。
//! - **不复制上游窗口结构**：`Window` 的定义点唯一在 `narrative_sim::director`（九字段，
//!   `05-涌现叙事与小说构造.md:130`）；本模块只接收 [`Pulse`]（章号 + 张力），**不**定义任何
//!   窗口形状的类型，也不带 `events` / `cast` / `end_reason` 一类的字段。
//!
//! 错误面：归 crate 根的 [`crate::error::Error`]（`01-契约与错误面.md:157`）；
//! 本模块不新开错误枚举（`:139`），且本模块的两个函数都无可失败出口——参数非法按闭集
//! 结论面表达，不返回 `Err`。

/// 一个节拍的可依赖面：章号 + 该章张力读数（`f32`）。
///
/// 只承载叙事控制真正要读的两个量；窗口的其他七个字段（`events` / `cast` / `cast_emphasis`
/// / `salience_max` / `end_reason` / `start_turn` / `end_turn`）留在上游 `narrative_sim`，
/// 本 crate 不复制（`spec:250`）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pulse {
    /// 章号（上游 `Window.no` 的投影）。
    pub no: u32,
    /// 该章张力（上游 `Window.tension` 的投影，值域 `[0.0, 1.0]`）。
    pub tension: f32,
}

/// 相邻两拍之间的张力落差（节拍依赖的读数）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gap {
    /// 前一拍的章号。
    pub from: u32,
    /// 后一拍的章号。
    pub to: u32,
    /// 后一拍减前一拍的张力落差（可负）。
    pub delta: f32,
}

/// 叙事控制：按张力地板选切章点。
///
/// 字段私有 + 访问器（可见性纪律 `02-crate与目标文件.md:16`）；`Copy` 值语义，不持状态。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Control {
    floor: f32,
}

impl Control {
    /// 以张力地板建控制面；非有限值（`NaN` / `±∞`）按 `0.0` 处理，不 panic。
    #[must_use]
    pub fn new(floor: f32) -> Self {
        let floor = if floor.is_finite() { floor } else { 0.0 };
        Self {
            floor: floor.clamp(0.0, 1.0),
        }
    }

    /// 张力地板（`[0.0, 1.0]`）。
    #[must_use]
    pub const fn floor(&self) -> f32 {
        self.floor
    }

    /// 切章点：张力到地板且不高于后一拍（即局部峰或末拍）的章号序列。
    ///
    /// 相邻遍历用 `array_windows::<2>()`，不手写下标（`RUST-FEATURES.md`）。
    /// 输入为空 ⇒ 空序列（不报错、不 panic）。
    #[must_use]
    pub fn cuts(&self, pulses: &[Pulse]) -> Vec<u32> {
        let mut cuts: Vec<u32> = Vec::new();
        for [current, next] in pulses.array_windows::<2>() {
            if current.tension >= self.floor && current.tension > next.tension {
                cuts.push(current.no);
            }
        }
        if let Some(last) = pulses.last()
            && last.tension >= self.floor
        {
            cuts.push(last.no);
        }
        cuts
    }
}

/// 节拍依赖：相邻两拍的张力落差序列（长度恒为 `pulses.len().saturating_sub(1)`）。
///
/// 判据面只读本 crate 的 [`Pulse`]：不读环境、不持全局状态、不调模型。
/// 相邻遍历用 `array_windows::<2>()`。
#[must_use]
pub fn dependencies(pulses: &[Pulse]) -> Vec<Gap> {
    pulses
        .array_windows::<2>()
        .map(|pair| {
            let (from, to) = (pair[0], pair[1]);
            Gap {
                from: from.no,
                to: to.no,
                delta: to.tension - from.tension,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{Control, Pulse, dependencies};

    fn pulse(no: u32, tension: f32) -> Pulse {
        Pulse { no, tension }
    }

    #[test]
    fn dependencies_are_adjacent_deltas() {
        let pulses = [pulse(1, 0.2), pulse(2, 0.5), pulse(3, 0.4)];
        let gaps = dependencies(&pulses);
        assert_eq!(gaps.len(), 2);
        // 浮点只断区间，不做精确相等（`0.5 - 0.2` 的 f32 表示不保证落在某个字面量上）。
        if let Some(first) = gaps.first() {
            assert_eq!((first.from, first.to), (1, 2));
            assert!(
                first.delta > 0.29 && first.delta < 0.31,
                "实际 {}",
                first.delta
            );
        }
        if let Some(second) = gaps.get(1) {
            assert_eq!((second.from, second.to), (2, 3));
            assert!(second.delta < 0.0);
        }
    }

    #[test]
    fn dependencies_of_a_single_pulse_is_empty() {
        assert!(dependencies(&[pulse(1, 0.9)]).is_empty());
        assert!(dependencies(&[]).is_empty());
    }

    #[test]
    fn cuts_take_local_peaks_and_the_tail() {
        let control = Control::new(0.3);
        let pulses = [pulse(1, 0.1), pulse(2, 0.8), pulse(3, 0.4), pulse(4, 0.9)];
        assert_eq!(control.cuts(&pulses), vec![2, 4]);
    }

    #[test]
    fn cuts_ignore_below_floor() {
        let control = Control::new(0.5);
        assert!(control.cuts(&[pulse(1, 0.1), pulse(2, 0.2)]).is_empty());
    }

    #[test]
    fn non_finite_floor_is_clamped_not_panicking() {
        assert_eq!(Control::new(f32::NAN).floor(), 0.0);
        assert_eq!(Control::new(7.0).floor(), 1.0);
    }
}
