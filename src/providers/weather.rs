//! Weather provider backed by Open-Meteo (geocoding + forecast).

use std::time::Duration;

use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::error::AppError;
use crate::providers::{url_encode, AppState};

/// Query parameters for `GET /api/v1/weather`.
#[derive(Debug, Deserialize, Default)]
pub struct WeatherQuery {
    pub city: Option<String>,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
}

/// Normalized weather response returned by `HomePulse`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WeatherResponse {
    pub provider: String,
    pub location: WeatherLocation,
    pub current: CurrentWeather,
    pub daily: Vec<DailyForecast>,
    pub cached: bool,
    pub fetched_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WeatherLocation {
    pub name: String,
    pub country: Option<String>,
    pub latitude: f64,
    pub longitude: f64,
    pub timezone: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CurrentWeather {
    pub temperature_c: f64,
    pub apparent_temperature_c: f64,
    pub humidity_percent: f64,
    pub wind_speed_kmh: f64,
    pub weather_code: i32,
    pub condition: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DailyForecast {
    pub date: String,
    pub temp_max_c: f64,
    pub temp_min_c: f64,
    pub precipitation_probability_max: Option<f64>,
}

#[derive(Debug, Deserialize)]
struct GeocodingApiResponse {
    results: Option<Vec<GeocodingPlace>>,
}

#[derive(Debug, Deserialize)]
struct GeocodingPlace {
    name: String,
    country: Option<String>,
    latitude: f64,
    longitude: f64,
}

#[derive(Debug, Deserialize)]
struct OpenMeteoForecastResponse {
    latitude: f64,
    longitude: f64,
    timezone: String,
    current: OpenMeteoCurrent,
    daily: OpenMeteoDaily,
}

#[derive(Debug, Deserialize)]
struct OpenMeteoCurrent {
    temperature_2m: f64,
    apparent_temperature: f64,
    relative_humidity_2m: f64,
    wind_speed_10m: f64,
    weather_code: i32,
}

#[derive(Debug, Deserialize)]
struct OpenMeteoDaily {
    time: Vec<String>,
    temperature_2m_max: Vec<f64>,
    temperature_2m_min: Vec<f64>,
    precipitation_probability_max: Option<Vec<Option<f64>>>,
}

/// Fetches current weather and 3-day outlook for a city or coordinates.
pub async fn get_weather(
    state: &AppState,
    query: &WeatherQuery,
) -> Result<WeatherResponse, AppError> {
    let (resolved_name, resolved_country, lat, lon) = resolve_location(state, query).await?;

    let cache_key = format!("weather:{lat:.3}:{lon:.3}");
    let ttl = Duration::from_secs(state.config.resilience.cache_ttl_weather_secs);

    let result = state
        .cached_or_fetch("weather", cache_key, ttl, || async {
            let url = format!(
                "{}/v1/forecast?latitude={lat}&longitude={lon}&current=temperature_2m,relative_humidity_2m,apparent_temperature,wind_speed_10m,weather_code&daily=temperature_2m_max,temperature_2m_min,precipitation_probability_max&timezone=auto&forecast_days=3",
                state.config.upstreams.weather_base_url
            );
            let raw: OpenMeteoForecastResponse = state.fetch_json("weather", &url).await?;

            let mut daily = Vec::new();
            for (idx, date) in raw.daily.time.iter().enumerate() {
                if let (Some(&max_t), Some(&min_t)) = (
                    raw.daily.temperature_2m_max.get(idx),
                    raw.daily.temperature_2m_min.get(idx),
                ) {
                    let precip = raw
                        .daily
                        .precipitation_probability_max
                        .as_ref()
                        .and_then(|v| v.get(idx))
                        .copied()
                        .flatten();
                    daily.push(DailyForecast {
                        date: date.clone(),
                        temp_max_c: max_t,
                        temp_min_c: min_t,
                        precipitation_probability_max: precip,
                    });
                }
            }

            Ok(WeatherResponse {
                provider: "open-meteo".into(),
                location: WeatherLocation {
                    name: resolved_name.clone(),
                    country: resolved_country.clone(),
                    latitude: raw.latitude,
                    longitude: raw.longitude,
                    timezone: raw.timezone,
                },
                current: CurrentWeather {
                    temperature_c: raw.current.temperature_2m,
                    apparent_temperature_c: raw.current.apparent_temperature,
                    humidity_percent: raw.current.relative_humidity_2m,
                    wind_speed_kmh: raw.current.wind_speed_10m,
                    weather_code: raw.current.weather_code,
                    condition: describe_wmo_code(raw.current.weather_code).to_string(),
                },
                daily,
                cached: false,
                fetched_at: Utc::now().to_rfc3339(),
            })
        })
        .await?;

    let mut response = result.data;
    response.cached = result.cached;
    Ok(response)
}

async fn resolve_location(
    state: &AppState,
    query: &WeatherQuery,
) -> Result<(String, Option<String>, f64, f64), AppError> {
    match (query.lat, query.lon) {
        (Some(_), None) | (None, Some(_)) => {
            return Err(AppError::BadRequest(
                "both 'lat' and 'lon' must be provided together".into(),
            ));
        }
        (Some(lat), Some(lon)) => {
            if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
                return Err(AppError::BadRequest(
                    "'lat' must be in [-90, 90] and 'lon' in [-180, 180]".into(),
                ));
            }
            let label = query
                .city
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("Custom Coordinates")
                .to_string();
            return Ok((label, None, lat, lon));
        }
        (None, None) => {}
    }

    if let Some(city_raw) = query
        .city
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if city_raw.len() > 80 {
            return Err(AppError::BadRequest(
                "'city' must be 80 characters or fewer".into(),
            ));
        }
        let geocode_key = format!("geocoding:{}", city_raw.to_ascii_lowercase());
        let ttl = Duration::from_secs(state.config.resilience.cache_ttl_holidays_secs);
        let place = state
            .cached_or_fetch("geocoding", geocode_key, ttl, || async {
                let url = format!(
                    "{}/v1/search?name={}&count=1&language=en&format=json",
                    state.config.upstreams.geocoding_base_url,
                    url_encode(city_raw)
                );
                let geo: GeocodingApiResponse = state.fetch_json("geocoding", &url).await?;
                let first = geo
                    .results
                    .and_then(|mut r| {
                        if r.is_empty() {
                            None
                        } else {
                            Some(r.remove(0))
                        }
                    })
                    .ok_or_else(|| {
                        AppError::NotFound(format!("could not find city '{city_raw}'"))
                    })?;
                Ok((first.name, first.country, first.latitude, first.longitude))
            })
            .await?;
        return Ok(place.data);
    }

    Ok((
        state.config.defaults.city.clone(),
        Some(state.config.defaults.country.clone()),
        state.config.defaults.lat,
        state.config.defaults.lon,
    ))
}

#[must_use]
fn describe_wmo_code(code: i32) -> &'static str {
    match code {
        0 => "Clear sky",
        1 => "Mainly clear",
        2 => "Partly cloudy",
        3 => "Overcast",
        45 | 48 => "Fog",
        51 | 53 | 55 => "Drizzle",
        56 | 57 => "Freezing drizzle",
        61 | 63 | 65 => "Rain",
        66 | 67 => "Freezing rain",
        71 | 73 | 75 | 77 => "Snow",
        80..=82 => "Rain showers",
        85 | 86 => "Snow showers",
        95 | 96 | 99 => "Thunderstorm",
        _ => "Unknown",
    }
}
