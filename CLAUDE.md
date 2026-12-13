# CLAUDE.md

Monorepo for **CollabSeal**, a Pakistani micro-creator ↔ brand deals platform. The product plan is in `docs/PLAN.md` (Roman Urdu). The owner prefers replies in Roman Urdu.

## Structure

- `apps/web`: Next.js 16 App Router, TS strict, Tailwind v4, `motion/react`.
  - `src/app` holds routes only. Shared primitives are in `src/components/{ui,layout}`; feature code is in `src/features/<feature>`.
  - Strings are in `src/i18n/copy.ts`: English is the default, Roman Urdu the alternative.
  - Design tokens are in `src/app/globals.css`.
- `apps/api`: Cargo workspace.
  - `crates/server`: Axum binary + lib
  - `crates/domain`: pure rules
  - `crates/integrations`: Mailer, Instagram and payment traits with mocks
  - `migrations/`, plus `.sqlx/` offline data
- `infra/docker-compose.yml`: Postgres, Redis and Mailpit for Docker Desktop.
- `scripts/cloud-services.sh`: the same services natively, for cloud sessions without Docker.

## Rules

- **UI work:** follow `.claude/skills/design-system` and the vendored `.claude/skills/impeccable`. The style is solid: no gradients or kickers, lucide icons only. Check `/design` and screenshot both themes, both languages, desktop and phone.
- **Backend work:** follow `.claude/skills/axum-conventions` and `.claude/skills/security-checklist`.
- **API calls:** the browser calls only same-origin `/api/*`, which Next.js rewrites to the API.
- **Money:** always integer paisa (`i64`), never floats.
- **Secrets:** never committed. Instagram and payments have `Mock` implementations, and `*_PROVIDER=mock` is the default.

## Checks (run before finishing)

```bash
pnpm lint && pnpm typecheck && pnpm build:web
cd apps/api && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace
```

`cargo test` needs Postgres and Redis running: use `pnpm infra:up`, or `./scripts/cloud-services.sh` in cloud sessions.
