//! crate 内测试共用支撑：假判定端口、临时目录、最小空间场景。
//!
//! 可见性用 `pub(crate)`：集成测试目标是独立 crate，crate 内可见即可；写成 `pub`
//! 会触发 `unreachable_pub`（私有模块里的 `pub` 项对外不可达）。

#![expect(
    dead_code,
    reason = "各集成测试文件只用其中一部分夹具，未用到的夹具不参与断言"
)]

use std::collections::VecDeque;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use kernel::engine::space::{Space, Terrain};
use kernel::schema::port::{Ask, Kind, Loud, Pending, Reply, Request};
use kernel::store::Store;
use kernel::store::checkpoint::{Checkpointer, Registry};

/// 假判定端口：按预设队列回预置结果，并累计出站次数；永不联网。
pub(crate) struct Fake {
    /// 预置结果队列（按序消费）。
    queue: Mutex<VecDeque<Result<Reply, Loud>>>,
    /// 出站计数：每次 `ask` 记一次（缓存命中时应当为 0 次）。
    outbound: AtomicUsize,
}

impl Fake {
    /// 新假端口：结果队列按序消费。
    ///
    /// 队列耗尽后回一个硬失败（`Err`），不 `panic!`——「端口没有更多预置值」是断言
    /// 失败而不是测试崩溃。
    pub(crate) fn new(queue: Vec<Result<Reply, Loud>>) -> Self {
        Self {
            queue: Mutex::new(VecDeque::from(queue)),
            outbound: AtomicUsize::new(0),
        }
    }

    /// 出站次数：断言「命中缓存 ⇒ 0 次出站」时读这一项。
    pub(crate) fn outbound(&self) -> usize {
        self.outbound.load(Ordering::SeqCst)
    }
}

impl Ask for Fake {
    fn ask<'a>(&'a self, _req: &'a Request) -> Pending<'a> {
        self.outbound.fetch_add(1, Ordering::SeqCst);
        // 锁中毒时取回内层守卫（不 `unwrap`、不 `panic!`）：夹具的锁中毒不该让用例崩。
        let mut guard = self.queue.lock().unwrap_or_else(|err| err.into_inner());
        let next = guard
            .pop_front()
            .unwrap_or_else(|| Err(loud(Kind::JudgeVoteFailed, "fake: 预置队列已空")));
        drop(guard);
        Box::pin(async move { next })
    }
}

/// 预置判定返回值（载荷文本）。
pub(crate) fn reply(text: &str) -> Reply {
    Reply {
        text: text.to_string(),
    }
}

/// 预置硬失败值（`Loud`）。
pub(crate) fn loud(kind: Kind, note: &str) -> Loud {
    Loud {
        kind,
        note: note.to_string(),
    }
}

/// 临时目录夹具：落在 `std::env::temp_dir()` 下的唯一目录，析构时清理。
pub(crate) struct Tmp {
    /// 目录路径。
    path: PathBuf,
}

impl Tmp {
    /// 新建临时目录：目录名带标签、进程号与纳秒时间戳；重名则递增序号重试。
    pub(crate) fn new(tag: &str) -> io::Result<Self> {
        let base = std::env::temp_dir();
        let pid = std::process::id();
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        for step in 0..1024u32 {
            let name = format!("world_mech-{tag}-{pid}-{stamp}-{step}");
            let path = base.join(name);
            match std::fs::create_dir(&path) {
                Ok(()) => return Ok(Self { path }),
                Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(err) => return Err(err),
            }
        }
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "临时目录名冲突",
        ))
    }

    /// 目录路径。
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        // 清理失败不 `panic!`：夹具析构不得让用例崩。
        drop(std::fs::remove_dir_all(&self.path));
    }
}

/// 最小空间场景：单层、全 `Ground`、不阻光、不关门。
pub(crate) fn scene(w: i32, h: i32) -> Space {
    let mut space = Space::new(w, h, (0, 0));
    space.layer(0);
    space
}

/// 带隔墙的空间场景：中间一列为 `Terrain::SightBlock`（视线用例的隔墙形态）。
pub(crate) fn wall_scene(w: i32, h: i32) -> Space {
    let mut space = scene(w, h);
    {
        let layer = space.layer(0);
        for y in 0..h {
            let Some(idx) = usize::try_from(y * w + w / 2).ok() else {
                continue;
            };
            if let Some(cell) = layer.terrain_mut().get_mut(idx) {
                *cell = Terrain::SightBlock;
            }
        }
    }
    space
}

/// crate 根聚合体夹具：`kernel::store::Store<()>`（原子流件 + 事件轴 + 状态面 + 快照器）。
///
/// 生产面的世界域只经 `kernel_store` **crate 根**的三个写口落状态
/// （`world::mech::agents` / `world::mech::economy` 的写口纪律），故夹具也取 crate 根
/// 聚合体，不取组件 `state::Store`。
///
/// 快照器的目录须过 L1 四闸（相对、无 `..`、realpath 不越出当前工作目录），故取当前
/// 工作目录下的**相对名**（测试进程的 cwd 是 crate 根）——与 `kernel_store` 自己的集成
/// 测试同款做法。析构时两个目录一并清理。
pub(crate) struct Fixture {
    /// 聚合体本体（**先**析构：文件句柄须在临时目录删除前放开，Windows 上才删得掉）。
    pub(crate) store: Store<()>,
    /// 临时目录（流件 / 状态面落盘处）。
    tmp: Tmp,
    /// 快照器目录（相对当前工作目录；析构时清理）。
    checkpoint: PathBuf,
}

impl Fixture {
    /// 开聚合体：临时目录（流件 / 状态面落盘处）+ 当前工作目录下的相对快照器目录。
    ///
    /// 分区注册表**为空**：本夹具不存 / 不载快照，注册面只为构造快照器（与
    /// `kernel::store::Store::new` 的形参要求一致）。
    pub(crate) fn open(tag: &str) -> io::Result<Self> {
        let tmp = Tmp::new(tag)?;
        let checkpoint = PathBuf::from(format!(
            "world-mech-chk-{tag}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let checkpointer = Checkpointer::new(Registry::new(), checkpoint.clone())
            .map_err(|err| io::Error::other(err.to_string()))?;
        let store = Store::new(tmp.path(), 64, checkpointer)
            .map_err(|err| io::Error::other(err.to_string()))?;
        Ok(Self {
            store,
            tmp,
            checkpoint,
        })
    }

    /// 流件 / 状态面落盘目录（临时目录）。
    pub(crate) fn path(&self) -> &Path {
        self.tmp.path()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        // 清理失败不 `panic!`：夹具析构不得让用例崩。
        drop(std::fs::remove_dir_all(&self.checkpoint));
    }
}
