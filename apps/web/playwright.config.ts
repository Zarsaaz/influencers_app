import { defineConfig, devices } from "@playwright/test";
import { BASE_URL } from "./e2e/support/env";

/**
 * End-to-end suite (SPEC §15). It runs against a stack that is already up (website, API with
 * `APP_ENV=development` and mock providers, Postgres, Redis, Mailpit) and seeded with
 * `server seed-demo`; it starts nothing itself. See README "End-to-end tests".
 *
 *   E2E_BASE_URL     the website (default http://localhost:3000)
 *   E2E_MAILPIT_URL  the Mailpit inbox/API (default http://localhost:8025)
 */
const CI = Boolean(process.env.CI);

export default defineConfig({
  testDir: "./e2e",
  outputDir: "./test-results",
  // One worker, in order: the specs share one database, one Redis and per-IP rate limits.
  fullyParallel: false,
  workers: 1,
  forbidOnly: CI,
  retries: CI ? 1 : 0,
  timeout: 180_000,
  expect: { timeout: 15_000 },
  reporter: CI
    ? [["list"], ["html", { open: "never", outputFolder: "playwright-report" }], ["github"]]
    : [["list"], ["html", { open: "never", outputFolder: "playwright-report" }]],
  use: {
    ...devices["Desktop Chrome"],
    baseURL: BASE_URL,
    headless: true,
    locale: "en-US",
    timezoneId: "Asia/Karachi",
    // `next dev` compiles on demand; 30 s covers a cold route (the setup project warms most of them).
    navigationTimeout: 30_000,
    actionTimeout: 15_000,
    trace: "retain-on-failure",
    screenshot: "only-on-failure",
    video: "off",
    contextOptions: { reducedMotion: "reduce" },
  },
  projects: [
    { name: "setup", testMatch: /.*\.setup\.ts/ },
    { name: "chromium", testMatch: /.*\.spec\.ts/, dependencies: ["setup"] },
  ],
});
