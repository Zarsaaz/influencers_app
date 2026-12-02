import fs from "node:fs";
import { type Cookie, type Page } from "@playwright/test";
import { expect, test } from "./support/test";
import { newContext, newCreator } from "./support/auth";
import { authFile } from "./support/env";

/** The desktop sidebar's main navigation. */
function sidebarNav(page: Page) {
  return page.getByRole("complementary", { name: "Sidebar" }).getByRole("navigation", { name: "Main" });
}

const ADMIN_AREAS: { name: string; path: string; heading: string }[] = [
  { name: "Overview", path: "/admin", heading: "Overview" },
  { name: "Users", path: "/admin/users", heading: "Users" },
  { name: "Verification", path: "/admin/verification", heading: "Verification" },
  { name: "Reports", path: "/admin/reports", heading: "Reports" },
  { name: "Disputes", path: "/admin/disputes", heading: "Disputes" },
  { name: "Deals", path: "/admin/deals", heading: "Deals" },
  { name: "Orders", path: "/admin/orders", heading: "Orders" },
  { name: "Audit", path: "/admin/audit", heading: "Audit log" },
];

/**
 * The admin sidebar lists the admin areas (not another role's), each tab opens its own page and is
 * the one marked current; the old Brands path lands on Verification.
 */
test("every admin area has its own tab and page", async ({ browser }) => {
  const context = await newContext(browser, "admin");
  const page = await context.newPage();
  try {
    await page.goto("/admin/audit");
    const nav = sidebarNav(page);
    await expect(nav.getByRole("link")).toHaveCount(ADMIN_AREAS.length);

    for (const area of ADMIN_AREAS) {
      // A queue count can follow the name ("Reports, 2 waiting"), so match the start.
      const link = nav.getByRole("link", { name: new RegExp(`^${area.name}\\b`) });
      await link.click();
      await page.waitForURL((url) => url.pathname === area.path);
      await expect(page.getByRole("heading", { level: 1, name: area.heading })).toBeVisible();
      await expect(link).toHaveAttribute("aria-current", "page");
      await expect(nav.locator('[aria-current="page"]')).toHaveCount(1);
    }

    await page.goto("/admin/brands?badge=verified");
    await page.waitForURL((url) => url.pathname === "/admin/verification" && url.searchParams.get("badge") === "verified");
  } finally {
    await context.close();
  }
});

/**
 * The owner's bug: a tab kept the previous account's sidebar after another tab of the same browser
 * signed in as someone else, and every tab of it bounced to the new account's home. The shell now
 * notices the switch and reloads for the account that is really signed in.
 */
test("an open tab follows the account another tab signs in as", async ({ browser }) => {
  const context = await newContext(browser);
  const creatorTab = await context.newPage();
  try {
    await newCreator(creatorTab, "shell");
    await expect(sidebarNav(creatorTab).getByRole("link", { name: "Offers" })).toBeVisible();

    // Another tab of this browser signs in as the admin: the shared cookie jar now holds the admin
    // session (the cached one, so the suite doesn't spend a sign-in on it).
    const admin = JSON.parse(fs.readFileSync(authFile("admin"), "utf8")) as { cookies: Cookie[] };
    await context.addCookies(admin.cookies);

    // The creator tab still shows the creator shell; one click in it lands on the admin's own shell.
    await sidebarNav(creatorTab).getByRole("link", { name: "Offers" }).click();
    await creatorTab.waitForURL((url) => url.pathname === "/admin");
    await expect(sidebarNav(creatorTab).getByRole("link", { name: /^Disputes\b/ })).toBeVisible();
    await expect(sidebarNav(creatorTab).getByRole("link", { name: "Offers" })).toHaveCount(0);
  } finally {
    await context.close();
  }
});
