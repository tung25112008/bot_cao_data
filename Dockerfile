# ==============================================================================
# Stage 1: Build stage with Rust & musl toolchain
# ==============================================================================
FROM rust:1-alpine AS builder

# Install build dependencies: musl-dev, gcc, make, pkgconfig, openssl-dev
RUN apk add --no-cache \
    musl-dev \
    pkgconfig \
    openssl-dev \
    openssl-libs-static \
    build-base \
    ca-certificates

WORKDIR /app

# Cache dependency compilation using dummy sources.
# Cargo.lock is copied when present so dependency versions stay pinned and cached.
COPY Cargo.tom[l] Cargo.loc[k] ./
RUN mkdir -p src && \
    echo "fn main() {}" > src/main.rs && \
    touch src/lib.rs && \
    cargo build --release && \
    rm -rf src

# Copy actual source code
COPY src ./src

# Build the release binary and strip debug symbols to achieve minimal footprint (~7MB binary)
RUN touch src/main.rs src/lib.rs && \
    cargo build --release && \
    strip target/release/tech-news-scraper

# ==============================================================================
# Stage 2: Ultra-lightweight runtime container (~15MB total)
# ==============================================================================
FROM alpine:3.20 AS runtime

# Install TLS root certificates, timezone data, and OpenSSL runtime libraries
RUN apk add --no-cache \
    ca-certificates \
    tzdata \
    openssl \
    && rm -rf /var/cache/apk/*

# Security: Create non-root user and group
RUN addgroup -S appgroup && adduser -S appuser -G appgroup

# Create persistent storage folder for SQLite database
RUN mkdir -p /data && chown -R appuser:appgroup /data

# Copy stripped binary from builder
COPY --from=builder /app/target/release/tech-news-scraper /usr/local/bin/tech-news-scraper

# Default configuration environment variables
ENV RUST_LOG=info \
    DATABASE_PATH=/data/tech_news.db \
    CRAWL_INTERVAL_SECS=1800 \
    HTTP_TIMEOUT_SECS=30

USER appuser
WORKDIR /data

# Expose optional health check port if deployed as Web Service on Render / PaaS
EXPOSE 10000

# Default entrypoint runs the 24/7 background worker daemon
ENTRYPOINT ["tech-news-scraper"]
CMD ["daemon"]
