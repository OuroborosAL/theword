//! `map_concurrent` 的端到端验收：保序 / 首错 / 取消 / 显式归因。
//!
//! 全部纯内存：无网络、无文件系统、无 Fake 数据源。本 crate 零 IO、零状态、零账本；
//! 顺序证据一律来自通道握手（不按墙钟阈值判定顺序）。错误型由本测试文件自定义并携带
//! `task` 字段——`map_concurrent` 的 `task: &str` 是必填参数，本 crate 不新立归因错误型。

#![expect(clippy::expect_used, reason = "测试")]

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use narrative_primitives::runtime_utils::map_concurrent;
use support::assert_matches;
use tokio::sync::oneshot;

/// 调用方自定义错误型：显式归因（`task`）与箱下标都在这层承载。
#[derive(Debug, PartialEq, Eq)]
struct Bang {
    task: String,
    index: usize,
}

/// 完成序记录。
type Trace = Arc<Mutex<Vec<usize>>>;

/// 完成信号的发送端表（按箱下标索引）。
type Signals = Arc<Mutex<Vec<Option<oneshot::Sender<()>>>>>;

/// 完成信号的接收端表（按箱下标索引）。
type Handles = Arc<Mutex<Vec<Option<oneshot::Receiver<()>>>>>;

fn push(trace: &Trace, index: usize) {
    match trace.lock() {
        Ok(mut guard) => guard.push(index),
        Err(poison) => poison.into_inner().push(index),
    }
}

fn snapshot(trace: &Trace) -> Vec<usize> {
    match trace.lock() {
        Ok(guard) => guard.clone(),
        Err(poison) => poison.into_inner().clone(),
    }
}

/// 建一条 `(sender, receiver)` 通道表（长度 `n`），供反序链握手用。
fn channels(n: usize) -> (Signals, Handles) {
    let tx: Signals = Arc::new(Mutex::new(Vec::new()));
    let rx: Handles = Arc::new(Mutex::new(Vec::new()));
    for _ in 0..n {
        let (sender, receiver) = oneshot::channel();
        match tx.lock() {
            Ok(mut guard) => guard.push(Some(sender)),
            Err(poison) => poison.into_inner().push(Some(sender)),
        }
        match rx.lock() {
            Ok(mut guard) => guard.push(Some(receiver)),
            Err(poison) => poison.into_inner().push(Some(receiver)),
        }
    }
    (tx, rx)
}

/// ① 保序：结果按提交序返回，而非完成序。
#[tokio::test]
async fn results_follow_submission_order_not_completion_order() {
    let items: Vec<usize> = (0..4).collect();
    // 反序链：箱 i 等箱 i+1 的完成信号后才完成（发 tx[i]、等 rx[i+1]）⇒ 完成序 3,2,1,0。
    let (signals, handles) = channels(items.len());
    let trace: Trace = Arc::new(Mutex::new(Vec::new()));
    let (seen, signals_in, handles_in) = (
        Arc::clone(&trace),
        Arc::clone(&signals),
        Arc::clone(&handles),
    );

    let out = map_concurrent(&items, 4, "order", async |index: &usize| {
        let upstream = match index.checked_add(1) {
            Some(ahead) => match handles_in.lock() {
                Ok(mut guard) => guard.get_mut(ahead).and_then(Option::take),
                Err(poison) => poison.into_inner().get_mut(ahead).and_then(Option::take),
            },
            None => None,
        };
        if let Some(rx) = upstream {
            let _ = rx.await;
        }
        push(&seen, *index);
        let signal = match signals_in.lock() {
            Ok(mut guard) => guard.get_mut(*index).and_then(Option::take),
            Err(poison) => poison.into_inner().get_mut(*index).and_then(Option::take),
        };
        if let Some(sender) = signal {
            let _ = sender.send(());
        }
        Ok::<usize, Bang>(*index)
    })
    .await
    .expect("全部成功");

    assert_eq!(snapshot(&trace), vec![3, 2, 1, 0], "完成序与提交序相反");
    assert_eq!(out, vec![0, 1, 2, 3], "结果按提交序返回");
}

/// ② 首错：第一个错误在飞任务全收后返回 `Err`。
#[tokio::test]
async fn first_error_returns_after_in_flight_tasks_drain() {
    let items: Vec<usize> = (0..4).collect();
    let drained = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&drained);

    let out = map_concurrent(&items, 4, "drain", async |index: &usize| {
        counter.fetch_add(1, Ordering::SeqCst);
        if *index == 1 {
            return Err(Bang {
                task: "drain".to_string(),
                index: *index,
            });
        }
        Ok::<usize, Bang>(*index)
    })
    .await;

    assert_matches!(out, Err(Bang { .. }));
    assert_eq!(drained.load(Ordering::SeqCst), 4, "在飞任务全收后才返回");
}

/// ③ 取消：取消一个任务后其余任务的结果仍按提交序返回。
///
/// 签名没有取消入口，`map_concurrent` 能表达的取消是「首错后的尾取消」：首错确定后
/// 未开始的箱不再开始，被取消的箱不进入结果，存活结果仍严格保持提交序。
#[tokio::test]
async fn cancelled_tail_is_skipped_and_survivors_keep_order() {
    let items: Vec<usize> = (0..3).collect();
    let started = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&started);

    // 宽度 1：下标 0 先跑并失败 ⇒ 1、2 被取消，从未开始。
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

    assert_matches!(out, Err(Bang { .. }));
    assert_eq!(started.load(Ordering::SeqCst), 1, "被取消的箱从未开始");

    // 同一批无错误时，存活结果按提交序返回。
    let survivors = map_concurrent(&items, 1, "cancel", async |index: &usize| {
        Ok::<usize, Bang>(*index)
    })
    .await
    .expect("全部成功");
    assert_eq!(survivors, vec![0, 1, 2], "存活结果仍按提交序");
}

/// ④ 显式归因：`task` 出现在错误上下文里。
#[tokio::test]
async fn task_label_appears_in_error_context() {
    let out = map_concurrent(&[0usize], 1, "attributed.task", async |index: &usize| {
        Err::<usize, _>(Bang {
            task: "attributed.task".to_string(),
            index: *index,
        })
    })
    .await;

    let error = out.expect_err("任务失败");
    assert_eq!(error.task, "attributed.task", "task 出现在错误上下文里");
    assert_eq!(
        error,
        Bang {
            task: "attributed.task".to_string(),
            index: 0,
        }
    );
}
