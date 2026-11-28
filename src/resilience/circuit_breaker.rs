//! Per-provider circuit breaker (Closed -> Open -> Half-Open).

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::error::AppError;

#[derive(Debug, Clone, Copy)]
enum BreakerState {
    Closed { consecutive_failures: u32 },
    Open { opened_at: Instant },
    HalfOpen,
}

/// Manages circuit breaker state machines keyed by upstream provider name.
#[derive(Debug)]
pub struct CircuitBreakerRegistry {
    failure_threshold: u32,
    open_duration: Duration,
    states: Mutex<BTreeMap<String, BreakerState>>,
}

impl CircuitBreakerRegistry {
    /// Creates a new [`CircuitBreakerRegistry`].
    #[must_use]
    pub fn new(failure_threshold: u32, open_duration: Duration) -> Self {
        Self {
            failure_threshold: failure_threshold.max(1),
            open_duration,
            states: Mutex::new(BTreeMap::new()),
        }
    }

    /// Checks whether a request to `provider` is allowed.
    pub fn check(&self, provider: &str) -> Result<(), AppError> {
        let mut guard = self
            .states
            .lock()
            .map_err(|_| AppError::Internal("circuit breaker lock poisoned".into()))?;

        let state = guard
            .entry(provider.to_string())
            .or_insert(BreakerState::Closed {
                consecutive_failures: 0,
            });

        match *state {
            BreakerState::Closed { .. } | BreakerState::HalfOpen => Ok(()),
            BreakerState::Open { opened_at } => {
                if opened_at.elapsed() >= self.open_duration {
                    *state = BreakerState::HalfOpen;
                    Ok(())
                } else {
                    Err(AppError::CircuitOpen {
                        provider: provider.to_string(),
                    })
                }
            }
        }
    }

    /// Records a successful call, closing the circuit.
    pub fn record_success(&self, provider: &str) {
        if let Ok(mut guard) = self.states.lock() {
            guard.insert(
                provider.to_string(),
                BreakerState::Closed {
                    consecutive_failures: 0,
                },
            );
        }
    }

    /// Records a failed call, tripping the circuit to Open if threshold is reached.
    pub fn record_failure(&self, provider: &str) {
        if let Ok(mut guard) = self.states.lock() {
            let state = guard
                .entry(provider.to_string())
                .or_insert(BreakerState::Closed {
                    consecutive_failures: 0,
                });

            match *state {
                BreakerState::Closed {
                    consecutive_failures,
                } => {
                    let next = consecutive_failures.saturating_add(1);
                    if next >= self.failure_threshold {
                        *state = BreakerState::Open {
                            opened_at: Instant::now(),
                        };
                    } else {
                        *state = BreakerState::Closed {
                            consecutive_failures: next,
                        };
                    }
                }
                BreakerState::HalfOpen | BreakerState::Open { .. } => {
                    *state = BreakerState::Open {
                        opened_at: Instant::now(),
                    };
                }
            }
        }
    }

    /// Returns `(provider, state_label)` pairs for health and metrics reporting.
    #[must_use]
    pub fn snapshot(&self) -> Vec<(String, &'static str)> {
        let Ok(guard) = self.states.lock() else {
            return Vec::new();
        };
        guard
            .iter()
            .map(|(provider, state)| {
                let label = match state {
                    BreakerState::Closed { .. } => "closed",
                    BreakerState::Open { opened_at } => {
                        if opened_at.elapsed() >= self.open_duration {
                            "half_open"
                        } else {
                            "open"
                        }
                    }
                    BreakerState::HalfOpen => "half_open",
                };
                (provider.clone(), label)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trips_open_and_recovers_after_cooldown() {
        let cb = CircuitBreakerRegistry::new(2, Duration::from_millis(20));
        assert!(cb.check("weather").is_ok());
        cb.record_failure("weather");
        assert!(cb.check("weather").is_ok());
        cb.record_failure("weather");
        assert!(matches!(
            cb.check("weather"),
            Err(AppError::CircuitOpen { .. })
        ));

        std::thread::sleep(Duration::from_millis(30));
        assert!(cb.check("weather").is_ok()); // HalfOpen probe
        cb.record_success("weather");
        assert!(cb.check("weather").is_ok());
    }

    #[test]
    fn half_open_failure_reopens_circuit() {
        let cb = CircuitBreakerRegistry::new(1, Duration::from_millis(15));
        cb.record_failure("news");
        assert!(cb.check("news").is_err());

        std::thread::sleep(Duration::from_millis(25));
        assert!(cb.check("news").is_ok()); // HalfOpen
        cb.record_failure("news");
        assert!(cb.check("news").is_err());
    }
}
