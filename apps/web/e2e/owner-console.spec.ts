import { expect, test } from "./support/test";
import { newContext } from "./support/auth";
import { OWNER } from "./support/env";

const LOAD_FAILED = "We couldn't load this.";

/**
 * The platform owner console (SPEC §17). Owner sign-in is limited to 5 attempts per 15 minutes per
 * IP (and every local request comes from 127.0.0.1), so the test signs in exactly once.
 */
test("the owner signs in, reads overview, traffic and logs, and signs out", async ({ page }) => {
  await page.goto("/owner/signin");
  await expect(page.getByRole("heading", { name: "Owner console" })).toBeVisible();
  await page.getByLabel("Email", { exact: true }).fill(OWNER.email);
  await page.getByLabel("Password", { exact: true }).fill(OWNER.password);
  await page.getByRole("button", { name: "Sign in", exact: true }).click();
  await page.waitForURL((url) => url.pathname === "/owner");

  await expect(page.getByRole("heading", { level: 1, name: "Overview" })).toBeVisible();
  await expect(page.getByText("API health").first()).toBeVisible();
  await expect(page.getByText(LOAD_FAILED)).toHaveCount(0);

  const sections = page.getByRole("navigation", { name: "Console sections" });
  await sections.getByRole("link", { name: "Traffic" }).click();
  await page.waitForURL((url) => url.pathname === "/owner/traffic");
  await expect(page.getByRole("heading", { level: 1, name: "Traffic" })).toBeVisible();
  await expect(page.getByRole("heading", { name: "Page views and visitors" })).toBeVisible();
  await expect(page.getByText(LOAD_FAILED)).toHaveCount(0);

  await sections.getByRole("link", { name: "Logs" }).click();
  await page.waitForURL((url) => url.pathname === "/owner/logs");
  await expect(page.getByRole("heading", { level: 1, name: "Logs" })).toBeVisible();
  await expect(page.getByRole("searchbox", { name: "Search logs" })).toBeVisible();
  await expect(page.getByText("No log lines match.").or(page.getByRole("listitem").getByRole("button").first())).toBeVisible();
  await expect(page.getByText(LOAD_FAILED)).toHaveCount(0);

  await page.getByRole("button", { name: "Sign out" }).click();
  await page.waitForURL((url) => url.pathname === "/owner/signin");
  // The owner session is gone: the console sends us back to its sign-in page.
  await page.goto("/owner");
  await page.waitForURL((url) => url.pathname === "/owner/signin");
});

test("a brand session cannot open the owner console, and the page-view beacon stays off", async ({ browser }) => {
  const context = await newContext(browser, "brand1");
  const beacons: string[] = [];
  let pageRequests = 0;
  context.on("request", (request) => {
    const { pathname } = new URL(request.url());
    if (pathname === "/api/v1/t") beacons.push(request.url());
    if (request.resourceType() === "document" || request.resourceType() === "fetch") pageRequests += 1;
  });

  try {
    const page = await context.newPage();
    // Playwright sets navigator.webdriver, which the beacon checks before sending anything.
    await page.goto("/");
    expect(await page.evaluate(() => navigator.webdriver)).toBe(true);
    await page.goto("/brand");
    await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
    // A client-side navigation: the beacon would fire once per navigation.
    await page.getByRole("link", { name: "Discover", exact: true }).filter({ visible: true }).first().click();
    await page.waitForURL((url) => url.pathname === "/brand/discover");

    await page.goto("/owner");
    await page.waitForURL((url) => url.pathname === "/owner/signin");
    await expect(page.getByRole("heading", { name: "Owner console" })).toBeVisible();

    // The listener saw the traffic (pages and API calls), but not one beacon.
    expect(pageRequests).toBeGreaterThan(3);
    expect(beacons).toEqual([]);
  } finally {
    await context.close();
  }
});
