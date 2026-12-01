# CLAUDE.md

Monorepo for a Pakistani micro-creator ↔ brand deals platform (working name **DealPakki**). The product plan is in `docs/PLAN.md` (Roman Urdu). The owner prefers replies in Roman Urdu.

## Structure

- `apps/web`: Next.js 16 App Router, TS strict, Tailwind v4, `motion/react`. Copy lives in `src/lib/copy.ts` (`en` + `ur`). Design tokens live in `src/app/globals.css`.
- `backend/`: Cargo workspace with three crates:
  - `api`: Axum binary
  - `domain`: pure rules
  - `integrations`: Mailer, Instagram and payment traits with mocks

  Migrations are in `backend/migrations`.
- `infra/docker-compose.yml`: Postgres, Redis and Mailpit for local Docker Desktop.
- `scripts/cloud-services.sh`: the same services natively, for cloud sessions without Docker.

## Rules

- **UI work:** follow `.claude/skills/design-system`. Check `/design` and screenshot both themes, both languages, desktop and phone.
- **Backend endpoints:** follow `.claude/skills/axum-conventions` and `.claude/skills/security-checklist`.
- **API calls:** the browser calls only same-origin `/api/*`, which Next.js rewrites to the API.
- **Money:** always integer paisa (`i64`), never floats.
- **Secrets:** never committed. External providers (Instagram, payments) have `Mock` implementations, and the `*_PROVIDER=mock` setting is the default.
- **Before finishing:** run the full checks below.

## Checks

```bash
pnpm lint && pnpm typecheck && pnpm build:web
cd backend && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace
```

`cargo test` needs Postgres and Redis running: use `pnpm infra:up`, or `./scripts/cloud-services.sh` in cloud sessions.
