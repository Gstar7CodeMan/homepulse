//! End-to-end integration tests using `wiremock` stubs for all public APIs.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, Request as WireRequest, Respond, ResponseTemplate};

use homepulse::config::AppConfig;
use homepulse::create_app;

struct CountingResponder {
    hits: Arc<AtomicUsize>,
    body: Value,
}

impl Respond for CountingResponder {
    fn respond(&self, _req: &WireRequest) -> ResponseTemplate {
        self.hits.fetch_add(1, Ordering::SeqCst);
        ResponseTemplate::new(200).set_body_json(&self.body)
    }
}

fn test_config(mock_uri: &str, api_key: Option<&str>) -> AppConfig {
    let mut vars = HashMap::new();
    vars.insert("HOMEPULSE_WEATHER_BASE_URL".into(), mock_uri.into());
    vars.insert("HOMEPULSE_GEOCODING_BASE_URL".into(), mock_uri.into());
    vars.insert("HOMEPULSE_HN_BASE_URL".into(), mock_uri.into());
    vars.insert("HOMEPULSE_SPACEFLIGHT_BASE_URL".into(), mock_uri.into());
    vars.insert("HOMEPULSE_FX_BASE_URL".into(), mock_uri.into());
    vars.insert("HOMEPULSE_HOLIDAYS_BASE_URL".into(), mock_uri.into());
    vars.insert("HOMEPULSE_EARTHQUAKES_BASE_URL".into(), mock_uri.into());
    vars.insert("HOMEPULSE_RETRY_MAX_ATTEMPTS".into(), "0".into());
    vars.insert("HOMEPULSE_CB_FAILURE_THRESHOLD".into(), "2".into());
    if let Some(key) = api_key {
        vars.insert("HOMEPULSE_API_KEY".into(), key.into());
    }
    AppConfig::from_map(&vars).expect("test config must validate")
}

async fn read_json(resp: axum::response::Response) -> Value {
    let bytes = resp
        .into_body()
        .collect()
        .await
        .expect("read body")
        .to_bytes();
    serde_json::from_slice(&bytes).expect("valid JSON response")
}

#[tokio::test]
async fn health_metrics_and_dashboard_respond() {
    let server = MockServer::start().await;
    let app = create_app(test_config(&server.uri(), None)).expect("create app");

    let live = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/health/live")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(live.status(), StatusCode::OK);
    assert!(live.headers().contains_key("x-request-id"));

    let ready = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/health/ready")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ready.status(), StatusCode::OK);

    let metrics = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/metrics")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(metrics.status(), StatusCode::OK);

    let home = app
        .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(home.status(), StatusCode::OK);
}

#[tokio::test]
async fn enforces_api_key_when_configured() {
    let server = MockServer::start().await;
    let app = create_app(test_config(&server.uri(), Some("secret-token"))).expect("create app");

    let unauth = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/openapi.json")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(unauth.status(), StatusCode::UNAUTHORIZED);

    let auth = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/openapi.json")
                .header("x-api-key", "secret-token")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(auth.status(), StatusCode::OK);
}

#[tokio::test]
async fn weather_endpoint_geocodes_caches_and_validates() {
    let server = MockServer::start().await;
    let weather_hits = Arc::new(AtomicUsize::new(0));

    Mock::given(method("GET"))
        .and(path("/v1/search"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "results": [{
                "name": "Tokyo",
                "country": "Japan",
                "latitude": 35.6895,
                "longitude": 139.6917
            }]
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/v1/forecast"))
        .respond_with(CountingResponder {
            hits: Arc::clone(&weather_hits),
            body: json!({
                "latitude": 35.6895,
                "longitude": 139.6917,
                "timezone": "Asia/Tokyo",
                "current": {
                    "temperature_2m": 18.5,
                    "apparent_temperature": 17.8,
                    "relative_humidity_2m": 55.0,
                    "wind_speed_10m": 11.2,
                    "weather_code": 2
                },
                "daily": {
                    "time": ["2026-11-28"],
                    "temperature_2m_max": [20.1],
                    "temperature_2m_min": [12.3],
                    "precipitation_probability_max": [10.0]
                }
            }),
        })
        .mount(&server)
        .await;

    let app = create_app(test_config(&server.uri(), None)).expect("create app");

    // Validation error when only lat is provided
    let bad = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/weather?lat=10.0")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad.status(), StatusCode::BAD_REQUEST);

    // First call hits upstream
    let first = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/weather?city=Tokyo")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(first.status(), StatusCode::OK);
    let first_json = read_json(first).await;
    assert_eq!(first_json["location"]["name"], "Tokyo");
    assert_eq!(first_json["current"]["condition"], "Partly cloudy");
    assert_eq!(first_json["cached"], false);

    // Second call is served from cache
    let second = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/weather?city=Tokyo")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(second.status(), StatusCode::OK);
    let second_json = read_json(second).await;
    assert_eq!(second_json["cached"], true);
    assert_eq!(weather_hits.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn digest_degrades_gracefully_when_one_provider_fails() {
    let server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/v1/forecast"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "latitude": 40.7128,
            "longitude": -74.006,
            "timezone": "America/New_York",
            "current": {
                "temperature_2m": 10.0,
                "apparent_temperature": 8.0,
                "relative_humidity_2m": 60.0,
                "wind_speed_10m": 15.0,
                "weather_code": 0
            },
            "daily": {
                "time": ["2026-11-28"],
                "temperature_2m_max": [12.0],
                "temperature_2m_min": [4.0]
            }
        })))
        .mount(&server)
        .await;

    // Simulate News upstream failure (500)
    Mock::given(method("GET"))
        .and(path("/api/v1/search"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/latest"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "base": "USD",
            "date": "2026-11-28",
            "rates": { "EUR": 0.92 }
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/api/v3/PublicHolidays/2026/US"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([
            {
                "date": "2026-12-25",
                "localName": "Christmas Day",
                "name": "Christmas Day",
                "global": true
            }
        ])))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/fdsnws/event/1/query"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "features": [
                {
                    "id": "eq1",
                    "properties": {
                        "mag": 4.2,
                        "place": "10km S of Test",
                        "time": 1_732_800_000_000_i64,
                        "tsunami": 0,
                        "url": "https://earthquake.usgs.gov/earthquakes/eventpage/eq1"
                    },
                    "geometry": { "coordinates": [0.0, 0.0, 12.5] }
                }
            ]
        })))
        .mount(&server)
        .await;

    let app = create_app(test_config(&server.uri(), None)).expect("create app");

    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/digest")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = read_json(resp).await;
    assert_eq!(body["overall_status"], "partial");
    assert_eq!(body["weather"]["status"], "ok");
    assert_eq!(body["news"]["status"], "degraded");
    assert_eq!(body["fx"]["status"], "ok");
    assert_eq!(body["holidays"]["status"], "ok");
    assert_eq!(body["earthquakes"]["status"], "ok");
}

#[tokio::test]
async fn circuit_breaker_trips_to_503_after_consecutive_failures() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/latest"))
        .respond_with(ResponseTemplate::new(502))
        .mount(&server)
        .await;

    let app = create_app(test_config(&server.uri(), None)).expect("create app");

    for _ in 0..2 {
        let r = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/fx")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r.status(), StatusCode::BAD_GATEWAY);
    }

    // 3rd request should fail fast with 503 Circuit Open
    let tripped = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/fx")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(tripped.status(), StatusCode::SERVICE_UNAVAILABLE);
}
