//! Foreign exchange rates provider backed by Frankfurter (ECB data).

use std::collections::BTreeMap;
use std::time::Duration;

use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::error::AppError;
use crate::providers::{url_encode, AppState};

/// Query parameters for `GET /api/v1/fx`.
#[derive(Debug, Deserialize, Default)]
pub struct FxQuery {
    pub base: Option<String>,
    pub symbols: Option<String>,
}

/// Normalized foreign exchange rates response.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FxResponse {
    pub provider: String,
    pub base: String,
    pub date: String,
    pub rates: BTreeMap<String, f64>,
    pub cached: bool,
    pub fetched_at: String,
}

#[derive(Debug, Deserialize)]
struct FrankfurterResponse {
    base: String,
    date: String,
    rates: BTreeMap<String, f64>,
}

/// Fetches latest ECB reference exchange rates.
pub async fn get_fx_rates(state: &AppState, query: &FxQuery) -> Result<FxResponse, AppError> {
    let base = query
        .base
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&state.config.defaults.currency)
        .to_ascii_uppercase();

    if base.len() != 3 || !base.chars().all(|c| c.is_ascii_alphabetic()) {
        return Err(AppError::BadRequest(
            "'base' must be a 3-letter ISO currency code (e.g. USD, EUR)".into(),
        ));
    }

    let symbols = match query
        .symbols
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(raw) => {
            let mut normalized = Vec::new();
            for sym in raw.split(',') {
                let code = sym.trim().to_ascii_uppercase();
                if code.len() != 3 || !code.chars().all(|c| c.is_ascii_alphabetic()) {
                    return Err(AppError::BadRequest(format!(
                        "invalid currency symbol '{code}' in 'symbols'"
                    )));
                }
                normalized.push(code);
            }
            Some(normalized.join(","))
        }
        None => None,
    };

    let cache_key = format!("fx:{base}:{}", symbols.as_deref().unwrap_or("ALL"));
    let ttl = Duration::from_secs(state.config.resilience.cache_ttl_fx_secs);

    let result = state
        .cached_or_fetch("fx", cache_key, ttl, || async {
            let mut url = format!(
                "{}/latest?from={}",
                state.config.upstreams.fx_base_url,
                url_encode(&base)
            );
            if let Some(ref to) = symbols {
                url.push_str("&to=");
                url.push_str(&url_encode(to));
            }

            let raw: FrankfurterResponse = state.fetch_json("fx", &url).await?;
            Ok(FxResponse {
                provider: "frankfurter-ecb".into(),
                base: raw.base,
                date: raw.date,
                rates: raw.rates,
                cached: false,
                fetched_at: Utc::now().to_rfc3339(),
            })
        })
        .await?;

    let mut response = result.data;
    response.cached = result.cached;
    Ok(response)
}
