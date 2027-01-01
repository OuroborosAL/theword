//! 请求并发优先级队列（`Critical > Normal > Background`）与令牌/速率节流器。

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tokio::sync::{Mutex as TokioMutex, Notify};

use super::ChatBody;
use crate::error::Error;

/// Request scheduling priority for [`Throttle`] inflight queueing.
///
/// When waiters are queued, [`Priority::Critical`] is woken before
/// [`Priority::Normal`], which is woken before [`Priority::Background`].
/// Within the same priority bucket, ordering is strictly FIFO.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Priority {
    /// Main-line turn execution and critical judge calls.
    Critical = 0,
    /// Default priority (preserves FIFO ordering when uncontended).
    #[default]
    Normal = 1,
    /// Background reflection, evolution, or batch tasks.
    Background = 2,
}

impl Priority {
    const fn bucket(self) -> usize {
        match self {
            Self::Critical => 0,
            Self::Normal => 1,
            Self::Background => 2,
        }
    }
}

#[derive(Debug)]
struct PriorityWaiter {
    id: u64,
    granted: std::sync::Arc<AtomicBool>,
    notify: std::sync::Arc<Notify>,
}

#[derive(Debug)]
struct PriorityGateState {
    available: usize,
    next_id: u64,
    waiters: [VecDeque<PriorityWaiter>; 3],
}

#[derive(Debug)]
struct PriorityGate {
    inner: std::sync::Mutex<PriorityGateState>,
}

impl PriorityGate {
    pub(super) fn new(max_inflight: usize) -> Self {
        Self {
            inner: std::sync::Mutex::new(PriorityGateState {
                available: max_inflight,
                next_id: 0,
                waiters: [VecDeque::new(), VecDeque::new(), VecDeque::new()],
            }),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, PriorityGateState> {
        match self.inner.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    fn release_locked(state: &mut PriorityGateState) {
        for queue in &mut state.waiters {
            if let Some(waiter) = queue.pop_front() {
                waiter.granted.store(true, Ordering::Release);
                waiter.notify.notify_one();
                return;
            }
        }
        state.available = state.available.saturating_add(1);
    }

    fn release_one(&self) {
        let mut state = self.lock();
        Self::release_locked(&mut state);
    }

    pub(super) async fn acquire(self: &std::sync::Arc<Self>, priority: Priority) -> PriorityPermit {
        let (id, granted, notify) = {
            let mut state = self.lock();
            if state.available > 0 {
                state.available -= 1;
                return PriorityPermit {
                    gate: std::sync::Arc::clone(self),
                };
            }
            let id = state.next_id;
            state.next_id = state.next_id.wrapping_add(1);
            let granted = std::sync::Arc::new(AtomicBool::new(false));
            let notify = std::sync::Arc::new(Notify::new());
            if let Some(queue) = state.waiters.get_mut(priority.bucket()) {
                queue.push_back(PriorityWaiter {
                    id,
                    granted: std::sync::Arc::clone(&granted),
                    notify: std::sync::Arc::clone(&notify),
                });
            }
            (id, granted, notify)
        };
        let mut drop_guard = WaiterDropGuard {
            gate: self,
            priority,
            id,
            granted: std::sync::Arc::clone(&granted),
            armed: true,
        };
        loop {
            let notified = notify.notified();
            if granted.load(Ordering::Acquire) {
                drop_guard.armed = false;
                return PriorityPermit {
                    gate: std::sync::Arc::clone(self),
                };
            }
            notified.await;
        }
    }
}

#[derive(Debug)]
struct PriorityPermit {
    gate: std::sync::Arc<PriorityGate>,
}

impl Drop for PriorityPermit {
    fn drop(&mut self) {
        self.gate.release_one();
    }
}

struct WaiterDropGuard<'a> {
    gate: &'a PriorityGate,
    priority: Priority,
    id: u64,
    granted: std::sync::Arc<AtomicBool>,
    armed: bool,
}

impl Drop for WaiterDropGuard<'_> {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        let mut state = self.gate.lock();
        if self.granted.load(Ordering::Acquire) {
            PriorityGate::release_locked(&mut state);
            return;
        }
        if let Some(queue) = state.waiters.get_mut(self.priority.bucket()) {
            queue.retain(|w| w.id != self.id);
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct Throttle {
    inflight_gate: Option<std::sync::Arc<PriorityGate>>,
    request_interval: Option<Duration>,
    token_rate: Option<f64>,
    state: std::sync::Arc<TokioMutex<ThrottleState>>,
}

#[derive(Debug)]
struct ThrottleState {
    next_request_at: tokio::time::Instant,
    tokens: f64,
    tokens_updated_at: tokio::time::Instant,
}

#[derive(Debug)]
pub(super) struct ThrottlePermit {
    _inflight: Option<PriorityPermit>,
}

/// Drop guard that rolls back a throttle reservation if `acquire()` is cancelled
/// while sleeping outside the mutex.
struct ReservationGuard<'a> {
    state: &'a std::sync::Arc<TokioMutex<ThrottleState>>,
    prev_next_request_at: Option<(tokio::time::Instant, tokio::time::Instant)>,
    reserved_tokens: Option<(f64, f64)>,
    armed: bool,
}

impl Drop for ReservationGuard<'_> {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        let Ok(mut state) = self.state.try_lock() else {
            return;
        };
        if let Some((prev, assigned)) = self.prev_next_request_at
            && state.next_request_at == assigned
        {
            state.next_request_at = prev;
        }
        if let Some((cost, capacity)) = self.reserved_tokens {
            state.tokens = (state.tokens + cost).min(capacity);
        }
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "token bucket rate math accepts IEEE-754 f64 rounding for counts > 2^53"
)]
const fn u64_to_f64(value: u64) -> f64 {
    value as f64
}

impl Throttle {
    pub(super) fn new(config: crate::client::ThrottleConfig) -> Self {
        let now = tokio::time::Instant::now();
        let inflight_gate = (config.max_inflight_requests > 0)
            .then(|| std::sync::Arc::new(PriorityGate::new(config.max_inflight_requests)));
        let request_interval = (config.max_requests_per_second > 0)
            .then(|| Duration::from_secs_f64(1.0 / f64::from(config.max_requests_per_second)));
        let token_rate = (config.max_estimated_tokens_per_second > 0)
            .then(|| f64::from(config.max_estimated_tokens_per_second));
        let initial_tokens = token_rate.unwrap_or(0.0);
        Self {
            inflight_gate,
            request_interval,
            token_rate,
            state: std::sync::Arc::new(TokioMutex::new(ThrottleState {
                next_request_at: now,
                tokens: initial_tokens,
                tokens_updated_at: now,
            })),
        }
    }

    pub(super) fn disabled() -> Self {
        Self::new(crate::client::ThrottleConfig::unlimited())
    }

    pub(super) async fn acquire(&self, estimated_tokens: u64) -> Result<ThrottlePermit, Error> {
        self.acquire_with_priority(estimated_tokens, Priority::Normal)
            .await
    }

    pub(super) async fn acquire_with_priority(
        &self,
        estimated_tokens: u64,
        priority: Priority,
    ) -> Result<ThrottlePermit, Error> {
        let inflight = match &self.inflight_gate {
            Some(gate) => Some(gate.acquire(priority).await),
            None => None,
        };
        if self.request_interval.is_none() && self.token_rate.is_none() {
            return Ok(ThrottlePermit {
                _inflight: inflight,
            });
        }
        let mut guard = ReservationGuard {
            state: &self.state,
            prev_next_request_at: None,
            reserved_tokens: None,
            armed: true,
        };
        let wait = {
            let mut state = self.state.lock().await;
            let now = tokio::time::Instant::now();
            let mut wait = Duration::ZERO;
            if let Some(interval) = self.request_interval {
                let prev = state.next_request_at;
                if prev > now {
                    wait = wait.max(prev.duration_since(now));
                }
                let assigned = prev.max(now) + interval;
                state.next_request_at = assigned;
                guard.prev_next_request_at = Some((prev, assigned));
            }
            if let Some(rate) = self.token_rate {
                let cost = u64_to_f64(estimated_tokens);
                let capacity = rate.max(cost);
                refill_tokens(&mut state, now, rate, capacity);
                if state.tokens < cost {
                    wait = wait.max(Duration::from_secs_f64((cost - state.tokens) / rate));
                }
                state.tokens -= cost;
                guard.reserved_tokens = Some((cost, capacity));
            }
            wait
        };
        // Release the mutex before sleeping so concurrent callers do not serialize behind us.
        if !wait.is_zero() {
            tokio::time::sleep(wait).await;
        }
        guard.armed = false;
        Ok(ThrottlePermit {
            _inflight: inflight,
        })
    }
}

fn refill_tokens(state: &mut ThrottleState, now: tokio::time::Instant, rate: f64, capacity: f64) {
    let elapsed = now
        .saturating_duration_since(state.tokens_updated_at)
        .as_secs_f64();
    if elapsed > 0.0 {
        state.tokens = (state.tokens + elapsed * rate).min(capacity);
        state.tokens_updated_at = now;
    }
}

pub(super) fn estimated_chat_tokens(body: &ChatBody) -> u64 {
    let input = body
        .messages
        .iter()
        .map(|message| {
            u64::try_from(message.role.chars().count() + message.content.chars().count() + 4)
                .unwrap_or(u64::MAX)
        })
        .fold(0u64, u64::saturating_add);
    // Generation is uncapped on the wire (ruling 2026-12-19: max_new is not a
    // thing) — the estimate covers input only; tiered KV absorbs output growth.
    input
}

#[cfg(test)]
mod tests {
    use super::{Throttle, estimated_chat_tokens};
    use crate::client::ThrottleConfig;
    use crate::transport::{ChatBody, Message};

    #[tokio::test]
    async fn inflight_limit_blocks_until_permit_is_released()
    -> Result<(), Box<dyn std::error::Error>> {
        let throttle = Throttle::new(ThrottleConfig::new(1, 0, 0));
        let first = throttle.acquire(1).await?;
        let blocked =
            tokio::time::timeout(std::time::Duration::from_millis(25), throttle.acquire(1)).await;
        assert!(blocked.is_err());
        drop(first);
        tokio::time::timeout(std::time::Duration::from_millis(100), throttle.acquire(1)).await??;
        Ok(())
    }

    #[tokio::test]
    async fn request_rate_spaces_generation_starts() -> Result<(), Box<dyn std::error::Error>> {
        let throttle = Throttle::new(ThrottleConfig::new(0, 20, 0));
        throttle.acquire(1).await?;
        let started = tokio::time::Instant::now();
        throttle.acquire(1).await?;
        assert!(started.elapsed() >= std::time::Duration::from_millis(35));
        Ok(())
    }

    #[tokio::test]
    async fn token_rate_reserves_estimated_tokens() -> Result<(), Box<dyn std::error::Error>> {
        let throttle = Throttle::new(ThrottleConfig::new(0, 0, 1000));
        throttle.acquire(1000).await?;
        let started = tokio::time::Instant::now();
        throttle.acquire(1000).await?;
        assert!(started.elapsed() >= std::time::Duration::from_millis(750));
        Ok(())
    }

    #[tokio::test]
    async fn cancelled_acquire_rolls_back_next_request_at() -> Result<(), Box<dyn std::error::Error>>
    {
        let throttle = Throttle::new(ThrottleConfig::new(0, 2, 0));
        // First request consumes slot immediately (500ms interval).
        throttle.acquire(1).await?;
        let after_first = throttle.state.lock().await.next_request_at;
        // Second request reserves next slot (+500ms) and is cancelled during sleep.
        let cancelled =
            tokio::time::timeout(std::time::Duration::from_millis(20), throttle.acquire(1)).await;
        assert!(cancelled.is_err());
        let after_cancel = throttle.state.lock().await.next_request_at;
        assert_eq!(after_cancel, after_first);
        Ok(())
    }

    #[test]
    fn token_estimate_counts_input_chars_only() {
        let body = ChatBody::streaming(
            "model".into(),
            vec![
                Message {
                    role: "system".into(),
                    content: "abcd".into(),
                },
                Message {
                    role: "user".into(),
                    content: "林青".into(),
                },
            ],
            0.0,
        );
        // 生成无帽后估值只含输入（输出不再预留）。
        assert_eq!(estimated_chat_tokens(&body), (6 + 4 + 4) + (4 + 2 + 4));
    }

    #[test]
    fn seed_serializes_when_some_and_omits_when_none() {
        let mut body = ChatBody::streaming(
            "model".into(),
            vec![Message {
                role: "user".into(),
                content: "hi".into(),
            }],
            0.0,
        );
        let without = serde_json::to_value(&body).unwrap_or(serde_json::Value::Null);
        assert!(without.get("seed").is_none());

        body.seed = Some(42);
        let with_seed = serde_json::to_value(&body).unwrap_or(serde_json::Value::Null);
        assert_eq!(
            with_seed.get("seed").and_then(serde_json::Value::as_u64),
            Some(42)
        );
    }

    #[tokio::test]
    async fn priority_queue_wakes_critical_before_normal_and_background()
    -> Result<(), Box<dyn std::error::Error>> {
        use super::Priority;
        use std::sync::{Arc, Mutex};

        let throttle = Arc::new(Throttle::new(ThrottleConfig::new(1, 0, 0)));
        let holder = throttle.acquire_with_priority(1, Priority::Normal).await?;
        let order: Arc<Mutex<Vec<Priority>>> = Arc::new(Mutex::new(Vec::new()));

        let spawn_waiter = |prio: Priority, gate: Arc<Throttle>, log: Arc<Mutex<Vec<Priority>>>| {
            tokio::spawn(async move {
                let permit = gate.acquire_with_priority(1, prio).await;
                if permit.is_ok()
                    && let Ok(mut guard) = log.lock()
                {
                    guard.push(prio);
                }
                tokio::task::yield_now().await;
                drop(permit);
            })
        };

        let bg = spawn_waiter(
            Priority::Background,
            Arc::clone(&throttle),
            Arc::clone(&order),
        );
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        let norm = spawn_waiter(Priority::Normal, Arc::clone(&throttle), Arc::clone(&order));
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        let crit = spawn_waiter(
            Priority::Critical,
            Arc::clone(&throttle),
            Arc::clone(&order),
        );
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;

        drop(holder);
        crit.await?;
        norm.await?;
        bg.await?;

        let seen = order
            .lock()
            .map_err(|_p| std::io::Error::other("order mutex poisoned"))?
            .clone();
        assert_eq!(
            seen,
            vec![Priority::Critical, Priority::Normal, Priority::Background]
        );
        Ok(())
    }

    #[tokio::test]
    async fn priority_waiter_cancellation_does_not_leak_permit()
    -> Result<(), Box<dyn std::error::Error>> {
        use super::Priority;

        let throttle = Throttle::new(ThrottleConfig::new(1, 0, 0));
        let holder = throttle
            .acquire_with_priority(1, Priority::Critical)
            .await?;

        // Queue a waiter and cancel it while waiting.
        let cancelled = tokio::time::timeout(
            std::time::Duration::from_millis(15),
            throttle.acquire_with_priority(1, Priority::Background),
        )
        .await;
        assert!(cancelled.is_err());

        // Release holder; a subsequent Normal waiter must acquire cleanly.
        drop(holder);
        let next = tokio::time::timeout(
            std::time::Duration::from_millis(100),
            throttle.acquire_with_priority(1, Priority::Normal),
        )
        .await??;
        drop(next);
        Ok(())
    }
}
