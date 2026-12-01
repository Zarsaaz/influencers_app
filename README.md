# DealPakki: micro-creators × brands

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

The first `pnpm dev:all` compiles the Rust API, which takes a few minutes. Later starts are fast.

Without Docker (Linux / cloud sessions), run `./scripts/cloud-services.sh` to start native Postgres, Redis and Mailpit instead of `pnpm infra:up`.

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
├── infra/docker-compose.yml     Postgres, Redis, Mailpit for Docker Desktop
├── scripts/cloud-services.sh    same services natively (no Docker)
├── docs/PLAN.md                 product plan (Roman Urdu)
├── docs/SPEC.md                 v1 contract: API, data model, flows
├── .claude/skills/              local-up · design-system · axum-conventions · security-checklist · impeccable
└── .github/workflows/ci.yml     web + API checks on every push / PR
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

## Secrets

`.env.example` contains only safe development defaults. Real keys go in two places only:
- your local `.env`, which is gitignored
- the production secret manager

This covers the Instagram app secret, the payment gateway keys and the token-encryption key. Development and tests use mock Instagram and payment providers, so you need no real keys to work on the app.

## Credits

`.claude/skills/impeccable` is [Impeccable](https://impeccable.style) by Paul Bakaus (Apache-2.0); see its `LICENSE` and `NOTICE.md`.
