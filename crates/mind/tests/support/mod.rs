//! 三个测试 target 共享的夹具层。
//!
//! 注：各测试 target 用 `#[path = "support/mod.rs"] mod fixtures;` 引入本模块 —— 模块名不叫
//! `support`，避免与工作区的 `support` crate（模式断言宏 `assert_matches!` 的宿主）撞名；
//! 断言宏仍从工作区 crate 取：`use support::assert_matches;`。

pub(crate) mod mock_world;
