/**
 * Brand config. "DealPakki" is a WORKING NAME — change it here and it changes everywhere.
 */
export const site = {
  name: "DealPakki",
  wordmark: { first: "deal", second: "pakki" },
  description:
    "Pakistan's marketplace for micro-creators (2k–50k followers) and the brands that need them. Verified stats, clear offers, on-time pay.",
  url: process.env.NEXT_PUBLIC_SITE_URL ?? "http://localhost:3000",
} as const;

export type Lang = "ur" | "en";
export type Theme = "dark" | "light";
