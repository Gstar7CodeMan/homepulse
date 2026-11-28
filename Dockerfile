# syntax=docker/dockerfile:1

FROM rust:1.83-bookworm AS builder
WORKDIR /app

# Cache dependencies first
COPY Cargo.toml Cargo.lock* ./
RUN mkdir src && echo "fn main() {}" > src/main.rs && cargo build --release && rm -rf src

# Build actual application
COPY src ./src
RUN touch src/main.rs && cargo build --release --locked 2>/dev/null || cargo build --release

FROM debian:bookworm-slim AS runtime
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --create-home --uid 10001 homepulse

USER homepulse
WORKDIR /home/homepulse
COPY --from=builder /app/target/release/homepulse /usr/local/bin/homepulse

ENV HOMEPULSE_HOST=0.0.0.0 \
    HOMEPULSE_PORT=8080 \
    HOMEPULSE_LOG_FORMAT=json \
    RUST_LOG=homepulse=info,tower_http=info

EXPOSE 8080

HEALTHCHECK --interval=30s --timeout=5s --start-period=5s --retries=3 \
    CMD curl -fsS http://localhost:8080/health/live || exit 1

ENTRYPOINT ["/usr/local/bin/homepulse"]
