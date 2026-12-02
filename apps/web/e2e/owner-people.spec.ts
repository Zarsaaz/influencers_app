import { expect, test } from "./support/test";
import { newContext, newCreator, signInViaForm, verifyEmailFromMailpit } from "./support/auth";
import { BASE_URL, OWNER } from "./support/env";
import { uniqueEmail, uniquePassword, uniqueTag } from "./support/ids";
import { newestMessageTo } from "./support/mailpit";

/**
 * The owner console's Admins and People tabs (C11). Owner sign-in is limited to 5 attempts per
 * 15 minutes per IP (every local request comes from 127.0.0.1), so the owner signs in exactly once.
 */
test("the owner manages an admin and emails a creator, with a saved record", async ({ page, browser, request }) => {
  // A creator with a verified email, so the owner's message can be emailed.
  const creatorContext = await newContext(browser);
  const creatorPage = await creatorContext.newPage();
  const creator = await newCreator(creatorPage, "ownmsg");
  const creatorEmail = uniqueEmail("ownmsg");
  const added = await creatorPage.request.post("/api/v1/me/email", {
    data: { email: creatorEmail },
    headers: { Origin: BASE_URL },
  });
  expect(added.status(), await added.text()).toBe(202);
  await verifyEmailFromMailpit(creatorPage, request, creatorEmail);

  // The owner signs in once.
  await page.goto("/owner/signin");
  await page.getByLabel("Email", { exact: true }).fill(OWNER.email);
  await page.getByLabel("Password", { exact: true }).fill(OWNER.password);
  await page.getByRole("button", { name: "Sign in", exact: true }).click();
  await page.waitForURL((url) => url.pathname === "/owner");
  const sections = page.getByRole("navigation", { name: "Console sections" });

  // Admins: create one.
  await sections.getByRole("link", { name: "Admins" }).click();
  await page.waitForURL((url) => url.pathname === "/owner/admins");
  await expect(page.getByRole("heading", { level: 1, name: "Admins" })).toBeVisible();
  const adminEmail = uniqueEmail("ownadmin");
  const adminPassword = uniquePassword();
  await page.getByRole("button", { name: "Create admin" }).first().click();
  const createDialog = page.getByRole("dialog");
  await createDialog.getByLabel("Email", { exact: true }).fill(adminEmail);
  await createDialog.getByLabel("Password", { exact: true }).fill(adminPassword);
  await createDialog.getByRole("button", { name: "Create admin" }).click();
  const created = page.getByRole("dialog");
  await expect(created.getByRole("heading", { name: "Admin created" })).toBeVisible();
  await expect(created.getByText(adminPassword)).toBeVisible();
  await created.getByRole("button", { name: "Done" }).click();
  const row = page.getByRole("row").filter({ hasText: adminEmail });
  await expect(row).toBeVisible();

  // The new admin signs in and moderates.
  const adminContext = await newContext(browser);
  const adminPage = await adminContext.newPage();
  await signInViaForm(adminPage, { email: adminEmail, password: adminPassword });
  await adminPage.waitForURL((url) => url.pathname.startsWith("/admin"));
  expect((await adminPage.request.get("/api/v1/admin/stats")).status()).toBe(200);

  // The owner removes them: their session ends at once and they can't sign in again.
  await row.getByRole("button", { name: /^Remove/ }).click();
  const removeDialog = page.getByRole("dialog");
  await removeDialog.getByLabel("Type DELETE to confirm").fill("DELETE");
  await removeDialog.getByRole("button", { name: "Remove admin" }).click();
  await expect(page.getByRole("status").filter({ hasText: `${adminEmail} is removed.` })).toBeVisible();
  await expect(page.getByRole("row").filter({ hasText: adminEmail })).toHaveCount(0);
  expect((await adminPage.request.get("/api/v1/me")).status()).toBe(401);
  const again = await adminPage.request.post("/api/v1/auth/signin", {
    data: { email: adminEmail, password: adminPassword },
    headers: { Origin: BASE_URL },
  });
  expect(again.status()).toBe(401);
  await adminContext.close();

  // People: find the creator and open their page.
  await sections.getByRole("link", { name: "People" }).click();
  await page.waitForURL((url) => url.pathname === "/owner/people");
  await page.getByRole("searchbox", { name: "Search people" }).fill(creator.username);
  await page.getByRole("searchbox", { name: "Search people" }).press("Enter");
  await page.getByRole("link", { name: creator.displayName }).click();
  await page.waitForURL((url) => url.pathname.startsWith("/owner/people/"));
  await expect(page.getByRole("heading", { level: 1, name: creator.displayName })).toBeVisible();
  await expect(page.getByText("Email: verified")).toBeVisible();

  // Send a warning by email.
  const subject = `Please reply faster ${uniqueTag("warn")}`;
  await page.getByRole("button", { name: "Send email" }).click();
  const messageDialog = page.getByRole("dialog");
  await expect(messageDialog.getByText(`Emailed to ${creatorEmail}`)).toBeVisible();
  await messageDialog.getByRole("radio", { name: "Warning", exact: true }).click();
  await messageDialog.getByLabel("Subject", { exact: true }).fill(subject);
  await messageDialog.getByLabel("Message", { exact: true }).fill("Hi,\n\nTwo brands waited days for your replies.\nPlease answer within a day.");
  await messageDialog.getByRole("button", { name: "Send", exact: true }).click();
  await expect(page.getByRole("status").filter({ hasText: `Sent to ${creatorEmail} and saved.` })).toBeVisible();

  // It lands in Mailpit, framed and escaped.
  const mail = await newestMessageTo(request, creatorEmail, { subject: new RegExp(subject) });
  expect(mail.Text).toContain("Two brands waited days for your replies.");
  expect(mail.Text).toContain("This is a warning about your account.");

  // Saved on the page: Messages and the Activity timeline.
  await page.getByRole("button", { name: /^Messages/ }).click();
  const saved = page.getByRole("listitem").filter({ hasText: subject });
  await expect(saved).toBeVisible();
  await expect(saved.getByText(`Emailed to ${creatorEmail}`)).toBeVisible();
  await page.getByRole("button", { name: /^Activity/ }).click();
  await expect(page.getByText(`The owner sent a warning: "${subject}" (emailed and shown in the app)`)).toBeVisible();

  await creatorContext.close();
});
