//! HTTP router, middleware stack, and optional API key authentication.

pub mod api;
pub mod dashboard;
pub mod health;

use std::time::Duration;

use axum::body::Body;
use axum::extract::{DefaultBodyLimit, State};
use axum::http::{header, HeaderName, Request};
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::routing::get;
use axum::Router;
use tower::ServiceBuilder;
use tower_http::cors::CorsLayer;
use tower_http::request_id::{MakeRequestUuid, PropagateRequestIdLayer, SetRequestIdLayer};
use tower_http::trace::TraceLayer;

use crate::error::AppError;
use crate::providers::AppState;

const REQUEST_ID_HEADER: HeaderName = HeaderName::from_static("x-request-id");
const API_KEY_HEADER: &str = "x-api-key";
const MAX_BODY_BYTES: usize = 64 * 1024;

/// Builds the complete Axum [`Router`] with observability, timeouts, and auth middleware.
pub fn build_router(state: AppState) -> Router {
    let api_routes = Router::new()
        .route("/weather", get(api::weather_handler))
        .route("/news", get(api::news_handler))
        .route("/fx", get(api::fx_handler))
        .route("/holidays", get(api::holidays_handler))
        .route("/earthquakes", get(api::earthquakes_handler))
        .route("/digest", get(api::digest_handler))
        .route("/openapi.json", get(api::openapi_handler))
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            require_api_key,
        ));

    Router::new()
        .route("/", get(dashboard::index_handler))
        .route("/health/live", get(health::live_handler))
        .route("/health/ready", get(health::ready_handler))
        .route("/metrics", get(health::metrics_handler))
        .nest("/api/v1", api_routes)
        .layer(
            ServiceBuilder::new()
                .layer(SetRequestIdLayer::new(REQUEST_ID_HEADER, MakeRequestUuid))
                .layer(TraceLayer::new_for_http())
                .layer(PropagateRequestIdLayer::new(REQUEST_ID_HEADER))
                .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
                .layer(CorsLayer::permissive())
                .layer(middleware::from_fn_with_state(
                    state.clone(),
                    request_timeout_and_metrics,
                )),
        )
        .with_state(state)
}

async fn request_timeout_and_metrics(
    State(state): State<AppState>,
    req: Request<Body>,
    next: Next,
) -> Result<Response, AppError> {
    state.metrics.record_http_request();
    let dur = Duration::from_secs(state.config.server.request_timeout_secs);
    tokio::time::timeout(dur, next.run(req))
        .await
        .map_err(|_| AppError::UpstreamTimeout {
            provider: "gateway".into(),
        })
}

async fn require_api_key(
    State(state): State<AppState>,
    req: Request<Body>,
    next: Next,
) -> Result<Response, AppError> {
    let Some(expected) = state.config.api_key.as_deref() else {
        return Ok(next.run(req).await);
    };

    let provided = req
        .headers()
        .get(API_KEY_HEADER)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .or_else(|| {
            req.headers()
                .get(header::AUTHORIZATION)
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.strip_prefix("Bearer "))
                .map(str::trim)
        });

    match provided {
        Some(token) if constant_time_eq(token.as_bytes(), expected.as_bytes()) => {
            Ok(next.run(req).await)
        }
        _ => Err(AppError::Unauthorized("missing or invalid API key".into())),
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0_u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}
