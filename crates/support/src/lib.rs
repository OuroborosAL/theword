//! 测试支撑：模式断言宏（本工作区唯一实现与唯一口径；标准库的宏路径形态可编译，但模块路径 `std::assert_matches::assert_matches!` 不存在，且口径需单一）。
//!
//! 本 crate 只给测试用，不进生产依赖图。全工作区测试一律 `use support::assert_matches;`。

#![forbid(unsafe_code)]
#![warn(unreachable_pub)]
#![warn(missing_debug_implementations)]
#![warn(missing_docs)]

/// 断言失败时的出声口：以 `Debug` 打印实际值与不予匹配的模式，然后 panic。
///
/// 本函数只服务 [`assert_matches!`] 宏。断言宏失败即 panic 是宏的语义本身，
/// 故此处 `panic!` 以 `#[expect]` 显式背书（理由见其 `reason`），不属业务代码 panic。
#[doc(hidden)]
#[expect(
    clippy::panic,
    reason = "模式断言宏失败即 panic，宏语义本身（非业务代码 panic）"
)]
pub fn fail<T>(
    value: &T,
    pattern: &str,
    detail: ::core::option::Option<::core::fmt::Arguments<'_>>,
) -> !
where
    T: ::core::fmt::Debug + ?Sized,
{
    match detail {
        ::core::option::Option::Some(detail) => ::core::panic!(
            "assert_matches 失败：{:?} 不匹配 {}：{}",
            value,
            pattern,
            detail
        ),
        ::core::option::Option::None => {
            ::core::panic!("assert_matches 失败：{:?} 不匹配 {}", value, pattern)
        }
    }
}

/// 断言表达式匹配给定模式；不匹配时以 `Debug` 打印实际值并失败。
///
/// 语义与标准库 `assert_matches!` 一致：模式可带绑定与守卫。
#[macro_export]
macro_rules! assert_matches {
    ($expr:expr, $pat:pat $(if $guard:expr)? $(,)?) => {{
        match $expr {
            $pat $(if $guard)? => {}
            ref other => {
                $crate::fail(other, ::core::stringify!($pat), ::core::option::Option::None)
            }
        }
    }};
    ($expr:expr, $pat:pat $(if $guard:expr)?, $($arg:tt)+) => {{
        match $expr {
            $pat $(if $guard)? => {}
            ref other => $crate::fail(
                other,
                ::core::stringify!($pat),
                ::core::option::Option::Some(::core::format_args!($($arg)+)),
            ),
        }
    }};
}
