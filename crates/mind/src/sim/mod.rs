//! 本文件是 crate 根：包标记 + `worldsim` 所需 6 条 `pub mod` 声明，零再导出。
//! 注：`director` 仅因 `drives.rs` 引用 `director::{Kind, Verdict}` 而保留。


pub mod agent_state;
pub mod director;
pub mod drives;
pub mod intents;
pub mod planning;
pub mod worldmodel;
