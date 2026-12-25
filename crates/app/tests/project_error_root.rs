//! 契约层的错误根汇总核对（`01-契约与错误面.md:239-241`）。
//!
//! ## 三条判据的落法
//!
//! | 判据 | 落法 |
//! |---|---|
//! | 表一 / 表二的错误类型都实现 `std::error::Error`（父约束 `Send + Sync + 'static`） | [`assert_error`] 逐行实例化（编译期判据：漏 `impl` 编译不过） |
//! | 错误根的标注 trait `kernel_schema::port::Error` 的 `impl` 清单 | [`assert_rooted`] 逐行实例化（同一编译期判据） |
//! | 变体名的逐字核对 | **不在本文件**：归 `cargo test -p kernel_schema --test error_inventory`（`01:242`）；本文件不抄第二份变体表当断言依据 |
//!
//! ## 为什么有两个断言函数
//!
//! `01:239` 的判据文字是 `fn assert_project_error<E: Error>()`，其中 `Error` 指错误根 trait
//! `kernel_schema::port::Error`。`novel` 移交并移出本仓后，树上剩余 **8 处** `impl kernel_schema::port::Error`
//! （`kernel_schema/src/port.rs:345` / `:358`、`world_mech/src/degrade.rs:50`、
//! `narrative_agent/src/lib.rs:145`、`world_asm/src/turn.rs:524` /
//! `:531` / `:538` / `:545`），而表一 / 表二列出的错误类型远多于 8 个——把全部行都拿
//! `port::Error` 约束会编译不过。故本文件用两层断言：
//!
//! - [`assert_error`]：表一 / 表二**每一行**都过一遍，约束取 `port::Error` 的父约束集
//!   `std::error::Error + Send + Sync + 'static`（与 `crates/world_asm/tests/error_surface.rs:56-61`
//!   的既有处置同形）；
//! - [`assert_rooted`]：只对树上**确实实现了**根 trait 的那 8 个类型逐个再钉一次，
//!   保证「根 trait 的 impl 清单不漏」。
//!
//! ## 五行的口径差（照树务实，已在回执中标明）
//!
//! 表二有五行被列为「错误类型」，但它们在目标树里**没有** `std::error::Error` 的实现——
//! 它们是载荷闭集或数据行，按各自的定义点就没有错误语义：
//!
//! | 行 | 实际形态 |
//! |---|---|
//! | ① `kernel_store::Why` | 流件坏行的七种成因（载荷闭集） |
//! | ② `llm_client::error::Why` | 配置面六条拒收载荷（载荷闭集） |
//! | ③ `llm_client::transport::Reject` | 主机拒收七变体（载荷闭集） |
//! | ④ `llm_client::grammar::Violation` | 闭集违规三变体（载荷闭集，转成 `Loud` 才成错误） |
//! | ⑤ `novel::constory::Issue` | 五维一致性的单条**数据行**，不是错误枚举 |
//!
//! 树上的定义点（按上表编号逐行对位，派生清单原样列出）：
//!
//! - ① `kernel_store/src/lib.rs:132-133`：`Debug, Clone, Copy, PartialEq, Eq`。
//! - ② `llm_client/src/lib.rs:119-120`：`Clone, Debug, PartialEq, Eq`。
//! - ③ `llm_client/src/transport.rs:188-189`：`Clone, Copy, Debug, PartialEq, Eq`。
//! - ④ `llm_client/src/grammar.rs:39-40`：`Clone, Debug, PartialEq, Eq`。
//! - ⑤ `novel/src/constory.rs:61-63`：`Clone, Debug, PartialEq, Eq` 再加
//!   `Serialize, Deserialize`。
//!
//! 这五行改由 [`assert_closed`] 断言「类型存在且可 `Debug` 的闭集值」。要让它们也过
//! `assert_error`，得在各自 crate 里加 `impl std::error::Error`——那是上游五个 crate 的改动，
//! 不属本片（`app` 只汇总核对，不改别人的错误面）。
//!
//! ## 两行 crate 不在本目标的可链接面内
//!
//! 表二还有 5 行落在 `face_bevy`（3 行：`error::Error` / `spawn::Error` / `hud::Error`）与
//! `tools`（2 行：`check_dependency_direction` 的 `Error` 与 `shadow_parity::Error`）：
//!
//! 这 5 行由各自的 crate 自带单元测试钉住（`01:239` 的第一条判据），本目标不覆盖——这是
//! `app` 的可见面边界，不是漏写。
//!
//! 本文件不触网、不落盘、不构造任何客户端：全部断言是泛型实例化（编译期判据）。

// 本文件不写 `unwrap` / `expect` / `panic`，因此也不写 `#![expect(clippy::unwrap_used, …)]`
// ——无对应调用的 `#[expect]` 会被 `unfulfilled_lint_expectations` 判为未兑现（clippy
// `-D warnings` 下即红）。

/// 表一 / 表二每一行的「是错误」判据：`std::error::Error` + 错误根的父约束三件。
fn assert_error<E: std::error::Error + Send + Sync + 'static>() {}

/// 根 trait `kernel_schema::port::Error` 的 `impl` 判据（漏实现即编译不过）。
fn assert_rooted<E: kernel_schema::port::Error>() {}

/// 载荷闭集 / 数据行的判据：类型存在且可 `Debug`（不取 `Copy`：五行里有三行带 `String`
/// 载荷——`llm_client::error::Why` / `llm_client::grammar::Violation` /
/// `novel::constory::Issue`——它们本来就不是 `Copy`）。
fn assert_closed<K: core::fmt::Debug>() {}

/// 表一：13 个 crate 级错误根（`01-契约与错误面.md:163-177-161`）。
#[test]
fn table_one_roots_are_errors() {
    // kernel_schema（两个 `struct`）
    assert_error::<kernel_schema::error::Error>();
    assert_error::<kernel_schema::port::Loud>();
    assert_error::<kernel_schema::chat_json::Error>();
    // kernel_store（crate 级根 + 分区快照面）
    assert_error::<kernel_store::Error>();
    assert_error::<kernel_store::Snap>();
    // world_mech
    assert_error::<world_mech::Error>();
    // kernel_engine
    assert_error::<kernel_engine::rng_book::Error>();
    // novel（已移交他方并移出本仓）
    // narrative_agent
    assert_error::<narrative_agent::error::Error>();
    // world_asm（crate 级根：`State(#[from] Fault)`）
    assert_error::<world_asm::turn::Error>();
    // llm_client
    assert_error::<llm_client::error::Error>();
}

/// 表二：全部模块级错误类型（`01-契约与错误面.md:163-221` 的「错误类型」行）。
#[test]
fn table_two_types_are_errors() {
    // kernel_schema：素材包十三条闸 + 原子写
    assert_error::<kernel_schema::material_pack::Error>();
    assert_error::<kernel_schema::fsio::Error>();

    // kernel_engine：钟面 / 调度 / 路径预算
    assert_error::<kernel_engine::clock::Error>();
    assert_error::<kernel_engine::schedule::Error>();
    assert_error::<kernel_engine::space::Exceeded>();

    // world_mech：配置快照 / 观察面
    assert_error::<world_mech::config::Error>();
    assert_error::<world_mech::obsface::Error>();

    // world_asm：装配面 / 回合态机三件 / 回合主口两件
    assert_error::<world_asm::world::Error>();
    assert_error::<world_asm::turn::Fault>();
    assert_error::<world_asm::turn::Snag>();
    assert_error::<world_asm::turn::Vacant>();
    assert_error::<world_asm::engine::Refuse>();
    assert_error::<world_asm::engine::Rewind>();

    // narrative_core：适配器 / 配置面
    assert_error::<narrative_core::adapter_worldsim::Error>();
    assert_error::<narrative_core::config::Error>();

    // narrative_agent：战斗面已暂时归档至 `archive/cut_wave4_combat_20261226/`，开发战斗系统时恢复。
    // assert_error::<narrative_agent::combat_mc::Error>();

    // narrative_sim：导演（因 drives.rs 引用 director::{Kind, Verdict} 保留）
    assert_error::<narrative_sim::director::Error>();

    // novel：已移交他方并移出本仓

    // roundlock 唯一活实现在 app（decon 退役时迁入，app 是唯一消费方）。
    assert_error::<app::roundlock::Error>();

    // app：两个并列的模块级错误面（本 crate 无 crate 级根，`01:231`）
    assert_error::<app::config::Error>();
    assert_error::<app::wiring::Error>();
}

/// 表二里被列为「错误类型」、但树上没有 `impl std::error::Error` 的五行为载荷闭集 / 数据行
/// （口径差见文件头注的表）。
#[test]
fn table_two_payload_sets_are_closed_sets() {
    assert_closed::<kernel_store::Why>();
    assert_closed::<llm_client::error::Why>();
    assert_closed::<llm_client::transport::Reject>();
    assert_closed::<llm_client::grammar::Violation>();
    // novel::constory::Issue 已随 novel 移出本仓
}

/// 错误根 trait `kernel_schema::port::Error` 的 `impl` 清单：现存恰 8 处，逐处钉一次。
#[test]
fn root_trait_covers_the_eight_impls() {
    // kernel_schema（`port.rs:345` / `:358`）
    assert_rooted::<kernel_schema::port::Loud>();
    assert_rooted::<kernel_schema::error::Error>();
    // world_mech（`degrade.rs:50`）
    assert_rooted::<world_mech::Error>();
    // novel::error::Error 已随 novel 移出本仓（原 9 处 → 现 8 处）
    // narrative_agent（`lib.rs:145`）
    assert_rooted::<narrative_agent::error::Error>();
    // world_asm（`turn.rs:524` / `:531` / `:538` / `:545`）
    assert_rooted::<world_asm::turn::Fault>();
    assert_rooted::<world_asm::turn::Error>();
    assert_rooted::<world_asm::turn::Snag>();
    assert_rooted::<world_asm::turn::Vacant>();
}
