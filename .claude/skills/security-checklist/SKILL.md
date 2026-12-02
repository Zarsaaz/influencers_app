---
name: security-checklist
description: Security rules for this platform's Rust API and Next.js site, based on the OWASP API Security Top 10 (2023) and ASVS. Use when adding or changing any endpoint, auth/session code, payment or Instagram integration, file upload, database query, or before finishing a phase (then also run /security-review).
---

# Security checklist

Walk through every section that applies to the change. For each item, either confirm it in code or fix it. Add a test for every authorization rule.

## 1. Authorization (BOLA / BFLA — OWASP API1, API5)

- Every query touching user-owned data filters by the session's owner: `WHERE brand_id = $session_brand_id`. Never trust an ID from the path/body alone.
- Role checks (creator / brand / admin) happen in an extractor or middleware, not ad-hoc in handlers.
- Return 404 (not 403) for objects the caller doesn't own, to avoid leaking existence.
- Test: user A cannot read/update/delete user B's object.

## 2. Authentication & sessions (API2)

- Brand passwords: argon2id with per-hash salt; min length 10; check against a small common-password list.
- Sessions: 256-bit random opaque token, store only its SHA-256 hash in Redis; cookie `HttpOnly; Secure; SameSite=Lax; Path=/`. Rotate on login and privilege change; idle expiry + absolute expiry; logout deletes server-side.
- Email verification and password reset tokens: single-use, hashed at rest, short expiry (≤ 1h), constant-time compare.
- Rate-limit login, signup, reset and verification by IP and by account (Redis helper in the API).
- Don't reveal whether an email exists (same response for known/unknown).

## 3. Instagram OAuth

- Use a server-generated `state` stored in Redis (10 min, single use) and verify it on callback.
- Exchange the code server-side only; never expose the app secret to the browser.
- Store access tokens encrypted (AES-256-GCM, key `TOKEN_ENCRYPTION_KEY`, random nonce per value). Log neither tokens nor codes.
- Request only the scopes needed (`instagram_business_basic`; insights only when used).

## 4. Payments (JazzCash / Easypaisa / card)

- Credit Sparks ONLY after server-to-server verification (webhook/IPN signature + amount + currency + order id match). Ignore the browser redirect result.
- Verify signatures with constant-time comparison (`subtle`/`hmac::verify_slice`).
- Idempotency: unique constraint on provider transaction id; re-delivered webhooks are no-ops.
- Ledger: double-entry rows, amounts as integer paisa (`i64`), never floats; balance = sum of ledger rows; changes inside one DB transaction.
- Store raw webhook payloads in `webhook_events` for audit.

## 5. Input, output & resources (API4, API8)

- Validate every request body with the domain validators; reject unknown enum values.
- Body size limits (global 64 KiB; raise per route only when needed), request timeouts, pagination caps (max 100).
- SQL only through sqlx macros / bound parameters — no string-built SQL.
- Errors are RFC 9457 problem+json; 5xx responses never include internals; log them with the request id.
- Uploads (later): check magic bytes, size cap, random server-side names, store outside the web root / in object storage, serve with `Content-Disposition`.

## 6. Web app (Next.js)

- Browser talks to the API only via same-origin `/api/*` rewrite → cookies stay first-party.
- State-changing API routes check `Origin` matches `APP_BASE_URL` (CSRF defence on top of SameSite).
- Security headers are set in `next.config.ts`. A nonce-based CSP is set per request in `proxy.ts` (keep `form-action` in sync with the payment hosts).
- Never put secrets in `NEXT_PUBLIC_*` variables.

## 7. Secrets & config

- Real secrets only in local `.env` (gitignored) or the production secret manager. `.env.example` holds safe dev placeholders.
- Config wraps secrets in `secrecy::SecretString`; `Debug` output must not print them.
- Rotate `TOKEN_ENCRYPTION_KEY` with a key-id prefix on ciphertexts when you add rotation.

## 8. Logging & privacy

- Request id on every log line. Redact `authorization`, `cookie`, tokens, phone numbers, CNIC.
- Admin actions write to `audit_log`.

## 9. Dependencies & CI

- `cargo deny check` (advisories, licenses, bans) and `pnpm audit --prod` in CI.
- Pin versions; review new crates/packages for maintenance and license before adding.

## Before finishing a phase

1. Re-read this checklist against the diff.
2. Run the built-in `/security-review` and fix findings.
3. Run `cargo clippy -- -D warnings`, `cargo test`, `pnpm lint`, `pnpm typecheck`.
