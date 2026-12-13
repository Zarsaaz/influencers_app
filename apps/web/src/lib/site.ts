/**
 * Brand config. Change the name here and it changes everywhere.
 */
export const site = {
  name: "CollabSeal",
  wordmark: { first: "collab", second: "seal" },
  description:
    "Pakistan's marketplace for micro-creators (2k–50k followers) and the brands that need them. Verified stats, clear offers, on-time pay.",
  url: process.env.NEXT_PUBLIC_SITE_URL ?? "http://localhost:3000",
  /** Where people write for help, privacy requests and data deletion (build time). */
  supportEmail: process.env.NEXT_PUBLIC_SUPPORT_EMAIL || "support@collabseal.com",
} as const;

export type Lang = "ur" | "en";
export type Theme = "dark" | "light";

/** App sidebar state per viewer (`collapsed` | `expanded`), read by the app layout for the first paint. */
export const SIDEBAR_COOKIE = "sidebar";
