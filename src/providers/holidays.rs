//! Public holidays provider backed by Nager.Date.

use std::time::Duration;

use chrono::{Datelike, Utc};
use serde::{Deserialize, Serialize};

use crate::error::AppError;
use crate::providers::AppState;

/// Query parameters for `GET /api/v1/holidays`.
#[derive(Debug, Deserialize, Default)]
pub struct HolidaysQuery {
    pub country: Option<String>,
    pub year: Option<i32>,
}

/// Normalized public holidays response.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HolidaysResponse {
    pub provider: String,
    pub country: String,
    pub year: i32,
    pub count: usize,
    pub holidays: Vec<PublicHoliday>,
    pub cached: bool,
    pub fetched_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PublicHoliday {
    pub date: String,
    pub local_name: String,
    pub name: String,
    pub global: bool,
}

#[derive(Debug, Deserialize)]
struct NagerHoliday {
    date: String,
    #[serde(rename = "localName")]
    local_name: String,
    name: String,
    global: bool,
}

/// Fetches official public holidays for a given country and year.
pub async fn get_holidays(
    state: &AppState,
    query: &HolidaysQuery,
) -> Result<HolidaysResponse, AppError> {
    let country = query
        .country
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&state.config.defaults.country)
        .to_ascii_uppercase();

    if country.len() != 2 || !country.chars().all(|c| c.is_ascii_alphabetic()) {
        return Err(AppError::BadRequest(
            "'country' must be a 2-letter ISO country code (e.g. US, GB, DE)".into(),
        ));
    }

    let year = query.year.unwrap_or_else(|| Utc::now().year());
    if !(1970..=2100).contains(&year) {
        return Err(AppError::BadRequest(
            "'year' must be between 1970 and 2100".into(),
        ));
    }

    let cache_key = format!("holidays:{country}:{year}");
    let ttl = Duration::from_secs(state.config.resilience.cache_ttl_holidays_secs);

    let result = state
        .cached_or_fetch("holidays", cache_key, ttl, || async {
            let url = format!(
                "{}/api/v3/PublicHolidays/{year}/{country}",
                state.config.upstreams.holidays_base_url
            );
            let raw: Vec<NagerHoliday> = state.fetch_json("holidays", &url).await?;
            let holidays: Vec<PublicHoliday> = raw
                .into_iter()
                .map(|h| PublicHoliday {
                    date: h.date,
                    local_name: h.local_name,
                    name: h.name,
                    global: h.global,
                })
                .collect();
            let count = holidays.len();

            Ok(HolidaysResponse {
                provider: "nager-date".into(),
                country: country.clone(),
                year,
                count,
                holidays,
                cached: false,
                fetched_at: Utc::now().to_rfc3339(),
            })
        })
        .await?;

    let mut response = result.data;
    response.cached = result.cached;
    Ok(response)
}
