//! 钟面性能基线：产出 `mean` / `p95`。
//!
//! 依赖纪律：workspace 依赖清单（`rewrite/Cargo.toml` 的 `[workspace.dependencies]`）
//! 里没有 criterion，禁自己加版本号或引第三方 bench 框架；故本 bench 以
//! `harness = false` 的自定义 `main` 计时（Cargo.toml 里的 `[[bench]]` 段声明），
//! 保证 `mean` / `p95` 直接出现在 `cargo bench` 的标准输出里。

#![forbid(unsafe_code)]

use std::time::Instant;

use kernel::engine::clock::Clock;
use kernel::engine::timeenv::Authority;
// `kernel::schema::tuning`（单源名 `HOURS_PER_ROUND`，值 `3.0`）；本 bench 只 `use`。
use kernel::schema::tuning::HOURS_PER_ROUND;

/// 计时样本数（每次推进 / 每次权威读各一条样本）。
const SAMPLES: usize = 20_000;
/// 预热轮数（不计入样本）。
const WARMUP: usize = 2_000;
/// p95 的千分位（950 = 95.0%）。
const P95_PERMILLE: usize = 950;

fn main() {
    let Some(mut clock) = Clock::new(Some(8.0), 0).ok() else {
        eprintln!("clock bench: 初始钟面构造失败（hour 必须在 [0, 24)）");
        std::process::exit(1);
    };

    // 负载 A：钟面推进（`advance` 每拍 3 小时，含五键帧装配）。
    let (advance_mean, advance_p95) =
        measure("advance", || match clock.advance(Some(HOURS_PER_ROUND)) {
            Ok(_) => Ok(()),
            Err(e) => Err(format!("advance 失败: {e}")),
        });

    // 负载 B：借用式权威读面（`Authority` 的三读 + 五键帧）。
    let (authority_mean, authority_p95) = measure("authority", || {
        let authority = Authority::new(&clock);
        let frame = authority.frame();
        let _ = (
            authority.daylight(),
            authority.phase(),
            frame.as_ref().map_or(0, |frame| frame.text.len()),
        );
        Ok(())
    });

    println!("clock bench: samples={SAMPLES} warmup={WARMUP} unit=us");
    println!("advance: mean_us={advance_mean:.3} p95_us={advance_p95:.3}");
    println!("authority: mean_us={authority_mean:.3} p95_us={authority_p95:.3}");
}

/// 跑一轮计时，返回 `(mean, p95)`（单位：微秒）。
///
/// 统计口径：每条样本是一次调用的墙钟耗时；`mean` 是样本均值，`p95` 是排序后
/// 第 `ceil(0.95 * n) - 1` 号样本（近秩法）。分位下标全程整数运算，无浮点截断。
fn measure<F>(label: &str, mut step: F) -> (f64, f64)
where
    F: FnMut() -> Result<(), String>,
{
    for _ in 0..WARMUP {
        if let Err(why) = step() {
            fail(label, &why);
        }
    }

    let mut timings: Vec<f64> = Vec::with_capacity(SAMPLES);
    for _ in 0..SAMPLES {
        let start = Instant::now();
        let outcome = step();
        let end = Instant::now();
        if let Err(why) = outcome {
            fail(label, &why);
        }
        timings.push(end.duration_since(start).as_secs_f64() * 1e6);
    }

    timings.sort_by(|a, b| a.total_cmp(b));
    let mean = timings.iter().sum::<f64>() / count_as_f64(timings.len());
    let p95 = percentile(&timings, P95_PERMILLE);
    (mean, p95)
}

/// 近秩法分位：下标 = `ceil(len * permille / 1000) - 1`。
fn percentile(sorted: &[f64], permille: usize) -> f64 {
    let Some(scaled) = sorted.len().checked_mul(permille) else {
        return f64::NAN;
    };
    let Some(ceil) = scaled.checked_add(999) else {
        return f64::NAN;
    };
    let Some(index) = (ceil / 1000).checked_sub(1) else {
        return f64::NAN;
    };
    sorted.get(index).copied().unwrap_or(f64::NAN)
}

/// 样本数转 `f64`（整数转浮点，无截断）。
fn count_as_f64(count: usize) -> f64 {
    let Ok(value) = u32::try_from(count) else {
        return f64::NAN;
    };
    f64::from(value)
}

/// 计时中断：打印原因并以非零码退出（bench 的失败面不静默）。
fn fail(label: &str, why: &str) -> ! {
    eprintln!("clock bench: {label} 失败: {why}");
    std::process::exit(1);
}
