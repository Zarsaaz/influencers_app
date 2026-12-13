# CollabSeal: micro-creators × brands

A marketplace for Pakistan's micro-creators (2k–50k followers) and the small brands that need them. Creators get verified stats and clear, paid offers. Brands get creators they can trust, and their deal requests always get an answer.

| | |
|---|---|
| Website | Next.js 16 · TypeScript · Tailwind CSS v4 · Motion (`apps/web`) |
| API | Rust · Axum 0.8 · sqlx 0.9 (Postgres) · Redis (`apps/api`) |
| Local services | Postgres 17 · Redis 7 · Mailpit (`infra/docker-compose.yml`) |
| Plan | [`docs/PLAN.md`](docs/PLAN.md) (Roman Urdu) · v1 contract: [`docs/SPEC.md`](docs/SPEC.md) |

## Run it on your computer

You need [Docker Desktop](https://www.docker.com/products/docker-desktop/), Node.js 22+ with pnpm (`corepack enable`), and Rust (https://rustup.rs).

```bash
git clone https://github.com/Zarsaaz/influencers_app.git
cd influencers_app
cp .env.example .env
pnpm install
pnpm dev:all        # starts Postgres + Redis + Mailpit, then the API and the website
```

If you use Claude Code, open the folder and type **`/local-up`**. The skill does all of the above, runs a smoke test and prints the URLs.

| What | URL |
|---|---|
| Website | http://localhost:3000 |
| Design system | http://localhost:3000/design |
| API | http://localhost:8080 · docs at `/api/docs` (dev) and `/api/docs/openapi.json` |
| Emails (Mailpit inbox) | http://localhost:8025 |
| Owner console | http://localhost:3000/owner/signin |

The first `pnpm dev:all` compiles the Rust API, which takes a few minutes. Later starts are fast.

Without Docker (Linux / cloud sessions), run `./scripts/cloud-services.sh` to start native Postgres, Redis and Mailpit instead of `pnpm infra:up`.

**Ports.** The defaults are 3000 (website), 8080 (API), 5432 (Postgres), 6379 (Redis), 1025 (Mailpit SMTP) and 8025 (Mailpit inbox). If another project already uses one, remap it in a compose override file that you keep out of git (for example `infra/docker-compose.local.yml` listed in `.git/info/exclude`, using `ports: !override`), pass it with a second `-f`, and point `DATABASE_URL`, `REDIS_URL`, `SMTP_PORT` or `API_INTERNAL_URL` in your `.env` at the new ports.

### Demo data and logins (development only)

Fill a fresh local database with demo creators, brands, deals, reviews and a report (`/local-up` does this for you):

```bash
cargo run --manifest-path apps/api/Cargo.toml -p server -- seed-demo
```

It prints the logins when it finishes. The defaults:

| Who | Where | Login |
|---|---|---|
| Brands (4) | `/signin` | `brand1@demo.pk` … `brand4@demo.pk` / `DealPakki-demo-1` |
| Admin | `/signin` → `/admin` | `admin@demo.pk` / `DealPakki-admin-1` (`ADMIN_EMAIL` / `ADMIN_PASSWORD`) |
| Creators (12) | `/signin` → the Instagram button | on the mock Instagram page, enter a seeded username such as `ayesha.threads` |
| Platform owner | `/owner/signin` | `owner@demo.pk` / `DealPakki-owner-1` (the dev hashes in `.env.example`) |

These logins exist only on development databases and demo servers. The seed refuses to run outside `APP_ENV=development` unless the server is a demo deployment (`ALLOW_MOCK_PROVIDERS=true` with its own `ADMIN_PASSWORD`; see [`docs/DEPLOY.md`](docs/DEPLOY.md) §19 for Dokploy), and production refuses to start with the development owner hashes.

## Owner console

`/owner` is the platform owner's private, read-only dashboard: users, revenue, traffic (counted cheaply, without third-party analytics), recent activity, API warnings and errors, and system health. It is separate from the moderation admin panel (`/admin`) and has no database account. Its login is a pair of hashes in the environment, generated with:

```bash
cargo run --manifest-path apps/api/Cargo.toml -p server -- platform-admin-hash --email you@example.com --password 'a-long-password'
```

Leave both `PLATFORM_ADMIN_*` variables empty to switch the console off. Details: [`docs/SPEC.md`](docs/SPEC.md) §17.

## End-to-end tests

A Playwright suite in `apps/web/e2e` drives the real website in Chromium: brand signup with email verification (read from Mailpit), buying Sparks on the mock checkout, offers, a full deal from offer to reviews, offer expiry and the Spark refund, campaigns, admin suspension, the owner console and a few security checks.

It runs against a stack that is already up; it starts nothing itself. You need the website, the API in development mode (mock Instagram and payments, `.env.example` defaults), Postgres, Redis and Mailpit, with the demo data from `seed-demo` (the suite signs in as the seeded brands, admin and owner).

```bash
pnpm --filter web exec playwright install chromium   # once
pnpm e2e                                              # all specs, one worker, headless
pnpm e2e deal-lifecycle                               # one spec
```

| Variable | Default | What |
|---|---|---|
| `E2E_BASE_URL` | `http://localhost:3000` | the website; must match the API's `APP_BASE_URL` (CSRF origin, email links, mock pages) |
| `E2E_MAILPIT_URL` | `http://localhost:8025` | the Mailpit inbox/API |

Remapped ports? Set both, for example `E2E_BASE_URL=http://localhost:3002 E2E_MAILPIT_URL=http://localhost:8026 pnpm e2e`. Every spec creates its own users, so reruns do not collide. A few rate limits shape it: locally every request reaches the API from 127.0.0.1, brand signup allows 5 per hour per IP (one run signs up 2 brands) and a brand may post 10 campaigns a day (one run posts 1). The demo brands' sessions are cached in `apps/web/e2e/.auth/` (gitignored) and reused while the API accepts them. Failures leave a trace and screenshots in `apps/web/test-results/`; `pnpm --filter web exec playwright show-report` opens the HTML report.

CI: [`.github/workflows/e2e.yml`](.github/workflows/e2e.yml) builds the API and the website, seeds a fresh database and runs the suite. It is manual for now (Actions → E2E → Run workflow) and uploads the report, plus traces and server logs when something fails.

## Production

[`docs/DEPLOY.md`](docs/DEPLOY.md) is the step-by-step guide for one VPS: server setup, DNS, `.env.production`, the first deploy, email (SPF/DKIM), switching Instagram and JazzCash from test to live, backups and restore, upgrades, logs, rollback and a security checklist.

The stack is plain Docker Compose (`infra/docker-compose.prod.yml`): Caddy (automatic HTTPS) in front of the website and the API, Postgres with a nightly `pg_dump` backup, and Redis. Only Caddy publishes ports.

```bash
cp .env.production.example .env.production      # fill it in (DEPLOY.md, section 7)
docker compose --env-file .env.production -f infra/docker-compose.prod.yml up -d --build
```

| Image | Dockerfile | Notes |
|---|---|---|
| API | `apps/api/Dockerfile` (context `apps/api`) | cargo-chef build, `SQLX_OFFLINE=true`, Debian slim, non-root. `server migrate` runs the migrations; `server healthcheck` is the container health check. |
| Website | `apps/web/Dockerfile` (context: repo root) | Next.js standalone output, non-root. Needs `--build-arg NEXT_PUBLIC_SITE_URL=https://<domain>`. |

## Folder structure

```
.
├── apps/
│   ├── web/                     Next.js website
│   │   └── src/
│   │       ├── app/             routes only (layout, page, /design)
│   │       ├── components/
│   │       │   ├── ui/          primitives: Box, buttons, Sticker, motion, confetti
│   │       │   └── layout/      nav, footer, wordmark
│   │       ├── features/        feature folders: landing/, auth/, …
│   │       ├── i18n/            copy.ts — every string in English + Roman Urdu
│   │       └── lib/             helpers: cn, fonts, site config, contrast
│   └── api/                     Rust API (Cargo workspace)
│       ├── crates/
│       │   ├── server/          Axum HTTP server: config, middleware, routes, repo (SQL), OpenAPI
│       │   ├── domain/          business rules, no I/O
│       │   └── integrations/    Mailer, Instagram, payments (+ mocks)
│       ├── migrations/          SQL migrations (run on API boot in development)
│       └── .sqlx/               offline query data for builds without a DB
├── infra/
│   ├── docker-compose.yml       Postgres, Redis, Mailpit for Docker Desktop (development)
│   ├── docker-compose.prod.yml  production stack: caddy, web, api, migrate, postgres, redis, backup
│   └── Caddyfile                HTTPS + routing for production
├── scripts/cloud-services.sh    same services natively (no Docker)
├── docs/PLAN.md                 product plan (Roman Urdu)
├── docs/SPEC.md                 v1 contract: API, data model, flows
├── docs/DEPLOY.md               production deploy guide
├── .env.example                 development settings (safe defaults)
├── .env.production.example      production settings template (no secrets)
├── .claude/skills/              local-up · design-system · axum-conventions · security-checklist · impeccable
└── .github/workflows/ci.yml     web + API checks on every push / PR, Docker image builds on main
```

## Common commands

| Task | Command |
|---|---|
| Web + API dev servers | `pnpm dev` (`pnpm dev:web`, `pnpm dev:api` separately) |
| Start / stop / wipe local services | `pnpm infra:up` · `pnpm infra:down` · `pnpm infra:reset` |
| Web checks | `pnpm lint` · `pnpm typecheck` · `pnpm build:web` |
| API checks | `cd apps/api && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace` |
| Refresh sqlx offline data | `cd apps/api && cargo sqlx prepare --workspace` (needs a running DB) |
| UI design check | `cd apps/web && ../../.claude/skills/impeccable/scripts/impeccable detect --changed` |
| Build the production images | `docker build -t collabseal-api apps/api` · `docker build -f apps/web/Dockerfile --build-arg NEXT_PUBLIC_SITE_URL=https://example.com -t collabseal-web .` |

## Secrets

`.env.example` contains only safe development defaults. Real keys go in two places only:
- your local `.env`, which is gitignored
- the production `.env.production` on the server (gitignored, `chmod 600`; template: `.env.production.example`) or a secret manager

This covers the Instagram app secret, the payment gateway keys and the token-encryption key. Development and tests use mock Instagram and payment providers, so you need no real keys to work on the app.

## Credits

`.claude/skills/impeccable` is [Impeccable](https://impeccable.style) by Paul Bakaus (Apache-2.0); see its `LICENSE` and `NOTICE.md`.
