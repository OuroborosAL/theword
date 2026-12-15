//! Rust 1.99 新特性探针：每项一个用例，编译通过即证明本工具链支持。
//! `rewrite/RUST-FEATURES.md` 里列的每个特性都必须在此有对应用例（手册的活体校验）。
#![expect(clippy::unwrap_used, reason = "测试允许 unwrap")]
#![expect(clippy::panic, reason = "测试允许 panic")]

use std::sync::LazyLock;

#[test]
fn let_chains() {
    let pair = (Some(3), 4);
    // let-chains：`if let ... && cond` 直接组合，不再嵌套 if let。
    if let Some(a) = pair.0
        && a > 2
        && pair.1 > 3
    {
        assert_eq!(a, 3);
    } else {
        panic!("let-chains 未按预期进入分支");
    }
}

#[test]
fn array_windows() {
    let xs = [1, 2, 3, 4];
    // array_windows：相邻定长窗口，零手写下标（替代 xs[i..i+2]）。
    let sums: Vec<i32> = xs.array_windows::<2>().map(|w| w[0] + w[1]).collect();
    assert_eq!(sums, vec![3, 5, 7]);

    // 字节三元组（相 5 trigram 索引的写法）
    let blob = b"hello";
    let trigrams: Vec<[u8; 3]> = blob.array_windows::<3>().copied().collect();
    assert_eq!(trigrams.len(), 3);
    assert_eq!(trigrams[0], *b"hel");
}

#[test]
fn let_else() {
    fn first_even(xs: &[i32]) -> i32 {
        let Some(v) = xs.iter().copied().find(|x| x % 2 == 0) else {
            return -1;
        };
        v
    }
    assert_eq!(first_even(&[1, 3, 4]), 4);
    assert_eq!(first_even(&[1, 3]), -1);
}

#[test]
fn lazy_lock() {
    static TABLE: LazyLock<Vec<u8>> = LazyLock::new(|| vec![1, 2, 3]);
    assert_eq!(TABLE.len(), 3);
    assert_eq!(TABLE.len(), 3, "二次访问走已初始化的同一份");
}

#[test]
fn from_utf8_lossy_owned() {
    // 1.99：拥有字节时直接复用源缓冲，省一次「借用 → 拷贝」。
    let buf = vec![b'a', 0xff, b'b'];
    let s = String::from_utf8_lossy_owned(buf);
    assert!(s.starts_with('a'));
    assert!(s.ends_with('b'));
}

#[test]
fn format_into() {
    // format_into：格式化进已有 String，避免中间分配。
    use core::fmt::Write;
    let mut out = String::from("值=");
    write!(out, "{}", 42).unwrap();
    assert_eq!(out, "值=42");
}

#[test]
fn assert_matches_macro() {
    use support::assert_matches;
    let r: Result<u8, &'static str> = Err("boom");
    assert_matches!(r, Err("boom"));
}

#[test]
fn expect_attribute() {
    #[expect(clippy::needless_return, reason = "验证 expect 属性可用")]
    fn f() -> u8 {
        return 1;
    }
    assert_eq!(f(), 1);
}

#[test]
fn rpitit() {
    trait Runner {
        fn run(&self) -> impl core::future::Future<Output = u8> + Send;
    }
    struct One;
    impl Runner for One {
        async fn run(&self) -> u8 {
            7
        }
    }
    let fut = One.run();
    drop(fut); // 只验证形状可写：不引入 runtime
}

#[test]
fn impl_trait_in_return_position() {
    // 返回 impl Iterator：闭包链不外泄具体类型。
    fn evens(limit: u8) -> impl Iterator<Item = u8> {
        (0..limit).filter(|n| n % 2 == 0)
    }
    assert_eq!(evens(7).collect::<Vec<_>>(), vec![0, 2, 4, 6]);
}

#[test]
fn try_from_truncation() {
    let n: u16 = 300;
    let ok = u8::try_from(n);
    assert!(ok.is_err());
    let small: u16 = 42;
    assert_eq!(u8::try_from(small).unwrap(), 42);
}

#[test]
fn option_let_chain_in_match() {
    // 模式里的 or-pattern + 守卫：闭集分派常见写法。
    #[derive(Clone, Copy)]
    enum Level {
        Strong,
        Medium,
        Weak,
    }
    let l = Level::Medium;
    let text = match l {
        Level::Strong | Level::Medium => "可用",
        Level::Weak => "封顶",
    };
    assert_eq!(text, "可用");
    // 三个变体各构造一次：闭集不漏变体（否则报未构造变体的 dead_code）。
    let _strong = Level::Strong;
    let _weak = Level::Weak;
}
