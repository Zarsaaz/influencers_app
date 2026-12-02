import fs from "node:fs";
import { expect, request as playwrightRequest, test as setup } from "@playwright/test";
import { apiWith } from "./support/api";
import { newContext, signInViaForm } from "./support/auth";
import { AUTH_DIR, authFile, BASE_URL, DEMO, MAILPIT_URL, type CachedAccount } from "./support/env";

/**
 * Runs before the specs (project dependency): checks the stack, warms the dev server's routes, and
 * signs in the seeded demo accounts the specs share.
 */

setup("the stack is up: website, API with dev tools, Mailpit", async ({ request }) => {
  const options = await request.get("/api/v1/options");
  expect(options.status(), `GET ${BASE_URL}/api/v1/options (website + API through the /api rewrite)`).toBe(200);

  // 400 (missing OAuth state) proves the dev-only mock pages are served; 404 means APP_ENV is not
  // development or INSTAGRAM_PROVIDER is not mock, and the creator flows cannot run.
  const devPage = await request.get("/api/v1/dev/instagram/authorize");
  expect(devPage.status(), "dev tools (APP_ENV=development, INSTAGRAM_PROVIDER=mock)").toBe(400);

  // Writes must come from the API's APP_BASE_URL (CSRF origin check). Signing out without a session
  // is a harmless write: 204 when the origin matches, 403 `bad_origin` when it doesn't.
  const signout = await request.post("/api/v1/auth/signout", { headers: { Origin: BASE_URL } });
  expect(signout.status(), `E2E_BASE_URL (${BASE_URL}) must equal the API's APP_BASE_URL`).toBe(204);

  const mailpit = await request.get(`${MAILPIT_URL}/api/v1/info`);
  expect(mailpit.ok(), `Mailpit API at ${MAILPIT_URL} (set E2E_MAILPIT_URL)`).toBe(true);
});

/**
 * `next dev` compiles a route on its first request, which can take longer than a navigation
 * timeout. Requesting each route once here moves that cost out of the specs. A dummy session
 * cookie gets past the proxy's cookie gate, so protected routes compile too (their layouts then
 * redirect, which is fine). Against `next start` this takes a second.
 */
const WARM_ROUTES = [
  "/",
  "/signin",
  "/signup",
  "/verify-email",
  "/privacy",
  "/terms",
  "/data-deletion",
  "/c/warm.up",
  "/settings",
  "/brand",
  "/brand/billing",
  "/brand/discover",
  "/brand/creators/warm.up",
  "/brand/offers/new",
  "/brand/deals",
  "/brand/deals/00000000-0000-7000-8000-000000000000",
  "/brand/campaigns",
  "/brand/campaigns/new",
  "/brand/campaigns/00000000-0000-7000-8000-000000000000",
  "/brand/campaigns/00000000-0000-7000-8000-000000000000/offer",
  "/creator",
  "/creator/onboarding",
  "/creator/offers",
  "/creator/deals/00000000-0000-7000-8000-000000000000",
  "/creator/campaigns/00000000-0000-7000-8000-000000000000",
  "/admin",
  "/admin/users",
  "/admin/users/00000000-0000-7000-8000-000000000000",
  "/owner/signin",
  "/owner",
  "/owner/traffic",
  "/owner/logs",
];

setup("warm up the website's routes", async () => {
  setup.setTimeout(15 * 60_000);
  const context = await playwrightRequest.newContext({
    baseURL: BASE_URL,
    extraHTTPHeaders: { Cookie: "dp_session=e2e-warm-up; dp_owner=e2e-warm-up" },
  });
  try {
    for (const route of WARM_ROUTES) {
      // Best effort: a slow or failing route shows up in the spec that uses it, with its own error.
      await context.get(route, { maxRedirects: 0, timeout: 180_000 }).catch(() => undefined);
    }
  } finally {
    await context.dispose();
  }
});

/** A cached session is reused while the API still accepts it for the same, active account. */
async function cachedSessionWorks(account: CachedAccount): Promise<boolean> {
  const file = authFile(account);
  if (!fs.existsSync(file)) return false;
  const context = await playwrightRequest.newContext({ baseURL: BASE_URL, storageState: file });
  try {
    const response = await context.get("/api/v1/me");
    if (response.status() !== 200) return false;
    const me = (await response.json()) as { user: { email: string | null; status: string } };
    return me.user.email === DEMO[account].email && me.user.status === "active";
  } finally {
    await context.dispose();
  }
}

for (const account of ["brand1", "brand2", "admin"] as const) {
  setup(`signed-in session: ${account}`, async ({ browser }) => {
    if (await cachedSessionWorks(account)) return;
    fs.mkdirSync(AUTH_DIR, { recursive: true });
    const context = await newContext(browser);
    try {
      const page = await context.newPage();
      await signInViaForm(page, DEMO[account]);
      const home = DEMO[account].role === "admin" ? "/admin" : "/brand";
      await page.waitForURL((url) => url.pathname === home);
      const me = await apiWith(page.request).me();
      expect(me.user.email).toBe(DEMO[account].email);
      await context.storageState({ path: authFile(account) });
    } finally {
      await context.close();
    }
  });
}
