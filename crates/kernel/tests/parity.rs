//! 跨模块 parity 回归：17 项，f64 逐位一致。
//!
//! 零网络、零 IO、无 Fake：全部夹具是内联字面量，不依赖任何外部服务。
//!
//! 浮点判据一律比**位模式**（`f64::to_bits`），不是比容差：既有存档的随机序列与
//! 天光文案都依赖逐位一致，容差比较会把公式形的漂移放过。

#![forbid(unsafe_code)]
#![expect(clippy::unwrap_used, reason = "测试夹具构造")]
#![expect(clippy::expect_used, reason = "测试夹具构造")]

use kernel::engine::clock::Clock;
use kernel::engine::daylight;
use kernel::engine::rng::{self, Mt};
use kernel::engine::rng_book::{self, Book};
use kernel::engine::timeenv::Authority;
use kernel::schema::frame::Hour;
use support::assert_matches;

/// 逐位一致断言：两个 `f64` 的位模式必须完全相同。
fn assert_bits(actual: f64, expected: f64, what: &str) {
    assert_eq!(
        actual.to_bits(),
        expected.to_bits(),
        "{what}: 实际 {actual:?}（{:#x}）期望 {expected:?}（{:#x}）",
        actual.to_bits(),
        expected.to_bits()
    );
}

// ---------------------------------------------------------------------------
// 天光曲线（daylight）
// ---------------------------------------------------------------------------

/// 正午天光：参考值 `0.78` 逐位一致。
#[test]
fn daylight_at_noon_matches_reference_bits() {
    assert_bits(daylight::daylight_at(12.0), 0.78, "正午天光");
}

/// 零点天光：参考值 `0.045` 逐位一致。
#[test]
fn daylight_at_midnight_matches_reference_bits() {
    assert_bits(daylight::daylight_at(0.0), 0.045, "零点天光");
}

/// 六点天光：参考值 `0.21999999999999997` 逐位一致。
#[test]
fn daylight_at_dawn_matches_reference_bits() {
    assert_bits(daylight::daylight_at(6.0), 0.21999999999999997, "六点天光");
}

/// 十八点天光：参考值 `0.22000000000000008` 逐位一致（浮点保护 `1e-6` 不得放宽）。
#[test]
fn daylight_at_dusk_matches_reference_bits() {
    assert_bits(
        daylight::daylight_at(18.0),
        0.22000000000000008,
        "十八点天光",
    );
}

/// 夜阈判定：18:00 的天光高于夜阈，故 `night_at(18.0) == false`；零点与正午照旧。
#[test]
fn night_flags_match_reference() {
    assert!(daylight::night_at(0.0), "零点须判夜");
    assert!(!daylight::night_at(12.0), "正午不得判夜");
    assert!(!daylight::night_at(18.0), "18:00 的天光 0.22 高于夜阈 0.12");
}

/// 十二时辰覆盖满 24 小时：48 个半点采样里每个时辰恰占 4 个。
#[test]
fn phase_covers_whole_day() {
    for expected in Hour::ALL.iter().copied() {
        let count = (0..48)
            .filter(|&step| {
                let Ok(step_u32) = u32::try_from(step) else {
                    return false;
                };
                daylight::phase_of(f64::from(step_u32) * 0.5) == expected
            })
            .count();
        assert_eq!(count, 4, "时辰 {} 的采样数不为 4", expected.as_str());
        // 该时辰自身起点后的半点必属本时辰（子时的起点是 23 点）。
        assert_eq!(
            daylight::phase_of(expected.start_hour() + 0.5),
            expected,
            "时辰 {} 的起点归属不对",
            expected.as_str()
        );
    }
}

/// 子时跨零点：23:00–24:00 与 00:00–01:00 同属子时，01:00 起入丑时。
#[test]
fn phase_zishi_spans_midnight() {
    assert_eq!(daylight::phase_of(23.5), Hour::Zi);
    assert_eq!(daylight::phase_of(23.0), Hour::Zi);
    assert_eq!(daylight::phase_of(0.0), Hour::Zi);
    assert_eq!(daylight::phase_of(0.5), Hour::Zi);
    assert_eq!(daylight::phase_of(1.0), Hour::Chou);
    assert_eq!(daylight::phase_of(1.5), Hour::Chou);
}

// ---------------------------------------------------------------------------
// 随机源（rng）
// ---------------------------------------------------------------------------

/// seed 42 的前 5 个 `random()` 与 CPython `random.Random(42)` 逐位一致。
#[test]
fn mt_seed_42_first_five_match_python() {
    let mut source = Mt::from_seed(42);
    let want = [
        0.6394267984578837,
        0.025010755222666936,
        0.27502931836911926,
        0.22321073814882275,
        0.7364712141640124,
    ];
    for (i, &expected) in want.iter().enumerate() {
        assert_bits(source.random(), expected, &format!("seed 42 第 {i} 位"));
    }
}

/// 状态面形状：625 个整数，末位是索引。
#[test]
fn mt_state_shape_is_625_ints() {
    let mut source = Mt::from_seed(7);
    let _ = source.draw(3);
    let state = source.get_state();
    assert_eq!(state.len(), rng::RNG_STATE_INTS);
    assert_eq!(state.len(), 625);
    let last = state.last().copied().unwrap();
    assert!(last <= 624, "状态索引越界: {last}");
}

/// 状态往返后序列相等。
#[test]
fn mt_state_roundtrip_preserves_sequence() {
    let mut a = Mt::from_seed(7);
    let _ = a.draw(10);
    let state = a.get_state();
    let mut b = Mt::from_seed(7);
    b.set_state(&state).expect("状态面长度合规");
    assert_eq!(a.draw(5), b.draw(5));
}

/// seed == 0 可用（走单字 `[0]` 播种路径）。
#[test]
fn mt_seed_zero_is_supported() {
    let mut source = Mt::from_seed(0);
    let value = source.random();
    assert!((0.0..1.0).contains(&value), "seed 0 的取值越界: {value}");
}

/// 状态长度不合即拒：`set_state(&[0, 1, 2])` ⇒ `Err(BadLength { got: 3 })`。
#[test]
fn mt_set_state_rejects_bad_length() {
    let mut source = Mt::from_seed(1);
    assert_matches!(
        source.set_state(&[0, 1, 2]),
        Err(rng::Error::BadLength { got: 3 })
    );
}

// ---------------------------------------------------------------------------
// 随机总账（rng_book）
// ---------------------------------------------------------------------------

/// `derive_seed` 的 preimage 与既有件逐位一致：preimage = `wsrng|1|{seed}|{name}`。
#[test]
fn derive_seed_matches_legacy_preimage() {
    assert_eq!(
        rng_book::derive_seed(42, "schedule"),
        7_037_023_881_923_633_114
    );
    assert_eq!(rng_book::derive_seed(0, "test"), 13_212_462_581_698_974_243);
    assert_eq!(rng_book::derive_seed(7, "space"), 4_614_694_148_057_601_871);
    // 纯函数：同 `(seed, name)` 恒等。
    assert_eq!(
        rng_book::derive_seed(42, "schedule"),
        rng_book::derive_seed(42, "schedule")
    );
}

/// 派生流的前 3 个取值与既有件逐位一致（流种子即 `derive_seed` 的结果）。
#[test]
fn derived_stream_first_three_match_python() {
    let mut book = Book::new(42);
    let got = book.draw("schedule", 3.0).expect("抽样个数为整数");
    let want = [0.1482576815082708, 0.1289410184063201, 0.9045614956353647];
    for (i, (&actual, &expected)) in got.iter().zip(want.iter()).enumerate() {
        assert_bits(actual, expected, &format!("派生流第 {i} 位"));
    }
    // 派生流与直接用派生种子建的随机源同源。
    let derived =
        i64::try_from(rng_book::derive_seed(42, "schedule")).expect("派生种子落在 i64 内");
    let mut direct = Mt::from_seed(derived);
    let reference: Vec<f64> = (0..3).map(|_| direct.random()).collect();
    assert_eq!(got, reference);
}

/// `draw` 的负数与非整数一律 `Err(BadCount)`，不静默返回空表。
#[test]
fn book_draw_rejects_bad_count() {
    let mut book = Book::new(42);
    assert_matches!(
        book.draw("schedule", -1.0),
        Err(rng_book::Error::BadCount { n }) if n == -1.0
    );
    assert_matches!(
        book.draw("schedule", 2.5),
        Err(rng_book::Error::BadCount { n }) if n == 2.5
    );
}

/// `set_state` 全或无：任一项不合即 `Err`，且原状态不变。
#[test]
fn book_set_state_is_all_or_nothing() {
    let mut book = Book::new(11);
    let _ = book.stream("space").expect("闭集内流名");
    let good = book.get_state();

    // (a) master 状态面长度不合。
    let mut bad = good.clone();
    bad.master.truncate(3);
    assert_matches!(book.set_state(&bad), Err(rng_book::Error::BadState { .. }));

    // (b) 版本号不合。
    let mut bad = good.clone();
    bad.version += 1;
    assert_matches!(book.set_state(&bad), Err(_));

    // (c) 档内流名在闭集外。
    let mut bad = good.clone();
    bad.streams.insert("combat".to_string(), vec![0u32; 625]);
    assert_matches!(
        book.set_state(&bad),
        Err(rng_book::Error::UnknownStream(name)) if name == "combat"
    );

    // 三次失败后原状态不变。
    assert_eq!(book.get_state(), good);
}

// ---------------------------------------------------------------------------
// 权威读面（timeenv）
// ---------------------------------------------------------------------------

/// `Authority` 的三个只读方法与 `daylight` 模块的同名纯函数在同小时下逐位相等。
#[test]
fn authority_reads_match_daylight_module() {
    for hour in [0.0_f64, 6.5, 12.0, 18.0, 23.5] {
        let clock = Clock::new(Some(hour), 0).expect("小时落在 [0, 24)");
        let authority = Authority::new(&clock);
        let h = clock.hour().unwrap();

        assert_bits(
            authority.daylight().unwrap(),
            daylight::daylight_at(h),
            "权威天光",
        );
        assert_eq!(authority.phase().unwrap(), daylight::phase_of(h));

        let from_authority = authority.frame();
        let from_module = daylight::frame(h);
        assert_bits(
            from_authority.as_ref().unwrap().hour,
            from_module.hour,
            "帧 hour",
        );
        assert_bits(
            from_authority.as_ref().unwrap().daylight,
            from_module.daylight,
            "帧 daylight",
        );
        assert_eq!(from_authority.as_ref().unwrap().phase, from_module.phase);
        assert_eq!(from_authority.as_ref().unwrap().night, from_module.night);
        assert_eq!(from_authority.as_ref().unwrap().text, from_module.text);
    }
}
