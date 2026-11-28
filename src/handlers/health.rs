//! Liveness, readiness, and Prometheus metrics endpoints.

use std::collections::BTreeMap;

use axum::extract::State;
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use chrono::Utc;
use serde::Serialize;

use crate::providers::AppState;

#[derive(Debug, Serialize)]
pub struct LiveResponse {
    pub status: &'static str,
    pub service: &'static str,
    pub version: &'static str,
    pub timestamp: String,
}

#[derive(Debug, Serialize)]
pub struct ReadyResponse {
    pub status: &'static str,
    pub cache_entries: usize,
    pub circuit_breakers: BTreeMap<String, &'static str>,
    pub timestamp: String,
}

/// `GET /health/live` — lightweight liveness probe.
pub async fn live_handler() -> Json<LiveResponse> {
    Json(LiveResponse {
        status: "alive",
        service: "homepulse",
        version: env!("CARGO_PKG_VERSION"),
        timestamp: Utc::now().to_rfc3339(),
    })
}

/// `GET /health/ready` — reports cache size and per-provider circuit breaker states.
pub async fn ready_handler(State(state): State<AppState>) -> Json<ReadyResponse> {
    let snapshot = state.circuit_breakers.snapshot();
    let any_open = snapshot.iter().any(|(_, s)| *s == "open");
    let circuit_breakers: BTreeMap<String, &'static str> = snapshot.into_iter().collect();

    Json(ReadyResponse {
        status: if any_open { "degraded" } else { "ready" },
        cache_entries: state.cache.len(),
        circuit_breakers,
        timestamp: Utc::now().to_rfc3339(),
    })
}

/// `GET /metrics` — Prometheus text format exposition endpoint.
pub async fn metrics_handler(State(state): State<AppState>) -> Response {
    let cb_states = state.circuit_breakers.snapshot();
    let body = state
        .metrics
        .render_prometheus(&cb_states, state.cache.len());
    (
        StatusCode::OK,
        [(
            header::CONTENT_TYPE,
            "text/plain; version=0.0.4; charset=utf-8",
        )],
        body,
    )
        .into_response()
}
