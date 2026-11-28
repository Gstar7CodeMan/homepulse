# API Reference — HomePulse (`v1`)

Base URL (default): `http://localhost:8080`

## Authentication
- When `HOMEPULSE_API_KEY` is unset/empty (default for home LAN use), all endpoints are open.
- When `HOMEPULSE_API_KEY` is configured, all `/api/v1/*` endpoints require either:
  - Header: `x-api-key: <token>`
  - Header: `Authorization: Bearer <token>`
- Health probes (`/health/live`, `/health/ready`), `/metrics`, and `/` remain accessible for orchestrators.

## Error Envelope
All API errors return a consistent JSON structure with `x-request-id` echoed in the response header:

```json
{
  "error": {
    "code": "BAD_REQUEST",
    "message": "limit must be between 1 and 25",
    "request_id": "7f3c2d88-4c53-4a8e-9b70-48e0b74d9a2a",
    "timestamp": "2026-11-28T22:10:00Z"
  }
}
```

## Endpoints

### Operational & Dashboard
| Method | Path | Description |
|---|---|---|
| `GET` | `/` | Interactive HTML Home Dashboard |
| `GET` | `/health/live` | Liveness probe (`200 OK`) |
| `GET` | `/health/ready` | Readiness probe with per-provider circuit breaker & cache stats |
| `GET` | `/metrics` | Prometheus text exposition metrics |
| `GET` | `/api/v1/openapi.json` | OpenAPI 3.0 specification |

### Public Data APIs
| Method | Path | Query Parameters | Upstream |
|---|---|---|---|
| `GET` | `/api/v1/weather` | `city` (optional) OR `lat` + `lon` (optional, falls back to configured home defaults) | Open-Meteo |
| `GET` | `/api/v1/news` | `source` (`hn` \| `spaceflight`, default `hn`), `topic` (optional), `limit` (`1..=25`, default `10`) | HN Algolia / Spaceflight News v4 |
| `GET` | `/api/v1/fx` | `base` (3-letter ISO currency, default `USD`), `symbols` (comma-separated, optional) | Frankfurter (ECB) |
| `GET` | `/api/v1/holidays` | `country` (2-letter ISO code, default `US`), `year` (`1970..=2100`, default current year) | Nager.Date |
| `GET` | `/api/v1/earthquakes` | `min_magnitude` (`0.0..=10.0`, default `2.5`), `limit` (`1..=25`, default `10`) | USGS GeoJSON Feed |
| `GET` | `/api/v1/digest` | `city`, `topic`, `base`, `country`, `min_magnitude` (all optional; uses defaults) | Concurrent aggregation of all 5 |
