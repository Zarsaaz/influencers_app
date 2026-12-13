# Backend (Rust API)

Cargo workspace (edition 2024, Rust 1.97):

| crate | what |
|---|---|
| `crates/server` | Axum HTTP server (binary `server`): config, telemetry, middleware, auth/sessions, routes, OpenAPI, `create-admin` CLI |
| `crates/domain` | Pure business rules and types (validation, `Email`, `Role`, `Password`, email tokens, `Paisa`); no I/O |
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
- `POST /api/v1/auth/{brand/signup,signin,signout,verify-email,resend-verification,forgot-password,reset-password}`
  (verify / reset emails land in Mailpit: http://localhost:8025)
- `GET  /api/v1/me`, `POST /api/v1/me/password`
- `GET  /api/docs/openapi.json`; interactive reference at `/api/docs` when `APP_ENV=development`

Create (or reset) an admin account:

```bash
cargo run -p server -- create-admin --email admin@example.com --password '<10+ chars>'
```

Review every transactional email (one of each, with sample data) in Mailpit. Development
only; it sends through the configured SMTP server:

```bash
cargo run -p server -- email-preview                      # to preview@collabseal.local
cargo run -p server -- email-preview --to you@example.com
```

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
| `APP_BASE_URL` | yes | Website URL: the only CORS origin (with credentials), the origin required by the CSRF check, and the base of email links |
| `API_BIND_ADDR` | no (`0.0.0.0:8080`) | |
| `RUST_LOG` | no | `tracing` filter, e.g. `info,api=debug,tower_http=info,sqlx=warn` |
| `DATABASE_URL` | yes | Postgres URL |
| `DATABASE_MAX_CONNECTIONS` | no (10) | pool size, 1..=200 |
| `RUN_MIGRATIONS` | no | default `true` in development/test, `false` in staging/production |
| `REDIS_URL` | yes | sessions and rate limiting; the API still starts if Redis is down, but sign-in and authenticated endpoints answer 503 until it is back |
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
- Rate limiting: a `rate_limit::RateLimitPolicy` (Redis fixed window), applied per client IP
  with the `rate_limit::guard` middleware (IPv6 grouped by /64) or per account/email inside a
  handler with `state.rate_limiter.enforce(&POLICY, &subject)` (hash emails with
  `rate_limit::hashed_subject`). Auth, payments and offers **fail closed** (503) when Redis is
  down; harmless features (chat) may fail open.
- Sessions: `dp_session` cookie (HttpOnly, SameSite=Lax, Secure outside development/test)
  holding an opaque token; Redis keeps `sess:{sha256}` (7-day idle, 30-day absolute) and
  `user_sess:{user_id}` for revoke-all. Role checks are extractors (`AuthUser`, `BrandUser`,
  `CreatorUser`, `AdminUser`, `VerifiedBrand`), never ad hoc in handlers.
- CSRF: non-GET `/api/v1/*` requests need `Origin` (or `Referer`) equal to `APP_BASE_URL`'s
  origin, else 403 `bad_origin` (payment callbacks and `/api/v1/dev/*` are exempt).
- Money is always `domain::Paisa` (integer paisa), never floats.
- Bodies are limited to 64 KiB and requests time out after 15 s (503).
