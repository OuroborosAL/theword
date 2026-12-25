//! 本文件是 crate 根：包标记 + 16 条 `pub mod` 声明，零再导出。

#![forbid(unsafe_code)]
#![warn(unreachable_pub)]
#![warn(missing_debug_implementations)]
#![warn(missing_docs)]

pub mod agent_state;
pub mod chapters;
pub mod dialogue;
pub mod director;
pub mod draftkit;
pub mod drives;
pub mod graphops;
pub mod intents;
pub mod knowledge;
pub mod lacan;
pub mod memscore;
pub mod narrator;
pub mod planning;
pub mod retrieval;
pub mod story_memory;
pub mod worldmodel;
