//! Public API provider clients and shared caching/resilience orchestration.

pub mod earthquakes;
pub mod fx;
pub mod holidays;
pub mod news;
pub mod weather;

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::Serialize;

use crate::config::AppConfig;
use crate::error::AppError;
use crate::resilience::cache::TtlCache;
use crate::resilience::circuit_breaker::CircuitBreakerRegistry;
use crate::resilience::retry::{execute_with_retry, RetryError};
use crate::telemetry::MetricsRegistry;

/// Shared state passed to all public API providers and HTTP handlers.
#[derive(Clone)]
pub struct AppState {
    pub config: Arc<AppConfig>,
    pub http: reqwest::Client,
    pub cache: Arc<TtlCache<serde_json::Value>>,
    pub circuit_breakers: Arc<CircuitBreakerRegistry>,
    pub metrics: Arc<MetricsRegistry>,
}

/// Wrapper indicating whether a response payload came from the TTL cache.
#[derive(Debug, Clone)]
pub struct CachedResult<T> {
    pub data: T,
    pub cached: bool,
}

impl AppState {
    /// Constructs [`AppState`] from a validated [`AppConfig`].
    pub fn new(config: AppConfig) -> Result<Self, AppError> {
        let http = reqwest::Client::builder()
            .timeout(config.upstream_timeout())
            .user_agent(concat!("homepulse/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| AppError::Internal(format!("failed to build HTTP client: {e}")))?;

        let cache = TtlCache::new(config.resilience.cache_max_entries);
        let circuit_breakers = CircuitBreakerRegistry::new(
            config.resilience.cb_failure_threshold,
            Duration::from_secs(config.resilience.cb_open_secs),
        );

        Ok(Self {
            config: Arc::new(config),
            http,
            cache: Arc::new(cache),
            circuit_breakers: Arc::new(circuit_breakers),
            metrics: Arc::new(MetricsRegistry::new()),
        })
    }

    /// Returns cached data if fresh; otherwise computes `loader`, caches it, and returns it.
    pub async fn cached_or_fetch<T, F, Fut>(
        &self,
        provider: &str,
        cache_key: String,
        ttl: Duration,
        loader: F,
    ) -> Result<CachedResult<T>, AppError>
    where
        T: Serialize + DeserializeOwned,
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<T, AppError>>,
    {
        if let Some(raw) = self.cache.get(&cache_key) {
            if let Ok(parsed) = serde_json::from_value::<T>(raw) {
                self.metrics.record_cache_hit(provider);
                return Ok(CachedResult {
                    data: parsed,
                    cached: true,
                });
            }
        }

        self.metrics.record_cache_miss(provider);
        let data = loader().await?;
        if let Ok(val) = serde_json::to_value(&data) {
            self.cache.insert(cache_key, val, ttl);
        }
        Ok(CachedResult {
            data,
            cached: false,
        })
    }

    /// Fetches JSON from an upstream GET endpoint protected by circuit breaker and retries.
    pub async fn fetch_json<T: DeserializeOwned>(
        &self,
        provider: &str,
        url: &str,
    ) -> Result<T, AppError> {
        self.circuit_breakers.check(provider)?;
        self.metrics.record_upstream_request(provider);

        let max_retries = self.config.resilience.retry_max_attempts;
        let client = &self.http;

        let result = execute_with_retry(max_retries, || async {
            let response = match client.get(url).send().await {
                Ok(resp) => resp,
                Err(err) if err.is_timeout() => {
                    return Err(RetryError::Retryable(AppError::UpstreamTimeout {
                        provider: provider.to_string(),
                    }));
                }
                Err(err) => {
                    return Err(RetryError::Retryable(AppError::UpstreamFailure {
                        provider: provider.to_string(),
                        status: None,
                        message: err.to_string(),
                    }));
                }
            };

            let status = response.status();
            if status.as_u16() == 429 || status.is_server_error() {
                return Err(RetryError::Retryable(AppError::UpstreamFailure {
                    provider: provider.to_string(),
                    status: Some(status.as_u16()),
                    message: format!("upstream returned HTTP {status}"),
                }));
            }
            if status.as_u16() == 404 {
                return Err(RetryError::Terminal(AppError::NotFound(format!(
                    "resource not found at upstream provider '{provider}'"
                ))));
            }
            if !status.is_success() {
                return Err(RetryError::Terminal(AppError::UpstreamFailure {
                    provider: provider.to_string(),
                    status: Some(status.as_u16()),
                    message: format!("upstream returned HTTP {status}"),
                }));
            }

            response.json::<T>().await.map_err(|err| {
                RetryError::Terminal(AppError::UpstreamFailure {
                    provider: provider.to_string(),
                    status: Some(status.as_u16()),
                    message: format!("invalid JSON payload: {err}"),
                })
            })
        })
        .await;

        match result {
            Ok(data) => {
                self.circuit_breakers.record_success(provider);
                Ok(data)
            }
            Err(err) => {
                // Only count transport/5xx/timeout failures toward tripping the circuit breaker.
                if !matches!(err, AppError::NotFound(_) | AppError::BadRequest(_)) {
                    self.circuit_breakers.record_failure(provider);
                    self.metrics.record_upstream_error(provider);
                }
                Err(err)
            }
        }
    }
}

/// Minimal percent-encoding for URL query parameter values.
#[must_use]
pub fn url_encode(input: &str) -> String {
    let mut encoded = String::with_capacity(input.len());
    for byte in input.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(char::from(*byte));
            }
            b' ' => encoded.push_str("%20"),
            _ => {
                use std::fmt::Write as _;
                let _ = write!(encoded, "%{byte:02X}");
            }
        }
    }
    encoded
}
