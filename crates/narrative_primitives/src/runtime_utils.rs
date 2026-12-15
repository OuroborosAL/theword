//! `narrative_primitives::runtime_utils` —— 任务级保序并发映射 `map_concurrent`。
//!
//! **三处实现期定夺**（规格 / 规划件 `narrative_primitives-plan.json` 的 notes 第 2、3 条
//! 把前两点交实现期定夺，逐条标注依据与偏离）：
//!
//! 1. **不用 `JoinSet`，改用单任务手工轮询驱动**（notes 第 2 条的选项 b）。`JoinSet::spawn`
//!    要求 `F: Future + Send + 'static`；规格逐字钉死的 `F: AsyncFn(&T) -> Result<R, E> +
//!    Send + Sync` 在泛型上下文里推不出调用 future 是 `Send`（`F::CallRefFuture<'_>` 无
//!    `Send` 保证），而该关联类型在 Rust 1.99 稳定版上不可命名（`async_fn_traits` 仍
//!    不稳定），故 notes 第 2 条的选项 (a)「补 `for<'a> CallRefFuture<'a>: Send`」不可行
//!    （实测 E0658）。本实现保签名一字不改，用 `std::future::poll_fn` 在**同一任务内**
//!    轮询全部在飞 future：零 `Box<dyn Future>`、零 `#[async_trait]`、零 runtime 创建
//!    （`02-crate与目标文件.md:22`）。
//! 2. **「取消」只落「首错后的尾取消」**（notes 第 3 条）。签名没有取消入口，本实现能
//!    表达的取消是：首个错误确定后**尚未开始的箱不再开始**；已开始的箱跑到结束（首错在
//!    飞任务全收后返回）；被取消的箱不进入结果，故存活结果仍严格保持提交序。若调用方
//!    要「取消某个已开始的任务」，那需要在签名里加取消入口，属规格变更，不在本件发明。
//! 3. **首错按最小提交下标确定**（不是「最先完成者」）。规格只写「第一个错误」，未定
//!    多错并发时的择一规则；本实现取最小提交下标，使错误报告跨运行稳定可复现。参照实现
//!    `decon/psyche.py:252-263` 的 `first_exc` 取 as_completed 序（完成序）——单错场景两者
//!    一致，多错场景本实现与参照实现不同，此处按「确定性优先」落定并标注。

use std::future::{Future as _, poll_fn};
use std::pin::Pin;
use std::task::Poll;

use tokio::sync::Semaphore;

/// 任务级保序并发映射：结果按**提交序**返回，首个错误在飞任务全收后返回 `Err`。
///
/// 并发宽度用 [`tokio::sync::Semaphore`] 表达（许可随在飞 future 一起释放；
/// `max_workers = 0` 按 1 计，不产生空窗口死锁）。同一任务内轮询所有在飞 future，
/// 故**不要求** `F` 的调用 future 为 `Send` / `'static`（模块文档第 1 条）。
///
/// 三条终局：
/// - 全部成功 → `Ok(values)`，序即提交序（与完成先后无关）；
/// - 出现错误 → 未开始的箱被取消（尾取消，不开始），在飞箱跑到结束，然后返回该错误；
/// - 被取消的箱不出现在 `Ok(values)` 里，存活结果仍严格保持提交序。
///
/// `task` 是显式归因标签：调用方在构造 `E` 时带上它（本 crate 不新立归因错误型，
/// 模块文档第 3 条与 §1.6）。
pub async fn map_concurrent<F, T, R, E>(
    items: &[T],
    max_workers: usize,
    task: &str,
    f: F,
) -> Result<Vec<R>, E>
where
    F: AsyncFn(&T) -> Result<R, E> + Send + Sync,
    T: Sync,
    R: Send,
{
    // 归因标签是必填参数（漏标不可能）；本函数不按它分支，交由调用方的 `E` 承载。
    // 显式丢弃只保留参数位 —— 签名逐字照 `08-能力-底座与叙事侧.md:1851-1863-1762`。
    let _ = task; // 已申报 §11.16.9 #7

    let width = max_workers.max(1);
    let gate = Semaphore::new(width);
    let mut in_flight: Vec<Option<(usize, Pin<Box<_>>)>> = Vec::new();
    let mut values: Vec<Option<R>> = (0..items.len()).map(|_| None).collect();
    let mut first_error: Option<(usize, E)> = None;
    let mut next = 0usize;

    loop {
        // 起新箱：宽度未满、还有箱、且尚未出现错误（首错后不再开始 ⇒ 尾取消）。
        while first_error.is_none() && next < items.len() {
            let Ok(permit) = gate.try_acquire() else {
                break;
            };
            let fut = f(&items[next]);
            let index = next;
            let cell = async move {
                let _permit = permit;
                fut.await
            };
            in_flight.push(Some((index, Box::pin(cell))));
            next += 1;
        }

        if in_flight.iter().all(Option::is_none) {
            break;
        }

        let mut finished: Vec<(usize, Result<R, E>)> = Vec::new();
        poll_fn(|cx| {
            for slot in in_flight.iter_mut() {
                let ready = match slot.as_mut() {
                    Some((index, fut)) => match fut.as_mut().poll(cx) {
                        Poll::Ready(outcome) => Some((*index, outcome)),
                        Poll::Pending => None,
                    },
                    None => None,
                };
                if let Some(entry) = ready {
                    finished.push(entry);
                    *slot = None;
                }
            }
            if finished.is_empty() {
                Poll::Pending
            } else {
                Poll::Ready(())
            }
        })
        .await;

        for (index, outcome) in finished {
            match outcome {
                Ok(value) => {
                    if let Some(cell) = values.get_mut(index) {
                        *cell = Some(value);
                    }
                }
                Err(error) => {
                    // 最小提交下标者胜：与完成先后无关，跨运行确定（模块文档第 3 条）。
                    let replace = match &first_error {
                        Some((known, _)) => index < *known,
                        None => true,
                    };
                    if replace {
                        first_error = Some((index, error));
                    }
                }
            }
        }
        in_flight.retain(Option::is_some);
    }

    let Some((_, error)) = first_error else {
        return Ok(values.into_iter().flatten().collect());
    };
    Err(error)
}

#[cfg(test)]
mod tests {
    #![expect(clippy::expect_used, reason = "测试")]

    use std::sync::Arc;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use tokio::sync::oneshot;

    use super::map_concurrent;

    /// 调用方自定义错误型：显式携带 `task` 归因与箱下标（本 crate 不立归因错误型）。
    #[derive(Debug, PartialEq, Eq)]
    struct Bang {
        task: String,
        index: usize,
    }

    /// 完成序记录（用通道串成反序链，不用墙钟阈值判定顺序）。
    type Trace = Arc<Mutex<Vec<usize>>>;

    fn trace_push(trace: &Trace, index: usize) {
        match trace.lock() {
            Ok(mut guard) => guard.push(index),
            Err(poison) => poison.into_inner().push(index),
        }
    }

    fn trace_snapshot(trace: &Trace) -> Vec<usize> {
        match trace.lock() {
            Ok(guard) => guard.clone(),
            Err(poison) => poison.into_inner().clone(),
        }
    }

    #[tokio::test]
    async fn results_follow_submission_order_not_completion_order() {
        // 反序链：箱 i 等箱 i+1 的完成信号后才完成 ⇒ 完成序严格是 3,2,1,0。
        // 信号的发送端与接收端按下标配对（箱 i 发 tx[i]、等 rx[i+1]），顺序证据全部来自
        // 通道握手，不用墙钟阈值判定。
        let count = 4usize;
        let signals: Arc<Mutex<Vec<Option<oneshot::Sender<()>>>>> =
            Arc::new(Mutex::new(Vec::new()));
        let handles: Arc<Mutex<Vec<Option<oneshot::Receiver<()>>>>> =
            Arc::new(Mutex::new(Vec::new()));
        for _ in 0..count {
            let (tx, rx) = oneshot::channel();
            match signals.lock() {
                Ok(mut guard) => guard.push(Some(tx)),
                Err(poison) => poison.into_inner().push(Some(tx)),
            }
            match handles.lock() {
                Ok(mut guard) => guard.push(Some(rx)),
                Err(poison) => poison.into_inner().push(Some(rx)),
            }
        }
        let trace: Trace = Arc::new(Mutex::new(Vec::new()));
        let (seen, signals_in, handles_in) = (
            Arc::clone(&trace),
            Arc::clone(&signals),
            Arc::clone(&handles),
        );
        let items: Vec<usize> = (0..count).collect();

        let out = map_concurrent(&items, count, "order", async |index: &usize| {
            // 取「下一箱」的接收端：箱 i 等箱 i+1（末箱无人可等，立即完成）。
            let upstream = match index.checked_add(1) {
                Some(ahead) => match handles_in.lock() {
                    Ok(mut guard) => guard.get_mut(ahead).and_then(Option::take),
                    Err(poison) => poison.into_inner().get_mut(ahead).and_then(Option::take),
                },
                None => None,
            };
            if let Some(rx) = upstream {
                let _ = rx.await; // 已申报 §11.16.9 #8
            }
            trace_push(&seen, *index);
            // 通知「上一箱」本箱已完成（锁作用域不跨 await）。
            let signal = match signals_in.lock() {
                Ok(mut guard) => guard.get_mut(*index).and_then(Option::take),
                Err(poison) => poison.into_inner().get_mut(*index).and_then(Option::take),
            };
            if let Some(tx) = signal {
                let _ = tx.send(()); // 已申报 §11.16.9 #9
            }
            Ok::<usize, Bang>(*index)
        })
        .await
        .expect("全部成功");

        assert_eq!(
            trace_snapshot(&trace),
            vec![3, 2, 1, 0],
            "完成序与提交序相反"
        );
        assert_eq!(out, vec![0, 1, 2, 3], "结果仍按提交序返回");
    }

    #[tokio::test]
    async fn first_error_waits_for_in_flight_and_carries_attribution() {
        let items: Vec<usize> = (0..4).collect();
        let drained = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&drained);

        let out = map_concurrent(&items, 4, "attributed", async |index: &usize| {
            counter.fetch_add(1, Ordering::SeqCst);
            if *index == 1 {
                return Err(Bang {
                    task: "attributed".to_string(),
                    index: *index,
                });
            }
            Ok::<usize, Bang>(*index)
        })
        .await;

        let error = out.expect_err("下标 1 失败");
        assert_eq!(
            error,
            Bang {
                task: "attributed".to_string(),
                index: 1,
            }
        );
        assert_eq!(error.task, "attributed", "归因标签进错误上下文");
        assert_eq!(drained.load(Ordering::SeqCst), 4, "在飞任务全收后才返回");
    }

    #[tokio::test]
    async fn cancelled_tail_never_runs_and_survivors_keep_order() {
        let items: Vec<usize> = (0..3).collect();
        let started = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&started);

        // 宽度 1：下标 0 先跑并失败 ⇒ 未开始的 1、2 被取消（尾取消），不会开始。
        let out = map_concurrent(&items, 1, "cancel", async |index: &usize| {
            counter.fetch_add(1, Ordering::SeqCst);
            if *index == 0 {
                return Err(Bang {
                    task: "cancel".to_string(),
                    index: *index,
                });
            }
            Ok::<usize, Bang>(*index)
        })
        .await;

        assert!(out.is_err(), "首错返回 Err");
        assert_eq!(started.load(Ordering::SeqCst), 1, "被取消的箱从未开始");

        // 无错误时存活结果按提交序返回。
        let survivors = map_concurrent(&items, 1, "cancel", async |index: &usize| {
            Ok::<usize, Bang>(*index)
        })
        .await
        .expect("全部成功");
        assert_eq!(survivors, vec![0, 1, 2]);
    }

    #[tokio::test]
    async fn width_caps_concurrency_and_zero_becomes_one() {
        let items: Vec<usize> = (0..6).collect();
        let live = Arc::new(AtomicUsize::new(0));
        let peak = Arc::new(AtomicUsize::new(0));
        let (live_in, peak_out) = (Arc::clone(&live), Arc::clone(&peak));

        let out = map_concurrent(&items, 2, "width", async |index: &usize| {
            let now = live_in.fetch_add(1, Ordering::SeqCst) + 1;
            peak_out.fetch_max(now, Ordering::SeqCst);
            // 让出一次执行权，但不按等待时长判定任何顺序。
            tokio::task::yield_now().await;
            live_in.fetch_sub(1, Ordering::SeqCst);
            Ok::<usize, Bang>(*index)
        })
        .await
        .expect("全部成功");

        assert_eq!(out, items, "结果仍按提交序");
        assert!(
            peak.load(Ordering::SeqCst) <= 2,
            "并发宽度不超过 max_workers"
        );

        let single = map_concurrent(&[7usize], 0, "width", async |index: &usize| {
            Ok::<usize, Bang>(*index)
        })
        .await
        .expect("宽度 0 按 1 计，不死锁");
        assert_eq!(single, vec![7]);
    }
}
