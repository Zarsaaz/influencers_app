# DealPakki: micro-creators × brands

A marketplace for Pakistan's micro-creators (2k–50k followers) and the small brands that need them. Creators get verified stats and clear, paid offers. Brands get creators they can trust, and their deal requests always get an answer.

> "DealPakki" is a working name. Change it in `apps/web/src/lib/site.ts`.

| | |
|---|---|
| Website | Next.js 16 · TypeScript · Tailwind CSS v4 · Motion (`apps/web`) |
| API | Rust · Axum 0.8 · sqlx 0.9 (Postgres) · Redis (`backend/`) |
| Local infra | Postgres 17 · Redis 7 · Mailpit (`infra/docker-compose.yml`) |
| Plan | [`docs/PLAN.md`](docs/PLAN.md) (Roman Urdu) |

## Quick start (Docker Desktop)

```bash
cp .env.example .env
pnpm install
pnpm dev:all        # starts Postgres + Redis + Mailpit, then the API and the website
```

If you use Claude Code, just type **`/local-up`**. The skill in `.claude/skills/local-up` checks Docker, creates `.env`, starts everything, runs a smoke test and prints the URLs.

| Service | URL |
|---|---|
| Website | http://localhost:3000 |
| Design system | http://localhost:3000/design |
| API | http://localhost:8080 · OpenAPI at `/api/docs/openapi.json` |
| Mailpit inbox | http://localhost:8025 |

Without Docker (Linux / cloud sessions), run `./scripts/cloud-services.sh` to start native Postgres, Redis and Mailpit instead of `pnpm infra:up`.

## Layout

```
apps/web/                 Next.js site (landing, /design, later the app)
backend/crates/api        Axum HTTP server: config, middleware, routes, OpenAPI
backend/crates/domain     Business rules, no HTTP
backend/crates/integrations  Mailer, Instagram and payment providers (+ mocks)
backend/migrations        SQL migrations (run on API boot in development)
infra/                    Docker Compose for local services
scripts/                  cloud-services.sh (native services, no Docker)
.claude/skills/           Project skills: local-up, design-system, security-checklist, axum-conventions
docs/                     Plan and decisions
```

## Common commands

| Task | Command |
|---|---|
| Web dev server | `pnpm dev:web` |
| API dev server | `pnpm dev:api` |
| Both | `pnpm dev` |
| Lint / typecheck web | `pnpm lint` · `pnpm typecheck` |
| Build web | `pnpm build:web` |
| Backend checks | `cd backend && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace` |
| Refresh sqlx offline data | `cd backend && cargo sqlx prepare --workspace` (needs a running DB) |
| Stop / wipe local infra | `pnpm infra:down` · `pnpm infra:reset` |

## Secrets

`.env.example` contains only safe development defaults. Real keys go in two places only:
- your local `.env`, which is gitignored
- the production secret manager

This covers the Instagram app secret, the payment gateway keys and the token-encryption key. Development and tests use mock Instagram and payment providers, so you need no real keys to work on the app.
