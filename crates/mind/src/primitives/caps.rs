//! 比例帽公式（全仓唯一出处；纯函数、零 IO、零状态）。
//!
//! 参照实现的公式口径：`storygen/caps.py:24-40`（`kept = -(-n * pct // 100)`，
//! 再钳上下限；`pct` 缺省 30）。缺省比例常量由调用点显式给出，本件不内置缺省。

/// 比例帽：`n` 的 `pct`%（向上取整），再钳到 `[lo, hi]`（`None` = 该侧无界）。
///
/// 整数运算，无浮点误差：`-(-n * pct / 100)`（floor 语义用 `div_euclid` 表达）。
/// `n = 0` 且无下限时结果为 `0`。
///
/// 钳位口径：先取下界、再取上界，故 `lo > hi` 时结果落在 `hi`（与参照实现
/// `storygen/caps.py:37-39` 的先后顺序一致）。
///
/// **负数 `n`**：按参照实现 `storygen/caps.py:30` 的前钳 `n = max(0, int(n))`
/// 先夹到 `0` 再算上取整（规格 §3 的「公式与整数口径」逐字指向该实现）——
/// `proportional(-5, 30, None, None) == 0`。负帽下传即负计数，故不放过。
#[must_use]
pub fn proportional(n: i64, pct: u32, lo: Option<i64>, hi: Option<i64>) -> i64 {
    // 前钳（逐位等价 `storygen/caps.py:30` 的 `n = max(0, int(n))`）：负数夹到 0。
    let n = i128::from(n).max(0);
    // 全程 i128：`-(-n * pct / 100)` 在 i64 上会溢出，比例面不许溢出。
    let num = n * i128::from(pct);
    // 上取整：floor 语义（`div_euclid` 向负无穷取整）下的 `-(-num / 100)`。
    let mut kept = -(-num).div_euclid(100);
    if let Some(lo) = lo
        && kept < i128::from(lo)
    {
        kept = i128::from(lo);
    }
    if let Some(hi) = hi
        && kept > i128::from(hi)
    {
        kept = i128::from(hi);
    }
    match i64::try_from(kept) {
        Ok(value) => value,
        // 只可能发生在两端都无界且 `n * pct` 溢出 i128 的极端面：饱和到 i64 边界。
        Err(_) => {
            if kept < 0 {
                i64::MIN
            } else {
                i64::MAX
            }
        }
    }
}

#[cfg(test)]
mod tests {
    // 本模块测试只用 `assert_eq!`，无 `unwrap` 调用面；按纪律不必写
    // `#![expect(clippy::unwrap_used, ...)]`（未满足的 expectation 会被
    // `unfulfilled_lint_expectations` 判红）。

    use super::proportional;

    #[test]
    fn integer_ceiling_matches_legacy_inline_formula() {
        assert_eq!(proportional(367, 30, None, None), 111);
        assert_eq!(proportional(0, 30, None, None), 0);
        assert_eq!(proportional(1, 30, None, None), 1);
        assert_eq!(proportional(10, 30, None, None), 3);
    }

    #[test]
    fn lower_and_upper_bounds_apply_independently() {
        assert_eq!(proportional(100, 30, None, None), 30);
        assert_eq!(proportional(100, 30, Some(50), None), 50);
        assert_eq!(proportional(100, 30, None, Some(20)), 20);
        assert_eq!(proportional(100, 30, Some(10), Some(20)), 20);
        assert_eq!(proportional(0, 30, Some(7), None), 7);
    }

    #[test]
    fn zero_without_lower_bound_stays_zero() {
        assert_eq!(proportional(0, 30, None, Some(9)), 0);
    }

    #[test]
    fn negative_is_clamped_to_zero_like_reference() {
        // 参照实现 storygen/caps.py:30 的 `n = max(0, int(n))` 前钳。
        assert_eq!(proportional(-5, 30, None, None), 0);
        assert_eq!(proportional(-1000, 50, None, None), 0);
    }
}
