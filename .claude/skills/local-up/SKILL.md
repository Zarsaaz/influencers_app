---
name: local-up
description: One-command local setup for this repo on a developer machine. Starts Postgres, Redis and Mailpit in Docker Desktop, creates .env, installs deps, runs the Rust API (migrations run on boot) and the Next.js site, then reports the URLs. Use when the user says "/local-up", "run it locally", "start the stack", "local setup", or asks to stop it ("/local-up down").
---

# Local stack: one command

Goal: from a fresh clone to a running app with every service connected, without the user touching a terminal. Be brief in chat: report each step as ✓ / ✗ and finish with the URL table.

If the argument is `down`, jump to **Stopping**.

## 1. Preconditions (check, don't install silently)

Run these and report what's missing in plain words:

- `docker info` succeeds → Docker Desktop is running. If not: ask the user to open Docker Desktop and wait for "Engine running", then retry. On Linux without Docker, fall back to `./scripts/cloud-services.sh` (native Postgres/Redis/Mailpit) and continue.
- `node -v` ≥ 22 and `pnpm -v` ≥ 10 (suggest `corepack enable` if pnpm is missing).
- `cargo -V` (Rust toolchain; suggest https://rustup.rs if missing).

## 2. Environment file

- If `.env` does NOT exist: `cp .env.example .env` and say so.
- If it exists: never overwrite it. Compare keys with `.env.example` and list any keys missing from `.env` (append them only if the user agrees).
- Never print secret values from `.env`.

## 3. Dependencies

- `pnpm install` (root; installs the web app too).
- Backend deps compile on first run — warn that the first `cargo run` takes a few minutes.

## 4. Infrastructure

```bash
pnpm infra:up
```

This runs `docker compose -f infra/docker-compose.yml up -d --wait`, which blocks until Postgres, Redis and Mailpit report healthy. If a port is busy (5432 / 6379 / 1025 / 8025), find the process (`lsof -i :PORT` on macOS/Linux, `netstat -ano | findstr PORT` on Windows) and ask before stopping anything.

## 5. Apps

Start both as background processes and wait until they answer:

```bash
pnpm dev:api    # Rust API on :8080 — runs SQL migrations on boot
pnpm dev:web    # Next.js on :3000 — proxies /api/* to the API
```

- API ready when `curl -fsS http://localhost:8080/health/ready` returns `"status":"ok"`.
- Web ready when `curl -fsS -o /dev/null http://localhost:3000` succeeds.
- If the API fails, show the last 30 lines of its log and the likely cause (DB not reachable, bad `.env` value, port in use).

## 6. Smoke test

Sign up a throwaway brand through the website proxy and confirm the verification email reached Mailpit. The API checks `Origin` on every write (CSRF), so send it like a browser would:

```bash
curl -fsS -o /dev/null -w '%{http_code}\n' -X POST http://localhost:3000/api/v1/auth/brand/signup \
  -H 'content-type: application/json' -H 'origin: http://localhost:3000' \
  -d "{\"email\":\"smoke+$(date +%s)@example.com\",\"password\":\"Smoke-test-pass-1\",\"brand_name\":\"Smoke Test\"}"
curl -fsS http://localhost:8025/api/v1/messages | head -c 300
```

Expect `201`, and a "Verify your email" message at the top of the inbox.

## 7. Report

| Service | URL |
|---|---|
| Website | http://localhost:3000 |
| Design system | http://localhost:3000/design |
| API | http://localhost:8080 (docs: /api/docs/openapi.json) |
| Mailpit inbox | http://localhost:8025 |
| Postgres | `postgres://dealpakki:dealpakki@localhost:5432/dealpakki` |
| Redis | `redis://localhost:6379` |

## Stopping

- Stop the two dev processes you started.
- `pnpm infra:down` keeps data; `pnpm infra:reset` wipes the database and Redis volumes. Ask before running `infra:reset`.
