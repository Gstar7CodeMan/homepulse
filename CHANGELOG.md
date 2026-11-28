# Changelog

All notable changes to **HomePulse** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.1.0] - 2026-11-28
### Added
- Initial enterprise-grade release of **HomePulse**.
- Axum HTTP service with `x-request-id`, structured `tracing` logs, CORS, request timeouts, and graceful shutdown.
- Five zero-key public API integrations: Weather (Open-Meteo), News (Hacker News Algolia & Spaceflight News v4), Foreign Exchange (Frankfurter), Public Holidays (Nager.Date), and Seismic Feed (USGS).
- Concurrent `/api/v1/digest` aggregator with partial-degradation support.
- Resilience layer: bounded TTL cache, per-provider circuit breaker, and exponential backoff retry with jitter.
- Operational endpoints: `/health/live`, `/health/ready`, `/metrics` (Prometheus), `/api/v1/openapi.json`, and built-in HTML dashboard at `/`.
- Optional API key authentication (`HOMEPULSE_API_KEY`).
- Docker multi-stage build, `docker-compose.yml`, GitHub Actions CI, and full SDLC documentation.
