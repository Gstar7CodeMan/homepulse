//! Real-time seismic activity provider backed by the USGS `GeoJSON` API.

use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::error::AppError;
use crate::providers::AppState;

/// Query parameters for `GET /api/v1/earthquakes`.
#[derive(Debug, Deserialize, Default)]
pub struct EarthquakesQuery {
    pub min_magnitude: Option<f64>,
    pub limit: Option<usize>,
}

/// Normalized earthquake feed response.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EarthquakesResponse {
    pub provider: String,
    pub min_magnitude: f64,
    pub count: usize,
    pub events: Vec<EarthquakeEvent>,
    pub cached: bool,
    pub fetched_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EarthquakeEvent {
    pub id: String,
    pub place: String,
    pub magnitude: Option<f64>,
    pub depth_km: Option<f64>,
    pub time_utc: Option<String>,
    pub tsunami: bool,
    pub url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct UsgsFeatureCollection {
    features: Vec<UsgsFeature>,
}

#[derive(Debug, Deserialize)]
struct UsgsFeature {
    id: String,
    properties: UsgsProperties,
    geometry: Option<UsgsGeometry>,
}

#[derive(Debug, Deserialize)]
struct UsgsProperties {
    mag: Option<f64>,
    place: Option<String>,
    time: Option<i64>,
    tsunami: Option<i32>,
    url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct UsgsGeometry {
    coordinates: Vec<f64>,
}

/// Fetches recent global seismic events above `min_magnitude`.
pub async fn get_earthquakes(
    state: &AppState,
    query: &EarthquakesQuery,
) -> Result<EarthquakesResponse, AppError> {
    let min_magnitude = query.min_magnitude.unwrap_or(2.5);
    if !(0.0..=10.0).contains(&min_magnitude) {
        return Err(AppError::BadRequest(
            "'min_magnitude' must be between 0.0 and 10.0".into(),
        ));
    }

    let limit = query.limit.unwrap_or(10);
    if !(1..=25).contains(&limit) {
        return Err(AppError::BadRequest(
            "'limit' must be between 1 and 25".into(),
        ));
    }

    let cache_key = format!("earthquakes:{min_magnitude:.1}:{limit}");
    let ttl = Duration::from_secs(state.config.resilience.cache_ttl_earthquakes_secs);

    let result = state
        .cached_or_fetch("earthquakes", cache_key, ttl, || async {
            let url = format!(
                "{}/fdsnws/event/1/query?format=geojson&minmagnitude={min_magnitude}&limit={limit}&orderby=time",
                state.config.upstreams.earthquakes_base_url
            );
            let raw: UsgsFeatureCollection = state.fetch_json("earthquakes", &url).await?;
            let events: Vec<EarthquakeEvent> = raw
                .features
                .into_iter()
                .map(|feat| {
                    let depth_km = feat
                        .geometry
                        .and_then(|g| g.coordinates.get(2).copied());
                    let time_utc = feat
                        .properties
                        .time
                        .and_then(DateTime::from_timestamp_millis)
                        .map(|dt| dt.to_rfc3339());
                    EarthquakeEvent {
                        id: feat.id,
                        place: feat
                            .properties
                            .place
                            .unwrap_or_else(|| "Unknown location".into()),
                        magnitude: feat.properties.mag,
                        depth_km,
                        time_utc,
                        tsunami: feat.properties.tsunami.unwrap_or(0) == 1,
                        url: feat.properties.url,
                    }
                })
                .collect();
            let count = events.len();

            Ok(EarthquakesResponse {
                provider: "usgs-geojson".into(),
                min_magnitude,
                count,
                events,
                cached: false,
                fetched_at: Utc::now().to_rfc3339(),
            })
        })
        .await?;

    let mut response = result.data;
    response.cached = result.cached;
    Ok(response)
}
