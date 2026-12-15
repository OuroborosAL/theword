//! 张力形状校验：只校验，不复制上游窗口结构、不另立第二套闸结论类型。
//!
//! 两条硬纪律：
//!
//! - **不复制窗口结构**：本模块只收 `&[f32]` 序列，没有 [`crate::narrative_control::Pulse`] 以外的
//!   第二个节拍类型，更没有 `Window` 的同名件（`Window` 定义点唯一在 `narrative_sim`）。
//! - **不另立闸结论类型**：校验结论沿用本 crate 既有的两值闭集 [`Verdict`]
//!   （`05-涌现叙事与小说构造.md:534`「闸结果只有一个类型」在本 crate 的落点：两值结论只有
//!   `rules::Verdict` 这一份）；本模块**不新增错误枚举**，也无可失败出口
//!   （`01-契约与错误面.md:157`、`spec:260`）。

use crate::rules::Verdict;

/// 张力形状的三条约束（由调用方给定，模块不锁死阈值）。
///
/// 字段私有 + 访问器（可见性纪律 `02-crate与目标文件.md:16`）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    floor: f32,
    ceiling: f32,
    max_step: f32,
}

impl Shape {
    /// 建形状约束：值域 `[floor, ceiling]`，相邻落差的绝对值不超过 `max_step`。
    ///
    /// 非有限的入参按 [`Shape::open`] 的同样口径收敛（`floor > ceiling` 时两值互换），
    /// 不 panic、不返回 `Err`。
    #[must_use]
    pub fn new(floor: f32, ceiling: f32, max_step: f32) -> Self {
        let (low, high) = if floor <= ceiling {
            (floor, ceiling)
        } else {
            (ceiling, floor)
        };
        Self {
            floor: finite_or(low, 0.0),
            ceiling: finite_or(high, 1.0),
            max_step: finite_or(max_step, f32::INFINITY),
        }
    }

    /// 最宽松的形状约束：值域 `[0.0, 1.0]`、相邻落差不超过整个值域。
    #[must_use]
    pub fn open() -> Self {
        Self {
            floor: 0.0,
            ceiling: 1.0,
            max_step: 1.0,
        }
    }

    /// 值域下界。
    #[must_use]
    pub const fn floor(&self) -> f32 {
        self.floor
    }

    /// 值域上界。
    #[must_use]
    pub const fn ceiling(&self) -> f32 {
        self.ceiling
    }

    /// 相邻落差上限（绝对值）。
    #[must_use]
    pub const fn max_step(&self) -> f32 {
        self.max_step
    }
}

/// 非有限值收敛为给定缺省（`NaN` / `±∞` 进不来形状判据，故不会 panic、也不会误判）。
fn finite_or(value: f32, fallback: f32) -> f32 {
    if value.is_finite() { value } else { fallback }
}

/// 校验一条张力序列的形状：三条约束全过 ⇒ [`Verdict::Holds`]，任一不过 ⇒ [`Verdict::Fails`]。
///
/// 判据序（短路即返回，不再算后面的约束）：
///
/// 1. 每个值都是有限数；
/// 2. 每个值落在 `[floor, ceiling]`；
/// 3. 相邻落差的绝对值不超过 `max_step`（相邻遍历用 `array_windows::<2>()`，不手写下标，
///    `RUST-FEATURES.md`）。
///
/// 空序列与单点序列恒 `Holds`（无形状可违）。
#[must_use]
pub fn check(series: &[f32], shape: &Shape) -> Verdict {
    for value in series {
        if !value.is_finite() || *value < shape.floor || *value > shape.ceiling {
            return Verdict::Fails;
        }
    }
    for pair in series.array_windows::<2>() {
        // 值已在上一步滤成有限数，故差值只可能是有限数或溢出成 `±∞`；`> max_step` 两边都判对，
        // 也不用否定式比较（`!(a <= b)` 会触发 clippy 的偏序否定比较提示）。
        let step = (pair[1] - pair[0]).abs();
        if step > shape.max_step {
            return Verdict::Fails;
        }
    }
    Verdict::Holds
}

#[cfg(test)]
mod tests {
    use super::{Shape, check};
    use crate::rules::Verdict;

    #[test]
    fn monotone_series_holds() {
        let shape = Shape::new(0.0, 1.0, 0.4);
        assert_eq!(check(&[0.1, 0.4, 0.6], &shape), Verdict::Holds);
    }

    #[test]
    fn out_of_range_fails() {
        let shape = Shape::new(0.0, 1.0, 1.0);
        assert_eq!(check(&[0.0, 1.4], &shape), Verdict::Fails);
        assert_eq!(check(&[-0.1, 0.2], &shape), Verdict::Fails);
    }

    #[test]
    fn non_finite_value_fails_without_panicking() {
        let shape = Shape::open();
        assert_eq!(check(&[0.2, f32::NAN], &shape), Verdict::Fails);
        assert_eq!(check(&[f32::INFINITY], &shape), Verdict::Fails);
    }

    #[test]
    fn step_limit_is_the_third_constraint() {
        // 取二进制可精确认出的取值（0.5 / 0.25 / 0.1），避免浮点表示把边界判定变成偶然。
        let shape = Shape::new(0.0, 1.0, 0.25);
        assert_eq!(check(&[0.1, 0.5], &shape), Verdict::Fails);
        assert_eq!(check(&[0.5, 0.25], &shape), Verdict::Holds);
    }

    #[test]
    fn empty_and_single_series_hold() {
        let shape = Shape::open();
        assert_eq!(check(&[], &shape), Verdict::Holds);
        assert_eq!(check(&[0.7], &shape), Verdict::Holds);
    }

    #[test]
    fn swapped_bounds_are_normalized() {
        let shape = Shape::new(1.0, 0.0, 1.0);
        assert_eq!(shape.floor(), 0.0);
        assert_eq!(shape.ceiling(), 1.0);
    }
}
