//! Public data REST API handlers (`/api/v1/*`).

use axum::extract::{Query, State};
use axum::Json;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::error::AppError;
use crate::providers::earthquakes::{get_earthquakes, EarthquakesQuery, EarthquakesResponse};
use crate::providers::fx::{get_fx_rates, FxQuery, FxResponse};
use crate::providers::holidays::{get_holidays, HolidaysQuery, HolidaysResponse};
use crate::providers::news::{get_news, NewsQuery, NewsResponse};
use crate::providers::weather::{get_weather, WeatherQuery, WeatherResponse};
use crate::providers::AppState;

/// Query parameters for `GET /api/v1/digest`.
#[derive(Debug, Deserialize, Default)]
pub struct DigestQuery {
    pub city: Option<String>,
    pub topic: Option<String>,
    pub base: Option<String>,
    pub country: Option<String>,
    pub min_magnitude: Option<f64>,
}

/// Per-provider status envelope within the unified digest.
#[derive(Debug, Serialize)]
pub struct SectionResult<T> {
    pub status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<T>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl<T> SectionResult<T> {
    fn from_result(res: Result<T, AppError>) -> (Self, bool) {
        match res {
            Ok(data) => (
                Self {
                    status: "ok",
                    data: Some(data),
                    error: None,
                },
                true,
            ),
            Err(err) => (
                Self {
                    status: "degraded",
                    data: None,
                    error: Some(err.to_string()),
                },
                false,
            ),
        }
    }
}

/// Unified home-dashboard payload returned by `GET /api/v1/digest`.
#[derive(Debug, Serialize)]
pub struct DigestResponse {
    pub overall_status: &'static str,
    pub generated_at: String,
    pub weather: SectionResult<WeatherResponse>,
    pub news: SectionResult<NewsResponse>,
    pub fx: SectionResult<FxResponse>,
    pub holidays: SectionResult<HolidaysResponse>,
    pub earthquakes: SectionResult<EarthquakesResponse>,
}

/// `GET /api/v1/weather`
pub async fn weather_handler(
    State(state): State<AppState>,
    Query(query): Query<WeatherQuery>,
) -> Result<Json<WeatherResponse>, AppError> {
    let data = get_weather(&state, &query).await?;
    Ok(Json(data))
}

/// `GET /api/v1/news`
pub async fn news_handler(
    State(state): State<AppState>,
    Query(query): Query<NewsQuery>,
) -> Result<Json<NewsResponse>, AppError> {
    let data = get_news(&state, &query).await?;
    Ok(Json(data))
}

/// `GET /api/v1/fx`
pub async fn fx_handler(
    State(state): State<AppState>,
    Query(query): Query<FxQuery>,
) -> Result<Json<FxResponse>, AppError> {
    let data = get_fx_rates(&state, &query).await?;
    Ok(Json(data))
}

/// `GET /api/v1/holidays`
pub async fn holidays_handler(
    State(state): State<AppState>,
    Query(query): Query<HolidaysQuery>,
) -> Result<Json<HolidaysResponse>, AppError> {
    let data = get_holidays(&state, &query).await?;
    Ok(Json(data))
}

/// `GET /api/v1/earthquakes`
pub async fn earthquakes_handler(
    State(state): State<AppState>,
    Query(query): Query<EarthquakesQuery>,
) -> Result<Json<EarthquakesResponse>, AppError> {
    let data = get_earthquakes(&state, &query).await?;
    Ok(Json(data))
}

/// `GET /api/v1/digest` — fetches all 5 public APIs concurrently with partial-failure resilience.
pub async fn digest_handler(
    State(state): State<AppState>,
    Query(query): Query<DigestQuery>,
) -> Json<DigestResponse> {
    let weather_q = WeatherQuery {
        city: query.city,
        lat: None,
        lon: None,
    };
    let news_q = NewsQuery {
        source: Some("hn".into()),
        topic: query.topic,
        limit: Some(5),
    };
    let fx_q = FxQuery {
        base: query.base,
        symbols: Some("EUR,GBP,JPY,CAD,INR".into()),
    };
    let holidays_q = HolidaysQuery {
        country: query.country,
        year: None,
    };
    let eq_q = EarthquakesQuery {
        min_magnitude: query.min_magnitude,
        limit: Some(5),
    };

    let (w_res, n_res, f_res, h_res, e_res) = tokio::join!(
        get_weather(&state, &weather_q),
        get_news(&state, &news_q),
        get_fx_rates(&state, &fx_q),
        get_holidays(&state, &holidays_q),
        get_earthquakes(&state, &eq_q),
    );

    let (weather, w_ok) = SectionResult::from_result(w_res);
    let (news, n_ok) = SectionResult::from_result(n_res);
    let (fx, f_ok) = SectionResult::from_result(f_res);
    let (holidays, h_ok) = SectionResult::from_result(h_res);
    let (earthquakes, e_ok) = SectionResult::from_result(e_res);

    let ok_count = [w_ok, n_ok, f_ok, h_ok, e_ok]
        .into_iter()
        .filter(|ok| *ok)
        .count();

    let overall_status = match ok_count {
        5 => "ok",
        0 => "degraded",
        _ => "partial",
    };

    Json(DigestResponse {
        overall_status,
        generated_at: Utc::now().to_rfc3339(),
        weather,
        news,
        fx,
        holidays,
        earthquakes,
    })
}

/// `GET /api/v1/openapi.json` — `OpenAPI` 3.0 specification for all service routes.
pub async fn openapi_handler() -> Json<Value> {
    Json(json!({
        "openapi": "3.0.3",
        "info": {
            "title": "HomePulse Public API Gateway",
            "version": env!("CARGO_PKG_VERSION"),
            "description": "Enterprise-grade home service aggregating weather, news, FX rates, public holidays, and USGS seismic feeds."
        },
        "paths": {
            "/health/live": { "get": { "summary": "Liveness probe", "responses": { "200": { "description": "Service is alive" } } } },
            "/health/ready": { "get": { "summary": "Readiness and circuit-breaker status", "responses": { "200": { "description": "Readiness status" } } } },
            "/metrics": { "get": { "summary": "Prometheus metrics", "responses": { "200": { "description": "Prometheus text exposition" } } } },
            "/api/v1/weather": {
                "get": {
                    "summary": "Current weather and 3-day outlook",
                    "parameters": [
                        { "name": "city", "in": "query", "schema": { "type": "string" } },
                        { "name": "lat", "in": "query", "schema": { "type": "number" } },
                        { "name": "lon", "in": "query", "schema": { "type": "number" } }
                    ],
                    "responses": { "200": { "description": "Normalized weather payload" } }
                }
            },
            "/api/v1/news": {
                "get": {
                    "summary": "Headlines from Hacker News or Spaceflight News",
                    "parameters": [
                        { "name": "source", "in": "query", "schema": { "type": "string", "enum": ["hn", "spaceflight"] } },
                        { "name": "topic", "in": "query", "schema": { "type": "string" } },
                        { "name": "limit", "in": "query", "schema": { "type": "integer", "minimum": 1, "maximum": 25 } }
                    ],
                    "responses": { "200": { "description": "Normalized news feed" } }
                }
            },
            "/api/v1/fx": {
                "get": {
                    "summary": "Latest ECB foreign exchange rates",
                    "parameters": [
                        { "name": "base", "in": "query", "schema": { "type": "string" } },
                        { "name": "symbols", "in": "query", "schema": { "type": "string" } }
                    ],
                    "responses": { "200": { "description": "Exchange rates" } }
                }
            },
            "/api/v1/holidays": {
                "get": {
                    "summary": "Official public holidays by country and year",
                    "parameters": [
                        { "name": "country", "in": "query", "schema": { "type": "string" } },
                        { "name": "year", "in": "query", "schema": { "type": "integer" } }
                    ],
                    "responses": { "200": { "description": "Public holidays list" } }
                }
            },
            "/api/v1/earthquakes": {
                "get": {
                    "summary": "Recent global seismic events from USGS",
                    "parameters": [
                        { "name": "min_magnitude", "in": "query", "schema": { "type": "number" } },
                        { "name": "limit", "in": "query", "schema": { "type": "integer" } }
                    ],
                    "responses": { "200": { "description": "Earthquake events" } }
                }
            },
            "/api/v1/digest": {
                "get": {
                    "summary": "Concurrent home digest combining all public APIs",
                    "responses": { "200": { "description": "Unified digest with per-provider resilience status" } }
                }
            }
        }
    }))
}
