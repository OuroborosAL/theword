//! 热路径错误变体的零分配口径（附录 §6 第 7 条 / 总纲 §6.13）。
//!
//! 口径说明：本 crate **不**持缓存（缓存是 `world_mech::llmcache` 的职责；§6.11 口径下
//! 缓存不在 `llm_client`），故「每回合缓存命中」的等价口径落在本 crate 的热路径上：
//! **配置成功面 + 审计行构造 + 热路径错误变体构造** 三者零分配。
//!
//! 计量方式：本测试文件自带一个计数用的全局分配器（测试二进制私有，不进库代码；库代码
//! 仍受 `#![forbid(unsafe_code)]` 约束）。
//!
//! 计数按**线程**记（`thread_local` + `const` 初始化）。`#[global_allocator]` 是进程级钩子，
//! 而 `cargo test` 默认并行执行同一测试二进制里的用例：进程级计数会把兄弟用例
//! （`config()` 里 `serde_json` 反序列化、libtest 自身的输出格式化）的分配算进被测窗口，
//! 使 `alloc_count_delta == 0` 变成偶发失败。按线程记后，窗口只覆盖被测用例自己发出的
//! 分配——断言语义（§4.1「热路径 `alloc_count_delta == 0`」）不变，判定不再随机。
//!
//! `const` 初始化的 `thread_local` 没有惰性初始化与析构器，分配器内部读它不会反过来触发
//! 分配；`BUSY` 是重入闸：若某平台的 TLS 访问仍引起分配，重入的那次记账被丢弃，不会递归。

#![expect(clippy::expect_used, reason = "测试夹具与断言")]

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use kernel_schema::chat_json::Usage;
use kernel_schema::consts::Model;
use llm_client::client::{Config, Row};
use llm_client::error::Error;
use support::assert_matches;

// 本线程的累计分配次数（测试二进制私有；见文件头「计数按线程记」）。
// `thread_local!` 展开出的项不接受外层 `///`（rustdoc 不为宏调用生成文档），故用 `//` 注。
thread_local! {
    static ALLOCS: Cell<usize> = const { Cell::new(0) };
    /// 重入闸：记账过程中自身若再分配，则不计（避免无限递归）。
    static BUSY: Cell<bool> = const { Cell::new(false) };
}

/// 记一次分配（重入时静默丢弃）。
fn bump() {
    BUSY.with(|busy| {
        if busy.replace(true) {
            return;
        }
        ALLOCS.with(|count| count.set(count.get().saturating_add(1)));
        busy.set(false);
    });
}

/// 读本线程累计分配次数。
fn allocs() -> usize {
    ALLOCS.with(Cell::get)
}

/// 计数分配器：在系统分配器之上记一次账。
struct Counting;

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        bump();
        // edition 2024：unsafe fn 内的 unsafe 操作要写显式 unsafe 块。
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) };
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        bump();
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

/// 本测试二进制的全局分配器。
#[global_allocator]
static GLOBAL: Counting = Counting;

/// 造一份合法配置（反序列化的分配发生在计量窗口之外）。
fn config() -> Config {
    serde_json::from_value(serde_json::json!({
        "scheme": "http",
        "host": "127.0.0.1",
        "port": 8080,
        "timeout_s": 30,
        "allow_hosts": ["127.0.0.0/8"],
    }))
    .expect("反序列化配置")
}

/// 热路径错误变体只带 `u64` 载荷，不带 `String`（附录 §6 第 7 条）。
#[test]
fn hot_path_error_variants_carry_no_heap_payload() {
    let before = allocs();
    let queue = Error::QueueBudget { waited_ms: 12 };
    let idle = Error::StreamIdle { idle_ms: 34 };
    let after = allocs();
    assert_eq!(after - before, 0, "热路径错误变体不得带堆载荷");

    // 载荷类型即判据：两处都是 `u64`（不是字符串、不是装箱）。
    let waited: u64 = match queue {
        Error::QueueBudget { waited_ms } => waited_ms,
        _ => 0,
    };
    let idle_ms: u64 = match idle {
        Error::StreamIdle { idle_ms } => idle_ms,
        _ => 0,
    };
    assert_eq!(waited, 12);
    assert_eq!(idle_ms, 34);
}

/// 热路径的等价「缓存命中」路径零分配：配置成功面 + 审计行构造。
#[test]
fn hot_path_is_allocation_free() {
    let cfg = config();
    let before = allocs();
    let result = cfg.validate();
    let row = Row {
        kind: Model::JudgeClassify,
        attempts: 1,
        salvaged: false,
        usage: Usage::default(),
    };
    let after = allocs();
    assert!(result.is_ok(), "合法配置必须通过校验");
    assert_eq!(row.attempts, 1);
    assert_eq!(row.usage.total_tokens, 0);
    assert_eq!(after - before, 0, "热路径不得分配");
}

/// 热路径错误变体的出声是类型化变体（不是消息串）。
#[test]
fn hot_path_error_is_a_typed_variant() {
    let err = Error::QueueBudget { waited_ms: 7 };
    assert_matches!(err, Error::QueueBudget { waited_ms } if waited_ms == 7);
}
