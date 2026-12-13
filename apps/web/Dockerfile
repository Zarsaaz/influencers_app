# syntax=docker/dockerfile:1
#
# CollabSeal website (Next.js, `output: "standalone"`) production image.
#
# The build context is the repository root (it needs the pnpm workspace files):
#   docker build -f apps/web/Dockerfile \
#     --build-arg NEXT_PUBLIC_SITE_URL=https://collabseal.com -t collabseal-web .
#
# Build args (baked in at build time):
#   NEXT_PUBLIC_SITE_URL  public https URL of the site (canonical links, Open Graph). Required.
#   NEXT_PUBLIC_SUPPORT_EMAIL  contact address on the legal and billing pages
#                         (default support@collabseal.com).
#   API_INTERNAL_URL      where the Next.js /api/* rewrite points (default http://api:8080).
#                         In production Caddy sends /api/* to the API directly, so this
#                         is only a fallback.
# Runtime env:
#   API_INTERNAL_URL      where server components call the API (default http://api:8080)

ARG NODE_VERSION=22

# ---- base: Node + pnpm via corepack ----
FROM node:${NODE_VERSION}-bookworm-slim AS base
ENV PNPM_HOME=/pnpm \
    PATH=/pnpm:$PATH \
    COREPACK_ENABLE_DOWNLOAD_PROMPT=0 \
    NEXT_TELEMETRY_DISABLED=1
RUN corepack enable && corepack prepare pnpm@10.28.0 --activate
WORKDIR /repo

# ---- deps: install from the lockfile only (cached until a manifest changes) ----
FROM base AS deps
COPY package.json pnpm-lock.yaml pnpm-workspace.yaml ./
COPY apps/web/package.json apps/web/package.json
RUN --mount=type=cache,id=dealpakki-pnpm-store,target=/pnpm/store \
    pnpm install --frozen-lockfile --filter web --store-dir /pnpm/store

# ---- builder: next build -> .next/standalone ----
FROM deps AS builder
ARG NEXT_PUBLIC_SITE_URL
ARG NEXT_PUBLIC_SUPPORT_EMAIL=support@collabseal.com
ARG API_INTERNAL_URL=http://api:8080
ENV NODE_ENV=production \
    NEXT_PUBLIC_SITE_URL=${NEXT_PUBLIC_SITE_URL} \
    NEXT_PUBLIC_SUPPORT_EMAIL=${NEXT_PUBLIC_SUPPORT_EMAIL} \
    API_INTERNAL_URL=${API_INTERNAL_URL}
RUN test -n "$NEXT_PUBLIC_SITE_URL" \
    || { echo "error: pass --build-arg NEXT_PUBLIC_SITE_URL=https://<your domain>" >&2; exit 1; }
COPY apps/web apps/web
RUN pnpm --filter web build \
    && mkdir -p apps/web/public

# ---- runtime: only the traced server files, non-root ----
FROM node:${NODE_VERSION}-bookworm-slim AS runtime
ARG NEXT_PUBLIC_SITE_URL
ENV NODE_ENV=production \
    NEXT_TELEMETRY_DISABLED=1 \
    NEXT_PUBLIC_SITE_URL=${NEXT_PUBLIC_SITE_URL} \
    API_INTERNAL_URL=http://api:8080 \
    PORT=3000 \
    HOSTNAME=0.0.0.0
WORKDIR /app
# In a pnpm workspace the standalone output mirrors the repo: apps/web/server.js plus a
# root node_modules. Static assets and public/ are not part of it and are copied next to it.
COPY --from=builder --chown=node:node /repo/apps/web/.next/standalone ./
COPY --from=builder --chown=node:node /repo/apps/web/.next/static ./apps/web/.next/static
COPY --from=builder --chown=node:node /repo/apps/web/public ./apps/web/public

LABEL org.opencontainers.image.title="collabseal-web" \
      org.opencontainers.image.description="CollabSeal website (Next.js standalone)"

# The official image's unprivileged `node` user (uid 1000).
USER node
EXPOSE 3000
HEALTHCHECK --interval=30s --timeout=5s --start-period=20s --retries=3 \
    CMD ["node", "-e", "fetch('http://127.0.0.1:3000/').then(r => process.exit(r.ok ? 0 : 1), () => process.exit(1))"]
CMD ["node", "apps/web/server.js"]
