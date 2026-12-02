import path from "node:path";

/**
 * Where the suite runs. Nothing here is specific to one machine: every address comes from the
 * environment, with the README defaults (web on 3000, Mailpit inbox on 8025) as the fallback.
 */
const trim = (url: string) => url.replace(/\/+$/, "");

/** The website (Next.js). The browser and the API helper both go through it (`/api/*` is rewritten). */
export const BASE_URL = trim(process.env.E2E_BASE_URL ?? "http://localhost:3000");

/** The Mailpit web UI / API that catches the API's emails in development. */
export const MAILPIT_URL = trim(process.env.E2E_MAILPIT_URL ?? "http://localhost:8025");

/**
 * Cached sign-in state of the seeded demo accounts (gitignored). Sign-in is rate limited per IP and,
 * locally, every request reaches the API from 127.0.0.1, so the setup project signs each account in
 * once and later runs reuse the session while the API still accepts it.
 */
export const AUTH_DIR = path.resolve(__dirname, "..", ".auth");

export type DemoAccount = { email: string; password: string; role: "brand" | "admin" };

/**
 * Seeded by `server seed-demo` (development databases only; README "Demo data and logins").
 * Overridable for a stack seeded with other values.
 */
export const DEMO = {
  /** "Noor Threads": verified, holds a Brand Pass (the suite renews it when it has run out). */
  brand1: {
    email: process.env.E2E_BRAND1_EMAIL ?? "brand1@demo.pk",
    password: process.env.E2E_DEMO_PASSWORD ?? "DealPakki-demo-1",
    role: "brand",
  },
  /** "Masala Box": verified, a few Sparks (the suite tops it up when it runs dry). */
  brand2: {
    email: process.env.E2E_BRAND2_EMAIL ?? "brand2@demo.pk",
    password: process.env.E2E_DEMO_PASSWORD ?? "DealPakki-demo-1",
    role: "brand",
  },
  /** "Byte Bazaar": only used to sign in through the form (security spec); never buys anything. */
  brand3: {
    email: process.env.E2E_BRAND3_EMAIL ?? "brand3@demo.pk",
    password: process.env.E2E_DEMO_PASSWORD ?? "DealPakki-demo-1",
    role: "brand",
  },
  admin: {
    email: process.env.E2E_ADMIN_EMAIL ?? "admin@demo.pk",
    password: process.env.E2E_ADMIN_PASSWORD ?? "DealPakki-admin-1",
    role: "admin",
  },
} satisfies Record<string, DemoAccount>;

/** The platform owner console login (the dev-only hashes in `.env.example`). */
export const OWNER = {
  email: process.env.E2E_OWNER_EMAIL ?? "owner@demo.pk",
  password: process.env.E2E_OWNER_PASSWORD ?? "DealPakki-owner-1",
};

/** A seeded, onboarded creator that brands can find in Discover. */
export const SEEDED_CREATOR = {
  username: process.env.E2E_SEEDED_CREATOR ?? "ayesha.threads",
  displayName: process.env.E2E_SEEDED_CREATOR_NAME ?? "Ayesha Tariq",
};

export type CachedAccount = "brand1" | "brand2" | "admin";

export function authFile(account: CachedAccount): string {
  return path.join(AUTH_DIR, `${account}.json`);
}
