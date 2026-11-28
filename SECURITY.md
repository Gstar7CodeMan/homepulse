# Security Policy

## Supported Versions
| Version | Supported |
|---|---|
| 0.1.x | Yes |

## Security Practices in HomePulse
- `unsafe_code = "forbid"` is enforced at compile time via `Cargo.toml`.
- TLS uses pure-Rust `rustls` on Linux/Docker/macOS and Windows SChannel (`native-tls`) on Windows rather than OpenSSL C bindings.
- Optional API key protection (`HOMEPULSE_API_KEY`) uses constant-time comparison.
- Container runs as an unprivileged non-root user.
- Request bodies and query parameters are strictly bounded and validated.

## Reporting a Vulnerability
Please open a private GitHub Security Advisory on the repository or contact the repository maintainer directly rather than filing a public issue with exploit details.
