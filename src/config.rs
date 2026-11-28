//! Application configuration loaded from environment variables with validation.

use std::collections::HashMap;
use std::env;
use std::time::Duration;

use serde::Serialize;

use crate::error::AppError;

/// Logging output format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LogFormat {
    Pretty,
    Json,
}

/// Top-level validated application configuration.
#[derive(Debug, Clone, Serialize)]
pub struct AppConfig {
    pub server: ServerConfig,
    pub defaults: DefaultsConfig,
    pub resilience: ResilienceConfig,
    pub upstreams: UpstreamUrlsConfig,
    #[serde(skip_serializing)]
    pub api_key: Option<String>,
}

/// HTTP server settings.
#[derive(Debug, Clone, Serialize)]
pub struct ServerConfig {
    pub host: String,
    pub port: u16,
    pub request_timeout_secs: u64,
    pub log_format: LogFormat,
}

/// Default location, currency, and topic values for home-lab use.
#[derive(Debug, Clone, Serialize)]
pub struct DefaultsConfig {
    pub city: String,
    pub lat: f64,
    pub lon: f64,
    pub country: String,
    pub currency: String,
    pub news_topic: String,
}

/// Cache, retry, timeout, and circuit-breaker parameters.
#[derive(Debug, Clone, Serialize)]
pub struct ResilienceConfig {
    pub upstream_timeout_ms: u64,
    pub retry_max_attempts: u32,
    pub cache_ttl_weather_secs: u64,
    pub cache_ttl_news_secs: u64,
    pub cache_ttl_fx_secs: u64,
    pub cache_ttl_holidays_secs: u64,
    pub cache_ttl_earthquakes_secs: u64,
    pub cache_max_entries: usize,
    pub cb_failure_threshold: u32,
    pub cb_open_secs: u64,
}

/// Base URLs for upstream public APIs (overridable for testing/mirrors).
#[derive(Debug, Clone, Serialize)]
pub struct UpstreamUrlsConfig {
    pub weather_base_url: String,
    pub geocoding_base_url: String,
    pub hn_base_url: String,
    pub spaceflight_base_url: String,
    pub fx_base_url: String,
    pub holidays_base_url: String,
    pub earthquakes_base_url: String,
}

impl AppConfig {
    /// Loads `.env` if present and builds a validated [`AppConfig`] from process environment.
    pub fn from_env() -> Result<Self, AppError> {
        let _ = dotenvy::dotenv();
        let vars: HashMap<String, String> = env::vars().collect();
        Self::from_map(&vars)
    }

    /// Builds and validates [`AppConfig`] from an arbitrary key-value map.
    pub fn from_map(vars: &HashMap<String, String>) -> Result<Self, AppError> {
        let get_str = |key: &str, default: &str| -> String {
            vars.get(key)
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| default.to_string())
        };

        let parse_num =
            |key: &str, default: &str| -> Result<String, AppError> { Ok(get_str(key, default)) };

        let port: u16 = parse_num("HOMEPULSE_PORT", "8080")?
            .parse()
            .map_err(|_| AppError::Internal("HOMEPULSE_PORT must be a valid u16".into()))?;
        if port == 0 {
            return Err(AppError::Internal(
                "HOMEPULSE_PORT must be greater than 0".into(),
            ));
        }

        let request_timeout_secs: u64 = parse_num("HOMEPULSE_REQUEST_TIMEOUT_SECS", "10")?
            .parse()
            .map_err(|_| AppError::Internal("HOMEPULSE_REQUEST_TIMEOUT_SECS invalid".into()))?;
        if request_timeout_secs == 0 {
            return Err(AppError::Internal(
                "HOMEPULSE_REQUEST_TIMEOUT_SECS must be > 0".into(),
            ));
        }

        let log_format = match get_str("HOMEPULSE_LOG_FORMAT", "pretty")
            .to_ascii_lowercase()
            .as_str()
        {
            "pretty" => LogFormat::Pretty,
            "json" => LogFormat::Json,
            other => {
                return Err(AppError::Internal(format!(
                    "HOMEPULSE_LOG_FORMAT must be 'pretty' or 'json', got '{other}'"
                )));
            }
        };

        let lat: f64 = get_str("HOMEPULSE_DEFAULT_LAT", "40.7128")
            .parse()
            .map_err(|_| AppError::Internal("HOMEPULSE_DEFAULT_LAT must be a float".into()))?;
        let lon: f64 = get_str("HOMEPULSE_DEFAULT_LON", "-74.0060")
            .parse()
            .map_err(|_| AppError::Internal("HOMEPULSE_DEFAULT_LON must be a float".into()))?;
        if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
            return Err(AppError::Internal(
                "Default coordinates out of valid geographic bounds".into(),
            ));
        }

        let country = get_str("HOMEPULSE_DEFAULT_COUNTRY", "US").to_ascii_uppercase();
        if country.len() != 2 || !country.chars().all(|c| c.is_ascii_alphabetic()) {
            return Err(AppError::Internal(
                "HOMEPULSE_DEFAULT_COUNTRY must be a 2-letter ISO code".into(),
            ));
        }

        let currency = get_str("HOMEPULSE_DEFAULT_CURRENCY", "USD").to_ascii_uppercase();
        if currency.len() != 3 || !currency.chars().all(|c| c.is_ascii_alphabetic()) {
            return Err(AppError::Internal(
                "HOMEPULSE_DEFAULT_CURRENCY must be a 3-letter ISO currency code".into(),
            ));
        }

        let upstream_timeout_ms: u64 = get_str("HOMEPULSE_UPSTREAM_TIMEOUT_MS", "4000")
            .parse()
            .map_err(|_| AppError::Internal("HOMEPULSE_UPSTREAM_TIMEOUT_MS invalid".into()))?;
        let retry_max_attempts: u32 = get_str("HOMEPULSE_RETRY_MAX_ATTEMPTS", "2")
            .parse()
            .map_err(|_| AppError::Internal("HOMEPULSE_RETRY_MAX_ATTEMPTS invalid".into()))?;
        let cache_ttl_weather_secs: u64 = get_str("HOMEPULSE_CACHE_TTL_WEATHER_SECS", "300")
            .parse()
            .map_err(|_| AppError::Internal("HOMEPULSE_CACHE_TTL_WEATHER_SECS invalid".into()))?;
        let cache_ttl_news_secs: u64 = get_str("HOMEPULSE_CACHE_TTL_NEWS_SECS", "180")
            .parse()
            .map_err(|_| AppError::Internal("HOMEPULSE_CACHE_TTL_NEWS_SECS invalid".into()))?;
        let cache_ttl_fx_secs: u64 = get_str("HOMEPULSE_CACHE_TTL_FX_SECS", "900")
            .parse()
            .map_err(|_| AppError::Internal("HOMEPULSE_CACHE_TTL_FX_SECS invalid".into()))?;
        let cache_ttl_holidays_secs: u64 = get_str("HOMEPULSE_CACHE_TTL_HOLIDAYS_SECS", "86400")
            .parse()
            .map_err(|_| AppError::Internal("HOMEPULSE_CACHE_TTL_HOLIDAYS_SECS invalid".into()))?;
        let cache_ttl_earthquakes_secs: u64 =
            get_str("HOMEPULSE_CACHE_TTL_EARTHQUAKES_SECS", "300")
                .parse()
                .map_err(|_| {
                    AppError::Internal("HOMEPULSE_CACHE_TTL_EARTHQUAKES_SECS invalid".into())
                })?;
        let cache_max_entries: usize = get_str("HOMEPULSE_CACHE_MAX_ENTRIES", "256")
            .parse()
            .map_err(|_| AppError::Internal("HOMEPULSE_CACHE_MAX_ENTRIES invalid".into()))?;
        let cb_failure_threshold: u32 = get_str("HOMEPULSE_CB_FAILURE_THRESHOLD", "3")
            .parse()
            .map_err(|_| AppError::Internal("HOMEPULSE_CB_FAILURE_THRESHOLD invalid".into()))?;
        let cb_open_secs: u64 = get_str("HOMEPULSE_CB_OPEN_SECS", "30")
            .parse()
            .map_err(|_| AppError::Internal("HOMEPULSE_CB_OPEN_SECS invalid".into()))?;

        if upstream_timeout_ms == 0 || cache_max_entries == 0 || cb_failure_threshold == 0 {
            return Err(AppError::Internal(
                "upstream_timeout_ms, cache_max_entries, and cb_failure_threshold must be > 0"
                    .into(),
            ));
        }

        let api_key = vars
            .get("HOMEPULSE_API_KEY")
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty());

        Ok(Self {
            server: ServerConfig {
                host: get_str("HOMEPULSE_HOST", "0.0.0.0"),
                port,
                request_timeout_secs,
                log_format,
            },
            defaults: DefaultsConfig {
                city: get_str("HOMEPULSE_DEFAULT_CITY", "New York"),
                lat,
                lon,
                country,
                currency,
                news_topic: get_str("HOMEPULSE_DEFAULT_NEWS_TOPIC", "technology"),
            },
            resilience: ResilienceConfig {
                upstream_timeout_ms,
                retry_max_attempts,
                cache_ttl_weather_secs,
                cache_ttl_news_secs,
                cache_ttl_fx_secs,
                cache_ttl_holidays_secs,
                cache_ttl_earthquakes_secs,
                cache_max_entries,
                cb_failure_threshold,
                cb_open_secs,
            },
            upstreams: UpstreamUrlsConfig {
                weather_base_url: trim_trailing_slash(&get_str(
                    "HOMEPULSE_WEATHER_BASE_URL",
                    "https://api.open-meteo.com",
                )),
                geocoding_base_url: trim_trailing_slash(&get_str(
                    "HOMEPULSE_GEOCODING_BASE_URL",
                    "https://geocoding-api.open-meteo.com",
                )),
                hn_base_url: trim_trailing_slash(&get_str(
                    "HOMEPULSE_HN_BASE_URL",
                    "https://hn.algolia.com",
                )),
                spaceflight_base_url: trim_trailing_slash(&get_str(
                    "HOMEPULSE_SPACEFLIGHT_BASE_URL",
                    "https://api.spaceflightnewsapi.net",
                )),
                fx_base_url: trim_trailing_slash(&get_str(
                    "HOMEPULSE_FX_BASE_URL",
                    "https://api.frankfurter.app",
                )),
                holidays_base_url: trim_trailing_slash(&get_str(
                    "HOMEPULSE_HOLIDAYS_BASE_URL",
                    "https://date.nager.at",
                )),
                earthquakes_base_url: trim_trailing_slash(&get_str(
                    "HOMEPULSE_EARTHQUAKES_BASE_URL",
                    "https://earthquake.usgs.gov",
                )),
            },
            api_key,
        })
    }

    /// Returns the upstream HTTP timeout as a [`Duration`].
    #[must_use]
    pub fn upstream_timeout(&self) -> Duration {
        Duration::from_millis(self.resilience.upstream_timeout_ms)
    }
}

fn trim_trailing_slash(url: &str) -> String {
    url.trim_end_matches('/').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_defaults_from_empty_map() {
        let cfg = AppConfig::from_map(&HashMap::new()).expect("defaults should validate");
        assert_eq!(cfg.server.port, 8080);
        assert_eq!(cfg.defaults.country, "US");
        assert_eq!(cfg.defaults.currency, "USD");
        assert_eq!(cfg.server.log_format, LogFormat::Pretty);
        assert!(cfg.api_key.is_none());
    }

    #[test]
    fn rejects_invalid_country_and_coordinates() {
        let mut map = HashMap::new();
        map.insert("HOMEPULSE_DEFAULT_COUNTRY".into(), "USA".into());
        assert!(AppConfig::from_map(&map).is_err());

        map.insert("HOMEPULSE_DEFAULT_COUNTRY".into(), "US".into());
        map.insert("HOMEPULSE_DEFAULT_LAT".into(), "120.0".into());
        assert!(AppConfig::from_map(&map).is_err());
    }

    #[test]
    fn trims_trailing_slashes_on_upstream_urls() {
        let mut map = HashMap::new();
        map.insert(
            "HOMEPULSE_WEATHER_BASE_URL".into(),
            "http://127.0.0.1:9999/".into(),
        );
        let cfg = AppConfig::from_map(&map).expect("valid config");
        assert_eq!(cfg.upstreams.weather_base_url, "http://127.0.0.1:9999");
    }
}
