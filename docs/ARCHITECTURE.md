# Architecture — HomePulse

## High-Level Component Diagram

```text
+-------------------------------------------------------------------+
|                        Clients / Home Lab                         |
|   Browser Dashboard (/)   |   curl / Home Assistant / Scripts     |
+-------------------------------------------------------------------+
                                 |
                                 v
+-------------------------------------------------------------------+
|                    Axum HTTP & Tower Middleware                   |
|  RequestId (x-request-id) -> TraceLayer -> Timeout -> CORS ->     |
|  Optional API Key Auth (x-api-key / Bearer)                       |
+-------------------------------------------------------------------+
         |                       |                       |
         v                       v                       v
  Health & Metrics         API Handlers             Web Dashboard
  /health/live             /api/v1/weather          GET /
  /health/ready            /api/v1/news
  /metrics (Prometheus)    /api/v1/fx
                           /api/v1/holidays
                           /api/v1/earthquakes
                           /api/v1/digest (tokio::join!)
                           /api/v1/openapi.json
                                 |
                                 v
+-------------------------------------------------------------------+
|                       Resilience Layer                            |
|  [Bounded TTL Cache] -> [Circuit Breaker] -> [Retry w/ Jitter]    |
+-------------------------------------------------------------------+
                                 |
                                 v
+-------------------------------------------------------------------+
|                     Upstream Public APIs (HTTPS)                  |
|  Open-Meteo | HN Algolia | Spaceflight News | Frankfurter |       |
|  Nager.Date | USGS Earthquake Feed                                |
+-------------------------------------------------------------------+
```

## Resilience Patterns

### 1. Bounded TTL Cache (`src/resilience/cache.rs`)
- Reduces latency for home dashboards and protects free public APIs from rate limits.
- Per-provider configurable TTLs (e.g., Weather 5m, News 3m, FX 15m, Holidays 24h, Earthquakes 5m).
- Bounded entry limit (`HOMEPULSE_CACHE_MAX_ENTRIES`) with expired-first and oldest-entry eviction to keep memory flat.

### 2. Per-Provider Circuit Breaker (`src/resilience/circuit_breaker.rs`)
- Tracks consecutive failures per upstream provider (`weather`, `geocoding`, `news_hn`, `news_spaceflight`, `fx`, `holidays`, `earthquakes`).
- **Closed**: Requests flow normally; failures increment counter.
- **Open**: Once `HOMEPULSE_CB_FAILURE_THRESHOLD` consecutive failures occur, requests fail fast with `503 Service Unavailable` until `HOMEPULSE_CB_OPEN_SECS` elapses.
- **Half-Open**: Allows a single probe request; success resets to **Closed**, failure returns to **Open**.

### 3. Retry with Exponential Backoff & Jitter (`src/resilience/retry.rs`)
- Retries idempotent GET calls only on transient transport failures, `429`, or `5xx` responses.
- Never retries `4xx` client/validation responses.

## Partial Degradation in `/api/v1/digest`
The unified digest executes all 5 upstream queries concurrently via `tokio::join!`. Each section returns either `"status": "ok"` with `data` or `"status": "degraded"` with an error summary, ensuring a single flaky public API never breaks the entire home dashboard.
