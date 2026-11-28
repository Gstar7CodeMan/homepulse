//! Structured logging setup and lightweight Prometheus-compatible metrics.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use tracing_subscriber::EnvFilter;

use crate::config::LogFormat;

/// Initializes global `tracing` subscriber according to `RUST_LOG` and [`LogFormat`].
pub fn init_tracing(format: LogFormat) {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("homepulse=info,tower_http=info"));

    match format {
        LogFormat::Json => {
            let _ = tracing_subscriber::fmt()
                .with_env_filter(filter)
                .json()
                .with_current_span(true)
                .try_init();
        }
        LogFormat::Pretty => {
            let _ = tracing_subscriber::fmt()
                .with_env_filter(filter)
                .compact()
                .try_init();
        }
    }
}

/// Thread-safe in-process metrics collector rendered in Prometheus text format.
#[derive(Debug, Default)]
pub struct MetricsRegistry {
    http_requests_total: AtomicU64,
    cache_hits: Mutex<BTreeMap<String, u64>>,
    cache_misses: Mutex<BTreeMap<String, u64>>,
    upstream_requests: Mutex<BTreeMap<String, u64>>,
    upstream_errors: Mutex<BTreeMap<String, u64>>,
}

impl MetricsRegistry {
    /// Creates an empty [`MetricsRegistry`].
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Increments the total HTTP request counter.
    pub fn record_http_request(&self) {
        self.http_requests_total.fetch_add(1, Ordering::Relaxed);
    }

    /// Increments cache hit counter for a provider.
    pub fn record_cache_hit(&self, provider: &str) {
        increment_map(&self.cache_hits, provider);
    }

    /// Increments cache miss counter for a provider.
    pub fn record_cache_miss(&self, provider: &str) {
        increment_map(&self.cache_misses, provider);
    }

    /// Increments upstream request counter for a provider.
    pub fn record_upstream_request(&self, provider: &str) {
        increment_map(&self.upstream_requests, provider);
    }

    /// Increments upstream failure counter for a provider.
    pub fn record_upstream_error(&self, provider: &str) {
        increment_map(&self.upstream_errors, provider);
    }

    /// Renders all collected metrics in Prometheus 0.0.4 text exposition format.
    #[must_use]
    pub fn render_prometheus(&self, cb_states: &[(String, &str)], cache_entries: usize) -> String {
        let mut out = String::with_capacity(1024);

        let _ = writeln!(
            out,
            "# HELP homepulse_http_requests_total Total HTTP requests processed.\n\
             # TYPE homepulse_http_requests_total counter\n\
             homepulse_http_requests_total {}",
            self.http_requests_total.load(Ordering::Relaxed)
        );

        let _ = writeln!(
            out,
            "# HELP homepulse_cache_entries Current number of entries in the TTL cache.\n\
             # TYPE homepulse_cache_entries gauge\n\
             homepulse_cache_entries {cache_entries}"
        );

        write_provider_counter(
            &mut out,
            "homepulse_cache_hits_total",
            "Total TTL cache hits by provider.",
            &self.cache_hits,
        );
        write_provider_counter(
            &mut out,
            "homepulse_cache_misses_total",
            "Total TTL cache misses by provider.",
            &self.cache_misses,
        );
        write_provider_counter(
            &mut out,
            "homepulse_upstream_requests_total",
            "Total upstream API calls attempted by provider.",
            &self.upstream_requests,
        );
        write_provider_counter(
            &mut out,
            "homepulse_upstream_errors_total",
            "Total upstream API errors by provider.",
            &self.upstream_errors,
        );

        let _ = writeln!(
            out,
            "# HELP homepulse_circuit_breaker_open Whether provider circuit breaker is open (1) or not (0).\n\
             # TYPE homepulse_circuit_breaker_open gauge"
        );
        for (provider, state) in cb_states {
            let val = i32::from(*state == "open");
            let _ = writeln!(
                out,
                "homepulse_circuit_breaker_open{{provider=\"{provider}\"}} {val}"
            );
        }

        out
    }
}

fn increment_map(lock: &Mutex<BTreeMap<String, u64>>, key: &str) {
    if let Ok(mut guard) = lock.lock() {
        *guard.entry(key.to_string()).or_insert(0) += 1;
    }
}

fn write_provider_counter(
    out: &mut String,
    name: &str,
    help: &str,
    lock: &Mutex<BTreeMap<String, u64>>,
) {
    let _ = writeln!(out, "# HELP {name} {help}\n# TYPE {name} counter");
    if let Ok(guard) = lock.lock() {
        for (provider, count) in guard.iter() {
            let _ = writeln!(out, "{name}{{provider=\"{provider}\"}} {count}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_prometheus_metrics() {
        let reg = MetricsRegistry::new();
        reg.record_http_request();
        reg.record_cache_hit("weather");
        reg.record_upstream_error("news");
        let text = reg.render_prometheus(&[("weather".into(), "closed")], 4);
        assert!(text.contains("homepulse_http_requests_total 1"));
        assert!(text.contains("homepulse_cache_hits_total{provider=\"weather\"} 1"));
        assert!(text.contains("homepulse_cache_entries 4"));
        assert!(text.contains("homepulse_circuit_breaker_open{provider=\"weather\"} 0"));
    }
}
