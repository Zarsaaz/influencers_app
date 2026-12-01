---
name: axum-conventions
description: How to add or change code in the Rust API (apps/api) — crate boundaries, adding an endpoint end to end (domain rule → repo query → handler → OpenAPI → route → tests), errors, validation, rate limits, background work, migrations and sqlx offline data. Use for any backend change; pair with security-checklist.
---

# Rust API conventions (`apps/api`)

Cargo workspace, edition 2024, resolver 3.
- Axum 0.8
- sqlx 0.9 (Postgres, compile-time checked)
- `redis` with `ConnectionManager`
- utoipa + utoipa-axum
- garde
- lettre

## Crate boundaries

| Crate | Owns | Must not |
|---|---|---|
| `crates/domain` | Business types and rules: `Email`, `Role`, `Paisa` (money as `i64`), validation, input→validated types (e.g. `WaitlistSignup::validate() -> NewWaitlistEntry`) | Depend on axum, sqlx, tokio or any I/O |
| `crates/integrations` | Outside world behind traits: `Mailer` (SMTP + `InMemoryMailer`), `InstagramProvider`, `PaymentProvider`, each with a `Mock*` | Know about HTTP routes or the database |
| `crates/server` | HTTP: config, telemetry, state, middleware, error mapping, extractors, rate limits, `repo/` (SQL), `routes/`, `emails.rs`, OpenAPI | Hold business rules that belong in `domain` |

## Adding an endpoint (checklist)

1. **Domain:**
   - Add the request type and its rules in `domain` with unit tests.
   - Normalize input there: trim, lowercase, collapse whitespace.
   - Reject control characters.
2. **Migration:** add one with `sqlx migrate add -r <name> --source migrations`. Mirror important rules as `CHECK` constraints. Never edit an applied migration.
3. **Repo:**
   - Add `repo/<feature>.rs` with functions taking `impl PgExecutor<'e>`, so they work with a pool or a transaction.
   - Use `sqlx::query!` / `query_as!` / `query_scalar!` only, never string-built SQL.
   - Ids come from `Uuid::now_v7()` in Rust.
4. **Handler:** add `routes/<feature>.rs`.
   - Use `crate::extract::Json`, never `axum::Json`, as the extractor: it turns body errors into problem+json.
   - Return `Result<_, AppError>`. Use `?` on domain validation and repo calls.
   - Document it with `#[utoipa::path(...)]`, listing every status, problem responses included (`content_type = "application/problem+json"`).
   - Expose `pub fn router(state: &AppState) -> OpenApiRouter<AppState>` using `routes!(handler)`.
5. **Wire up:** `.merge(<feature>::router(state))` in `routes/mod.rs`. Add schemas/tags in `openapi.rs` if needed.
6. **Rate limit:** define a `RateLimitPolicy` const in `rate_limit.rs`. Attach it with `route_layer(from_fn_with_state(Guard::new(state, &POLICY), rate_limit::guard))`. Choose `FailureMode::Closed` for auth and payments, `Open` only for harmless endpoints.
7. **Tests:**
   - Add integration tests in `crates/server/tests/` with `#[sqlx::test(migrations = "../../migrations")]` and the helpers in `tests/common` (real router, in-memory mailer, unique client IP per test).
   - Cover the happy path, validation (422 shape), authorization (another user gets 404), and rate limiting.
8. **Offline data:** run `cargo sqlx prepare --workspace` with the dev DB running and commit `.sqlx/`.

## Errors

- One enum: `AppError` (`error.rs`). It maps to RFC 9457 `application/problem+json` with a stable machine `code`:
  - `validation_failed`, `invalid_body`, `invalid_json`, `unsupported_media_type`, `payload_too_large`
  - `rate_limited`, `not_found`, `method_not_allowed`, `service_unavailable`, `internal_error`
- Clients branch on `code`, never on `title` or `detail`.
- 5xx responses never expose internals. They are logged with the request id.
- Add a new variant only for a new client-visible behaviour, and give it a code.

## Async & background work

- Side effects that must not block the response (emails) go through `state.background.spawn(fut.in_current_span())`, with a timeout inside. Shutdown waits for them.
- Wrap every outbound call (SMTP, Instagram, payments, Redis) in a timeout.

## Config

- New settings go on `Config` (`config.rs`) and must be:
  - read from env
  - validated at startup, with all problems reported at once
  - stored as `SecretString` if secret
  - added to `.env.example` with a safe dev default
- Provider switches use `*_PROVIDER=mock|live`. `live` must fail fast until a real implementation exists.

## Logging

- Use `tracing` with structured fields: `tracing::info!(waitlist_id = %id, "...")`. No `println!`.
- Never log secrets, tokens, full emails or phone numbers.

## Money

- `domain::money::Paisa` (`i64`). Never `f32` or `f64`. Store as `BIGINT`.

## Before you finish

```bash
cd apps/api
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace          # needs Postgres + Redis (pnpm infra:up / ./scripts/cloud-services.sh)
cargo sqlx prepare --workspace --check
cargo deny check
```
