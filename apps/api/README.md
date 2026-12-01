# Backend (Rust API)

Cargo workspace (edition 2024, Rust 1.97):

| crate | what |
|---|---|
| `crates/server` | Axum HTTP server (binary `api`): config, telemetry, middleware, routes, OpenAPI |
| `crates/domain` | Pure business rules and types (validation, `Email`, `Role`, `Paisa`); no I/O |
| `crates/integrations` | `Mailer` (SMTP via lettre + in-memory test double), `InstagramProvider`, `PaymentProvider` (mock implementations) |
| `migrations/` | SQL migrations, embedded into the binary with `sqlx::migrate!` |
| `.sqlx/` | Offline metadata for the compile-time checked `sqlx::query!` macros (commit it) |

## Run

Postgres, Redis and Mailpit must be running: `pnpm infra:up` (Docker) or
`./scripts/cloud-services.sh` (native, from the repo root). Then:

```bash
cp ../.env.example ../.env      # once; the API reads ../.env (or ./.env) in development only
cargo run -p server                # from apps/api/  (or `pnpm dev:api` from the repo root)
```

- `GET  /health/live`, `GET /health/ready`
- `GET  /api/v1/meta`
- `POST /api/v1/waitlist` (confirmation mail lands in Mailpit: http://localhost:8025)
- `GET  /api/docs/openapi.json`; interactive reference at `/api/docs` when `APP_ENV=development`

Migrations run at startup when `RUN_MIGRATIONS=true` (default in development). Stop with
Ctrl+C / SIGTERM: in-flight requests and queued emails get a graceful drain.

## Test & lint

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace          # needs Postgres (role with CREATEDB) + Redis
cargo deny check                # advisories, licenses, bans (cargo install cargo-deny)
```

Integration tests (`crates/server/tests`) use `#[sqlx::test]`, which creates a throw-away
database per test from `DATABASE_URL` (taken from the environment or the nearest `.env`).

## SQL and offline mode

Queries use `sqlx::query!`/`query_scalar!`, checked against a real database at compile
time. With `DATABASE_URL` unset (or `SQLX_OFFLINE=true`) the macros use `.sqlx/` instead,
so builds and CI need no database. After adding or changing a query or migration:

```bash
cargo install sqlx-cli --no-default-features --features rustls,postgres --locked   # once
export DATABASE_URL=postgres://dealpakki:dealpakki@localhost:5432/dealpakki
sqlx migrate run --source migrations      # apply to the dev database
cargo sqlx prepare --workspace            # refresh .sqlx/ and commit it
cargo sqlx prepare --workspace --check    # CI: fail if .sqlx/ is stale
```

New migration: `sqlx migrate add -r <name> --source migrations` (or a timestamped
`YYYYMMDDHHMMSS_name.sql` file).

## Environment variables

All read at startup, validated together; the process exits with a list of every problem.
Secrets are held in `secrecy` types and never printed.

| variable | required | notes |
|---|---|---|
| `APP_ENV` | no (development) | `development` \| `test` \| `staging` \| `production`. Development: pretty logs, `.env` loading, docs UI. Others: JSON logs |
| `APP_BASE_URL` | yes | Website URL; its origin is the only CORS origin (with credentials) |
| `API_BIND_ADDR` | no (`0.0.0.0:8080`) | |
| `RUST_LOG` | no | `tracing` filter, e.g. `info,api=debug,tower_http=info,sqlx=warn` |
| `DATABASE_URL` | yes | Postgres URL |
| `DATABASE_MAX_CONNECTIONS` | no (10) | pool size, 1..=200 |
| `RUN_MIGRATIONS` | no | default `true` in development/test, `false` in staging/production |
| `REDIS_URL` | yes | rate limiting; the API still starts if Redis is down (see below) |
| `SMTP_HOST`, `SMTP_PORT` | yes | Mailpit: `localhost:1025` |
| `SMTP_TLS` | no | `none` \| `starttls` \| `tls`; default `none` in development/test, `starttls` elsewhere |
| `SMTP_USERNAME`, `SMTP_PASSWORD` | no | set both or neither |
| `EMAIL_FROM` | yes | `Name <address>`; quote it in `.env` (it contains spaces) |
| `INSTAGRAM_PROVIDER`, `PAYMENT_PROVIDER` | no (`mock`) | `live` is not implemented yet and fails at startup |
| `INSTAGRAM_APP_ID`, `INSTAGRAM_APP_SECRET` | when Instagram is `live` | |
| `TOKEN_ENCRYPTION_KEY` | yes | base64 of exactly 32 bytes: `openssl rand -base64 32`. The dev placeholder is rejected in staging/production |
| `TRUST_PROXY` | no (`false`) | when `true`, the client IP is the right-most `X-Forwarded-For` entry (the one added by our own proxy). Only enable behind a trusted reverse proxy |

## Conventions

- Errors: every non-2xx response is RFC 9457 `application/problem+json`
  (`type`, `title`, `status`, `detail`, `code`, optional `errors: [{field, message}]`).
  Branch on `code`. 5xx bodies never contain internals; details are logged with the request id.
- Every response has `x-request-id` (generated UUIDv7, or a sane upstream value).
- Rate limiting: `rate_limit::RateLimitPolicy` + `rate_limit::guard` middleware, a Redis
  fixed window keyed by client IP (IPv6 grouped by /64). Each policy picks what happens when
  Redis is down: the waitlist **fails open** (allows the request and logs a warning) because a
  public sign-up form should keep working; login-like endpoints should **fail closed** (503).
- Money is always `domain::Paisa` (integer paisa), never floats.
- Bodies are limited to 64 KiB and requests time out after 15 s (503).
