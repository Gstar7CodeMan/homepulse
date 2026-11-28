//! `HomePulse` — Enterprise-grade public API aggregation service for home-lab use.

pub mod config;
pub mod error;
pub mod handlers;
pub mod providers;
pub mod resilience;
pub mod telemetry;

use axum::Router;

use crate::config::AppConfig;
use crate::error::AppError;
use crate::handlers::build_router;
use crate::providers::AppState;

/// Constructs the application router and shared state from a validated [`AppConfig`].
pub fn create_app(config: AppConfig) -> Result<Router, AppError> {
    let state = AppState::new(config)?;
    Ok(build_router(state))
}
