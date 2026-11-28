# Software Development Life Cycle (SDLC) — HomePulse

This document records the end-to-end SDLC phases followed for **HomePulse**, an enterprise-grade yet lightweight public-API aggregation service built in Rust for home-lab and personal dashboard use.

## 1. Planning & Requirements Analysis

### Functional Requirements
1. **Weather Service**: Current conditions and daily summary by city name (geocoded) or latitude/longitude via Open-Meteo (zero API keys required).
2. **News Aggregator**: Latest headlines via Hacker News (Algolia API) and Spaceflight News API v4, filterable by topic and limit.
3. **Public Data Providers**:
   - **Foreign Exchange Rates**: ECB reference rates via Frankfurter API.
   - **Public Holidays**: Country/year holiday lookup via Nager.Date API.
   - **Seismic / Earthquake Feed**: Recent global earthquakes via USGS GeoJSON feed.
4. **Unified Home Digest (`GET /api/v1/digest`)**: Concurrent aggregation across all providers with graceful partial degradation if one upstream fails.
5. **Home Web Dashboard (`GET /`)**: Zero-dependency browser dashboard for local home screens/tablets.
6. **Machine-Readable API Spec (`GET /api/v1/openapi.json`)**: OpenAPI 3.0 specification.

### Non-Functional Requirements (Enterprise Standards)
- **Reliability**: Per-upstream timeouts, exponential backoff retries with jitter, bounded TTL caching, and per-provider circuit breakers (Closed -> Open -> Half-Open).
- **Security**: Optional bearer/header API key auth (`HOMEPULSE_API_KEY`), strict input validation, request body size caps, non-root container image, zero hardcoded secrets, pure-Rust TLS (`rustls`).
- **Observability**: Structured tracing (`tracing`), request ID propagation (`x-request-id`), Kubernetes-style probes (`/health/live`, `/health/ready`), and Prometheus metrics (`/metrics`).
- **Maintainability**: Modular crate layout (`src/lib.rs` + `src/main.rs`), zero clippy warnings (`-D warnings`), deterministic formatting (`rustfmt`), automated CI checks.

## 2. System Design & Architecture
See [ARCHITECTURE.md](ARCHITECTURE.md) and [API.md](API.md) for component diagrams, resilience state machines, error contracts, and endpoint schemas.

## 3. Implementation
- Language: Rust (2021 Edition)
- Runtime & HTTP: `tokio`, `axum`, `tower`, `tower-http`, `reqwest` (`rustls-tls`)
- Configuration: Environment-driven typed config with startup validation (`config.rs`)
- Resilience: Custom zero-bloat TTL cache, retry helper, and circuit breaker (`src/resilience/`)

## 4. Verification & Testing Strategy
- **Unit Tests**: Config validation, cache TTL expiration and capacity eviction, circuit breaker transitions, retry logic, response mapping.
- **Integration Tests**: Full `axum` router tests backed by `wiremock` HTTP stubs covering happy paths, query validation (400), auth enforcement (401), caching (upstream hit once), circuit breaker tripping (503), and partial digest degradation.
- **Static Analysis**: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`.

## 5. Deployment & Operations
- **Local / Home Lab**: Single static/native binary (`cargo run --release`) or `.env` configuration.
- **Containers**: Multi-stage `Dockerfile` running as non-root user + `docker-compose.yml` with healthchecks.
- **CI/CD**: GitHub Actions pipeline template (`docs/ci-workflow.yml` — copy to `.github/workflows/ci.yml` when pushing with `workflow` OAuth scope) enforcing formatting, linting, tests, and release builds on every push/PR.

## 6. Maintenance & Release Management
- Semantic Versioning (`CHANGELOG.md`)
- Security disclosure policy (`SECURITY.md`)
- Contribution workflow (`CONTRIBUTING.md`)
