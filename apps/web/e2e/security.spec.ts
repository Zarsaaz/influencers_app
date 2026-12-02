import { expect, test } from "./support/test";
import { signInViaForm } from "./support/auth";
import { BASE_URL, DEMO } from "./support/env";

test("sign-in ignores a next= that only becomes off-site after normalizing", async ({ page }) => {
  // "/.//evil.com" resolves to "//evil.com", a protocol-relative URL to another host.
  await signInViaForm(page, DEMO.brand3, { next: "/.//evil.com" });
  await page.waitForURL((url) => url.pathname === "/brand");
  expect(new URL(page.url()).origin).toBe(new URL(BASE_URL).origin);
  await expect(page.getByRole("heading", { level: 1 })).toBeVisible();

  // Already signed in, the sign-in page redirects on the server: same rule.
  await page.goto("/signin?next=/.//evil.com");
  await page.waitForURL((url) => url.pathname === "/brand");
  expect(new URL(page.url()).origin).toBe(new URL(BASE_URL).origin);
});

test("pages carry a nonce-based Content-Security-Policy", async ({ request }) => {
  const response = await request.get("/");
  expect(response.status()).toBe(200);
  const csp = response.headers()["content-security-policy"];
  expect(csp, "content-security-policy header").toBeTruthy();

  const nonce = csp?.match(/'nonce-([A-Za-z0-9+/=]+)'/)?.[1];
  expect(nonce, `a nonce in: ${csp}`).toBeTruthy();
  expect(csp).toContain("'strict-dynamic'");
  expect(csp).toContain("frame-ancestors 'none'");
  expect(csp).toContain("object-src 'none'");

  // Next stamps the same per-request nonce on its own scripts.
  const html = await response.text();
  expect(html).toContain(`nonce="${nonce}"`);

  // A fresh nonce on every response.
  const again = (await request.get("/")).headers()["content-security-policy"];
  expect(again?.match(/'nonce-([A-Za-z0-9+/=]+)'/)?.[1]).not.toBe(nonce);
});
