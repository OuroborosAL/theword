//! 轻量并发安全三态熔断器（`Closed → Open → HalfOpen → Closed`）。

use std::time::Duration;

use crate::error::Error;

/// 熔断器打开态的哨兵 `body_head` 字面（供 `jsonsafe` 快速失败不重试）。
pub(crate) const CIRCUIT_OPEN_MARKER: &str = "circuit breaker open";

/// 熔断器配置（`failure_threshold == 0` 表示禁用）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CircuitConfig {
    /// 连续瞬态/服务端失败达到此阈值后熔断器打开（`0` = 禁用）。
    pub failure_threshold: u32,
    /// 打开态持续冷却时长，过后进入 `HalfOpen` 放行单次探测。
    pub cooldown: Duration,
}

impl CircuitConfig {
    /// 构造启用态熔断器配置。
    #[must_use]
    pub const fn new(failure_threshold: u32, cooldown: Duration) -> Self {
        Self {
            failure_threshold,
            cooldown,
        }
    }

    /// 构造禁用态配置（缺省行为，不影响既有调用）。
    #[must_use]
    pub const fn disabled() -> Self {
        Self {
            failure_threshold: 0,
            cooldown: Duration::ZERO,
        }
    }
}

/// 熔断器三态。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CircuitState {
    /// 正常放行。
    Closed,
    /// 快速失败，拒绝请求直至冷却到期。
    Open,
    /// 冷却到期，仅放行单次探测请求。
    HalfOpen,
}

#[derive(Debug)]
struct CircuitInner {
    state: CircuitState,
    consecutive_failures: u32,
    opened_at: Option<tokio::time::Instant>,
    probe_in_flight: bool,
}

/// 轻量并发安全三态熔断器（`Closed → Open → HalfOpen → Closed`）。
#[derive(Clone, Debug)]
pub struct CircuitBreaker {
    config: CircuitConfig,
    inner: std::sync::Arc<std::sync::Mutex<CircuitInner>>,
}

pub(super) struct CircuitProbeGuard<'a> {
    breaker: &'a CircuitBreaker,
    pub(super) armed: bool,
}

impl Drop for CircuitProbeGuard<'_> {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        let mut inner = self.breaker.lock();
        if inner.state == CircuitState::HalfOpen {
            inner.probe_in_flight = false;
        }
    }
}

impl CircuitBreaker {
    /// 创建熔断器实例（初始为 `Closed`）。
    #[must_use]
    pub fn new(config: CircuitConfig) -> Self {
        Self {
            config,
            inner: std::sync::Arc::new(std::sync::Mutex::new(CircuitInner {
                state: CircuitState::Closed,
                consecutive_failures: 0,
                opened_at: None,
                probe_in_flight: false,
            })),
        }
    }

    /// 创建禁用态熔断器。
    #[must_use]
    pub fn disabled() -> Self {
        Self::new(CircuitConfig::disabled())
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, CircuitInner> {
        match self.inner.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    /// 当前熔断状态（若已冷却到期，只读查询也反映 `HalfOpen`）。
    #[must_use]
    pub fn state(&self) -> CircuitState {
        if self.config.failure_threshold == 0 {
            return CircuitState::Closed;
        }
        let inner = self.lock();
        if inner.state == CircuitState::Open
            && let Some(opened_at) = inner.opened_at
            && opened_at.elapsed() >= self.config.cooldown
        {
            return CircuitState::HalfOpen;
        }
        inner.state
    }

    /// 请求前检查：打开态或探测占满时立即返回 `Err(Error::BadStatusRetry { status: 503, .. })`。
    pub fn check(&self) -> Result<(), Error> {
        if self.config.failure_threshold == 0 {
            return Ok(());
        }
        let mut inner = self.lock();
        match inner.state {
            CircuitState::Closed => Ok(()),
            CircuitState::Open => {
                if let Some(opened_at) = inner.opened_at {
                    let elapsed = opened_at.elapsed();
                    if elapsed >= self.config.cooldown {
                        inner.state = CircuitState::HalfOpen;
                        inner.probe_in_flight = true;
                        return Ok(());
                    }
                    let remain = self.config.cooldown.saturating_sub(elapsed);
                    let secs = remain.as_secs().max(1);
                    return Err(Error::BadStatusRetry {
                        status: 503,
                        retry_after_s: Some(secs),
                        body_head: CIRCUIT_OPEN_MARKER.to_owned(),
                    });
                }
                Err(Error::BadStatusRetry {
                    status: 503,
                    retry_after_s: None,
                    body_head: CIRCUIT_OPEN_MARKER.to_owned(),
                })
            }
            CircuitState::HalfOpen => {
                if inner.probe_in_flight {
                    return Err(Error::BadStatusRetry {
                        status: 503,
                        retry_after_s: Some(1),
                        body_head: CIRCUIT_OPEN_MARKER.to_owned(),
                    });
                }
                inner.probe_in_flight = true;
                Ok(())
            }
        }
    }

    pub(super) fn acquire_probe_guard(&self) -> CircuitProbeGuard<'_> {
        CircuitProbeGuard {
            breaker: self,
            armed: self.config.failure_threshold > 0,
        }
    }

    /// 记录一次成功请求：重置计数并回到 `Closed`。
    pub fn record_success(&self) {
        if self.config.failure_threshold == 0 {
            return;
        }
        let mut inner = self.lock();
        inner.state = CircuitState::Closed;
        inner.consecutive_failures = 0;
        inner.opened_at = None;
        inner.probe_in_flight = false;
    }

    /// 记录一次可熔断失败：累计达阈值或探测失败时切至 `Open`。
    pub fn record_failure(&self) {
        if self.config.failure_threshold == 0 {
            return;
        }
        let now = tokio::time::Instant::now();
        let mut inner = self.lock();
        match inner.state {
            CircuitState::HalfOpen => {
                inner.state = CircuitState::Open;
                inner.opened_at = Some(now);
                inner.probe_in_flight = false;
            }
            CircuitState::Closed => {
                inner.consecutive_failures = inner.consecutive_failures.saturating_add(1);
                if inner.consecutive_failures >= self.config.failure_threshold {
                    inner.state = CircuitState::Open;
                    inner.opened_at = Some(now);
                    inner.probe_in_flight = false;
                }
            }
            CircuitState::Open => {
                inner.opened_at = Some(now);
                inner.probe_in_flight = false;
            }
        }
    }
}

/// Same 502 / `structured_output_failed` class that jsonsafe treats as a soft fail.
pub(super) fn is_structured_output_failure(err: &Error) -> bool {
    matches!(err, Error::BadStatus { status: 502, .. })
        || matches!(err, Error::StreamError { code, .. } if code == "structured_output_failed")
}

pub(super) fn should_trip_circuit(err: &Error) -> bool {
    if is_structured_output_failure(err) {
        return false;
    }
    match err {
        Error::BadStatusRetry { body_head, .. } => body_head != CIRCUIT_OPEN_MARKER,
        Error::BadStatus { status, .. } => *status >= 500,
        Error::StreamIdle { .. } | Error::QueueBudget { .. } | Error::Incomplete { .. } => true,
        Error::Transport(e) => e.is_timeout() || e.is_connect(),
        Error::StreamError { kind, code, .. } => {
            kind.contains("server_error") || code == "internal_error"
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {

    #[tokio::test]
    async fn circuit_breaker_transitions_closed_open_half_open_closed() {
        use super::{CIRCUIT_OPEN_MARKER, CircuitBreaker, CircuitConfig, CircuitState};
        use crate::error::Error;
        use std::time::Duration;

        let breaker = CircuitBreaker::new(CircuitConfig::new(2, Duration::from_millis(40)));
        assert_eq!(breaker.state(), CircuitState::Closed);
        assert!(breaker.check().is_ok());

        // 1st failure keeps Closed; 2nd failure trips Open.
        breaker.record_failure();
        assert_eq!(breaker.state(), CircuitState::Closed);
        breaker.record_failure();
        assert_eq!(breaker.state(), CircuitState::Open);

        // Open state fails fast with synthetic 503 marker.
        let err = breaker.check().err();
        assert!(matches!(
            err,
            Some(Error::BadStatusRetry { status: 503, body_head, .. }) if body_head == CIRCUIT_OPEN_MARKER
        ));

        // After cooldown, transitions to HalfOpen allowing exactly one probe.
        tokio::time::sleep(Duration::from_millis(60)).await;
        assert_eq!(breaker.state(), CircuitState::HalfOpen);
        assert!(breaker.check().is_ok());
        assert_eq!(breaker.state(), CircuitState::HalfOpen);
        // Second concurrent probe fails fast while first probe is in flight.
        assert!(breaker.check().is_err());

        // Dropping probe guard releases in-flight flag without wedging HalfOpen.
        let guard = breaker.acquire_probe_guard();
        drop(guard);
        assert!(breaker.check().is_ok());

        // Probe failure re-opens circuit.
        breaker.record_failure();
        assert_eq!(breaker.state(), CircuitState::Open);

        // Wait cooldown again, probe succeeds -> returns Closed.
        tokio::time::sleep(Duration::from_millis(60)).await;
        assert!(breaker.check().is_ok());
        breaker.record_success();
        assert_eq!(breaker.state(), CircuitState::Closed);
        assert!(breaker.check().is_ok());
    }
}
