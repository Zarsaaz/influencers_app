import { type Page } from "@playwright/test";
import { expect, test } from "./support/test";
import { newContext, signInViaForm, signUpBrand } from "./support/auth";

/** Opens the admin user page of `email` through the Users search. */
async function openUserFromSearch(admin: Page, email: string, name: string): Promise<void> {
  await admin.goto("/admin/users");
  await admin.getByRole("searchbox", { name: "Search users" }).fill(email);
  const link = admin.getByRole("link", { name, exact: true });
  await expect(link).toBeVisible();
  await link.click();
  await admin.waitForURL(/\/admin\/users\/[0-9a-f-]{36}$/);
  await expect(admin.getByRole("heading", { level: 1, name })).toBeVisible();
}

const SUSPENDED = "This account is suspended. Write to support if you think it's a mistake.";

/**
 * SPEC §15 e2e 4: an admin suspends a user. The throwaway brand has two open sessions; each one is
 * cut off on its next request with the "suspended" notice: a page load (server-side `/me`) and an
 * API call from a page that is already open (the client's global error handler). Signing in again
 * is refused. The admin unsuspends it afterwards (cleanup).
 */
test("an admin suspends a brand, which is signed out and locked out", async ({ browser }) => {
  const brandContext = await newContext(browser);
  const otherDeviceContext = await newContext(browser);
  const adminContext = await newContext(browser, "admin");
  const brand = await brandContext.newPage();
  const otherDevice = await otherDeviceContext.newPage();
  const admin = await adminContext.newPage();
  let suspended = false;

  try {
    const throwaway = await signUpBrand(brand, "suspend");
    await expect(brand.getByRole("heading", { level: 1 })).toBeVisible();
    // The first session sits on Discover, ready to search; the second one signs in elsewhere.
    await brand.goto("/brand/discover");
    const search = brand.getByRole("searchbox", { name: "Search" });
    await expect(search).toBeVisible();
    await signInViaForm(otherDevice, throwaway);
    await otherDevice.waitForURL((url) => url.pathname === "/brand");

    // Admin: Users → search → the brand → Suspend, with a reason and the typed confirmation.
    await openUserFromSearch(admin, throwaway.email, throwaway.brandName);
    await admin.getByRole("button", { name: "Suspend", exact: true }).click();
    const dialog = admin.getByRole("dialog", { name: `Suspend ${throwaway.brandName}?` });
    await expect(dialog).toBeVisible();
    await dialog.getByLabel("Reason", { exact: true }).fill("E2E test: suspending a throwaway brand.");
    await dialog.getByLabel("Type SUSPEND to confirm").fill("SUSPEND");
    await dialog.getByRole("button", { name: "Suspend account" }).click();
    await expect(dialog).toBeHidden();
    suspended = true;
    await expect(admin.getByText("Signed out everywhere, can't sign in, hidden from discovery and public pages.")).toBeVisible();
    await expect(admin.getByRole("button", { name: "Unsuspend", exact: true })).toBeVisible();

    // A page load: the server-side /me check sends it to sign-in with the reason.
    await otherDevice.goto("/brand");
    await otherDevice.waitForURL((url) => url.pathname === "/signin" && url.searchParams.get("error") === "account_suspended");
    await expect(otherDevice.getByText(SUSPENDED)).toBeVisible();

    // An open page: its next API call (a search, unless a background refresh got there first)
    // answers 403 `account_suspended`, and the client sends it to sign-in with the same reason.
    if (new URL(brand.url()).pathname === "/brand/discover") await search.fill("ayesha").catch(() => undefined);
    await brand.waitForURL((url) => url.pathname === "/signin" && url.searchParams.get("error") === "account_suspended");
    await expect(brand.getByText(SUSPENDED)).toBeVisible();

    // Signing in again is refused with the suspended message.
    await signInViaForm(brand, throwaway);
    await expect(brand.getByText(SUSPENDED)).toBeVisible();
    expect(new URL(brand.url()).pathname).toBe("/signin");
  } finally {
    // Cleanup: unsuspend, so the throwaway account doesn't linger as a suspended user.
    if (suspended) {
      await admin.reload();
      await admin.getByRole("button", { name: "Unsuspend", exact: true }).click();
      const dialog = admin.getByRole("dialog");
      await dialog.getByRole("button", { name: "Unsuspend", exact: true }).click();
      await expect(dialog).toBeHidden();
      await expect(admin.getByRole("button", { name: "Suspend", exact: true })).toBeVisible();
    }
    await brandContext.close();
    await otherDeviceContext.close();
    await adminContext.close();
  }
});
