# syntax=docker/dockerfile:1
#
# CollabSeal API (Rust / Axum) production image.
#
# The build context is apps/api:
#   docker build -t collabseal-api apps/api
#
# Commands (the image's entrypoint is the `server` binary):
#   (none)            serve the API on API_BIND_ADDR (default 0.0.0.0:8080)
#   migrate           apply pending SQL migrations and exit. Production keeps
#                     RUN_MIGRATIONS=false and runs this once before the API starts
#                     (the `migrate` service in infra/docker-compose.prod.yml).
#   create-admin      --email <e> --password <p>: create or reset a moderation admin
#   platform-admin-hash --email <e> --password <p>: print the owner console env lines
#   healthcheck       the HEALTHCHECK below: exit 0 when /health/live answers 200
#
# sqlx checks every query at compile time against the committed .sqlx/ data
# (SQLX_OFFLINE=true), so no database is needed to build.

ARG RUST_VERSION=1.97.0
ARG DEBIAN_RELEASE=bookworm

# ---- chef: Rust toolchain + cargo-chef (dependency caching) ----
FROM rust:${RUST_VERSION}-slim-${DEBIAN_RELEASE} AS chef
RUN cargo install cargo-chef --locked --version 0.1.78
WORKDIR /app

# ---- planner: a recipe of the dependency graph (changes only with Cargo.toml/lock) ----
FROM chef AS planner
COPY . .
RUN cargo chef prepare --recipe-path recipe.json

# ---- builder: dependencies first (cached layer), then the workspace ----
FROM chef AS builder
ENV SQLX_OFFLINE=true \
    CARGO_TERM_COLOR=never
COPY --from=planner /app/recipe.json recipe.json
RUN cargo chef cook --release --locked --recipe-path recipe.json
COPY . .
RUN cargo build --release --locked -p server --bin server \
    && cp target/release/server /usr/local/bin/server

# ---- runtime: Debian slim, CA certificates only, non-root ----
FROM debian:${DEBIAN_RELEASE}-slim AS runtime
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd --system --gid 10001 collabseal \
    && useradd --system --uid 10001 --gid collabseal --no-create-home \
        --home-dir /nonexistent --shell /usr/sbin/nologin collabseal
COPY --from=builder /usr/local/bin/server /usr/local/bin/server

LABEL org.opencontainers.image.title="collabseal-api" \
      org.opencontainers.image.description="CollabSeal API (Rust / Axum)"

# Safe defaults: production rules on (Secure cookies, no dev keys, no mock providers
# without ALLOW_MOCK_PROVIDERS=true) and no migrations on boot. The env file sets
# everything else (see .env.production.example).
ENV APP_ENV=production \
    API_BIND_ADDR=0.0.0.0:8080 \
    RUN_MIGRATIONS=false \
    RUST_LOG=info,tower_http=info,sqlx=warn

USER 10001:10001
EXPOSE 8080
HEALTHCHECK --interval=30s --timeout=5s --start-period=30s --retries=3 \
    CMD ["/usr/local/bin/server", "healthcheck"]
ENTRYPOINT ["/usr/local/bin/server"]
