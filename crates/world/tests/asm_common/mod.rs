//! 本 crate 的测试共用支撑：判定端口的 Fake 实现、临时运行目录、回合上下文夹具。
//!
//! 模式断言统一用工作区自带的 `support::assert_matches`（标准库 `std::assert_matches`
//! 在 1.99 仍 unstable，禁第三方同名 crate）。
//!
//! 可见性口径：本文件以私有模块 `mod common` 被各测试文件引入，其支撑面只在本测试
//! crate 内可达，故一律取 `pub(crate)`（`unreachable_pub` 的建议写法）。

#![expect(clippy::unwrap_used, reason = "测试")]

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use kernel::engine::schedule::Config as ScheduleConfig;
use kernel::schema::model::{Class, Digest, Part, Why};
use kernel::schema::port::{Ask, Cancel, Pending, Reply, Request};
use world::mech::config::Snapshot;
// 判定面的回合上下文取单词名 `Ctx`（复合旧名已按台账消歧为单词名）。
use world::mech::judge::Ctx;

/// 判定端口的测试替身：按预设队列返回预置 [`Reply`]，永不联网。
///
/// 队列空时返回空文本回包（调用点自行判形），出站次数由 [`Fake::asked`] 断言。
pub(crate) struct Fake {
    /// 预置回包队列。
    replies: Mutex<VecDeque<Reply>>,
    /// 出站计数。
    asked: AtomicU64,
}

impl Fake {
    /// 构造替身：预置回包队列（按问询顺序取用）。
    pub(crate) fn new(replies: Vec<Reply>) -> Self {
        Fake {
            replies: Mutex::new(replies.into()),
            asked: AtomicU64::new(0),
        }
    }

    /// 构造替身：空队列。
    pub(crate) fn empty() -> Self {
        Self::new(Vec::new())
    }

    /// 出站次数。
    pub(crate) fn asked(&self) -> u64 {
        self.asked.load(Ordering::SeqCst)
    }
}

impl Ask for Fake {
    fn ask<'a>(&'a self, _req: &'a Request) -> Pending<'a> {
        Box::pin(async move {
            self.asked.fetch_add(1, Ordering::SeqCst);
            let mut queue = self.replies.lock().unwrap();
            Ok(queue.pop_front().unwrap_or_else(|| Reply {
                text: String::new(),
            }))
        })
    }
}

/// 临时运行目录：`std::env::temp_dir` 下的唯一目录名，退出即清。
pub(crate) struct Dir {
    /// 目录路径。
    path: PathBuf,
}

impl Dir {
    /// 新建唯一临时目录（目录名带进程号与纳秒戳）。
    pub(crate) fn new(tag: &str) -> Dir {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|span| span.as_nanos())
            .unwrap_or(0);
        let mut path = std::env::temp_dir();
        path.push(format!("world_asm_{tag}_{}_{nanos}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Dir { path }
    }

    /// 目录路径。
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// 空的配置快照（`world::mech::config::Snapshot`）。
pub(crate) fn config_snapshot() -> Snapshot {
    Snapshot {
        values: HashMap::new(),
        numbers: HashMap::new(),
        flags: HashMap::new(),
    }
}

/// 最小调度配置：五组件序固定（perceive → judge → act → settle → reflect）。
pub(crate) fn schedule_config() -> ScheduleConfig {
    ScheduleConfig {
        component_order_default: vec![
            Part::Perceive,
            Part::Judge,
            Part::Act,
            Part::Settle,
            Part::Reflect,
        ],
        component_order_per_class: HashMap::new(),
        budget_tiers: HashMap::new(),
        na_mode: Why::NotApplicable,
    }
}

/// 构造一份最小的回合上下文（`world::mech::judge::Ctx`）。
pub(crate) fn turn_ctx<'a>(
    cfg: &'a Snapshot,
    schedule: &'a ScheduleConfig,
    cancel: Cancel,
) -> Ctx<'a> {
    Ctx {
        time: Some(0.0),
        reputation: 0.0,
        digest: Digest::of_text("world_asm.test"),
        cfg,
        schedule,
        cancel,
        class: Class::Regular,
        env: None,
    }
}
