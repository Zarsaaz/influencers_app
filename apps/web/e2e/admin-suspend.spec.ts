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

/**
 * SPEC §15 e2e 4: an admin suspends a user. The throwaway brand's open session is cut off at once
 * and it can no longer sign in. The admin unsuspends it afterwards (cleanup).
 */
test("an admin suspends a brand, which is signed out and locked out", async ({ browser }) => {
  const brandContext = await newContext(browser);
  const adminContext = await newContext(browser, "admin");
  const brand = await brandContext.newPage();
  const admin = await adminContext.newPage();
  let suspended = false;

  try {
    const throwaway = await signUpBrand(brand, "suspend");
    await expect(brand.getByRole("heading", { level: 1 })).toBeVisible();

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

    // The brand's existing session no longer works: the next page load lands on sign-in. (As built,
    // suspending revokes the sessions first, so this is a plain 401 and the page shows no
    // "suspended" notice yet; the reason appears once the brand tries to sign in, below.)
    await brand.goto("/brand");
    await brand.waitForURL((url) => url.pathname === "/signin");
    await expect(brand.getByRole("heading", { name: "Welcome back." })).toBeVisible();

    // Signing in again is refused with the suspended message.
    await signInViaForm(brand, throwaway);
    await expect(brand.getByText("This account is suspended. Write to support if you think it's a mistake.")).toBeVisible();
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
    await adminContext.close();
  }
});
