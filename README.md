# HomePulse

> An enterprise-grade, zero-API-key Rust service that aggregates **Weather**, **News**, **FX Rates**, **Public Holidays**, and **Earthquake Feeds** for home labs and personal dashboards.

## Features

- **Zero API keys required out of the box**:
  - **Weather**: [Open-Meteo](https://open-meteo.com/) (city geocoding + current conditions + 3-day outlook)
  - **News**: [Hacker News (Algolia)](https://hn.algolia.com/api) & [Spaceflight News API v4](https://api.spaceflightnewsapi.net/v4/docs/)
  - **FX Rates**: [Frankfurter](https://www.frankfurter.app/) (European Central Bank reference rates)
  - **Public Holidays**: [Nager.Date](https://date.nager.at/)
  - **Seismic Activity**: [USGS GeoJSON Feed](https://earthquake.usgs.gov/fdsnws/event/1/)
- **Concurrent Home Digest (`GET /api/v1/digest`)**: Fetches all 5 feeds in parallel via `tokio::join!` with graceful partial degradation.
- **Enterprise Resilience**: Bounded TTL cache, per-provider circuit breakers (`Closed -> Open -> Half-Open`), exponential backoff retries with jitter, and per-upstream timeouts.
- **Observability & Security**: Request ID propagation (`x-request-id`), structured `tracing` logs (pretty or JSON), `/health/live`, `/health/ready`, `/metrics` (Prometheus), `/api/v1/openapi.json`, optional `HOMEPULSE_API_KEY` protection, and `unsafe_code = "forbid"`.
- **Built-in Web Dashboard (`GET /`)**: Ready to open on a home server, Raspberry Pi, or browser.

## Quick Start

### 1. Run Locally with Cargo
```bash
cp .env.example .env
cargo run --release
```
Open `http://localhost:8080/` in your browser or test with `curl`:
```bash
curl http://localhost:8080/api/v1/weather?city=Seattle
curl http://localhost:8080/api/v1/news?source=hn&topic=rust&limit=5
curl http://localhost:8080/api/v1/fx?base=USD&symbols=EUR,GBP,JPY
curl http://localhost:8080/api/v1/holidays?country=US&year=2026
curl http://localhost:8080/api/v1/earthquakes?min_magnitude=4.0&limit=5
curl http://localhost:8080/api/v1/digest
```

### 2. Run with Docker Compose
```bash
docker compose up -d --build
```

## SDLC & Quality Gates
- [SDLC Process](docs/SDLC.md)
- [Architecture](docs/ARCHITECTURE.md)
- [API Reference](docs/API.md)
- [CI Workflow Template](docs/ci-workflow.yml) (copy to `.github/workflows/ci.yml` to enable GitHub Actions)
- [Changelog](CHANGELOG.md)
- [Security Policy](SECURITY.md)
- [Contributing](CONTRIBUTING.md)

Run all quality checks locally:
```bash
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --all-targets
```
