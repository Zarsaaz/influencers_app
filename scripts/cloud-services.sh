#!/usr/bin/env bash
# Starts Postgres, Redis and Mailpit natively (no Docker) — for Claude cloud
# sessions and any Linux box without Docker. Idempotent: safe to run repeatedly.
# Local machines with Docker Desktop should use `pnpm infra:up` instead.
set -euo pipefail

DB_USER=influencers
DB_PASS=influencers
DB_NAME=influencers

log() { printf '\033[1;35m[services]\033[0m %s\n' "$*"; }

# ---- Postgres ----
if command -v pg_ctlcluster >/dev/null 2>&1; then
  ver=$(pg_lsclusters -h | awk 'NR==1{print $1}')
  cluster=$(pg_lsclusters -h | awk 'NR==1{print $2}')
  if ! pg_lsclusters -h | awk 'NR==1{print $4}' | grep -q online; then
    log "starting postgres $ver/$cluster"
    pg_ctlcluster "$ver" "$cluster" start
  fi
  for _ in $(seq 1 30); do pg_isready -q -h localhost && break; sleep 0.5; done
  su postgres -c "psql -qtAc \"SELECT 1 FROM pg_roles WHERE rolname='$DB_USER'\"" | grep -q 1 \
    || su postgres -c "psql -qc \"CREATE ROLE $DB_USER LOGIN CREATEDB PASSWORD '$DB_PASS'\""
  su postgres -c "psql -qtAc \"SELECT 1 FROM pg_database WHERE datname='$DB_NAME'\"" | grep -q 1 \
    || su postgres -c "createdb -O $DB_USER $DB_NAME"
  log "postgres ready  -> postgres://$DB_USER:***@localhost:5432/$DB_NAME"
else
  log "postgres not installed — skipping"
fi

# ---- Redis ----
if command -v redis-server >/dev/null 2>&1; then
  if ! redis-cli ping >/dev/null 2>&1; then
    log "starting redis"
    redis-server --daemonize yes --appendonly no --save "" >/dev/null
  fi
  for _ in $(seq 1 30); do redis-cli ping >/dev/null 2>&1 && break; sleep 0.3; done
  log "redis ready     -> redis://localhost:6379"
else
  log "redis not installed — skipping"
fi

# ---- Mailpit ----
if command -v mailpit >/dev/null 2>&1; then
  if ! mailpit readyz >/dev/null 2>&1; then
    log "starting mailpit"
    MP_SMTP_AUTH_ACCEPT_ANY=1 MP_SMTP_AUTH_ALLOW_INSECURE=1 \
      nohup mailpit >/tmp/mailpit.log 2>&1 &
    for _ in $(seq 1 30); do mailpit readyz >/dev/null 2>&1 && break; sleep 0.3; done
  fi
  log "mailpit ready   -> smtp://localhost:1025  inbox http://localhost:8025"
else
  log "mailpit not installed — skipping"
fi
