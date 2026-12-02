import { type Locator, type Page } from "@playwright/test";
import { expect, test } from "./support/test";
import { newContext, newCreator } from "./support/auth";
import { ensureSparks } from "./support/billing";
import { BASE_URL, DEMO } from "./support/env";
import { karachiDate, uniqueTag } from "./support/ids";

/** Settings → Delete account → the confirmation dialog. */
async function openDeleteDialog(page: Page): Promise<Locator> {
  await page.goto("/settings");
  await expect(page.getByRole("heading", { level: 2, name: "Delete account" })).toBeVisible();
  await page.getByRole("button", { name: "Delete my account" }).click();
  const dialog = page.getByRole("dialog", { name: "Delete your account for good?" });
  await expect(dialog).toBeVisible();
  return dialog;
}

/**
 * SPEC §9 `DELETE /me`: a brand-new creator deletes their account from Settings. They land signed out
 * on the homepage with a confirmation, their public media kit is gone, and the app is out of reach.
 */
test("a creator deletes their account and is signed out for good", async ({ browser }) => {
  const context = await newContext(browser);
  const page = await context.newPage();

  try {
    const creator = await newCreator(page, "delete");
    const dialog = await openDeleteDialog(page);
    const confirm = dialog.getByLabel("Type DELETE to confirm");

    // The word has to be exact (capitals); the dialog stays open and says so.
    await confirm.fill("delete");
    await dialog.getByRole("button", { name: "Delete for good" }).click();
    await expect(dialog.getByText("Type DELETE, in capital letters.")).toBeVisible();
    await expect(dialog).toBeVisible();

    await confirm.fill("DELETE");
    await dialog.getByRole("button", { name: "Delete for good" }).click();
    await page.waitForURL((url) => url.pathname === "/" && url.searchParams.get("deleted") === "1");
    await expect(page.getByRole("status").filter({ hasText: "Your account is deleted." })).toBeVisible();
    await expect(page.getByRole("navigation", { name: "Main" }).getByRole("link", { name: "Sign in" })).toBeVisible();

    // The public media kit is gone, and the API no longer knows this session.
    await page.goto(`/c/${creator.username}`);
    await expect(page.getByRole("heading", { level: 1, name: "No creator here." })).toBeVisible();
    expect((await page.request.get("/api/v1/me")).status()).toBe(401);

    // The app itself sends them to sign in.
    await page.goto("/creator");
    await page.waitForURL((url) => url.pathname === "/signin");
    await expect(page.getByRole("heading", { name: "Welcome back." })).toBeVisible();
  } finally {
    await context.close();
  }
});

/**
 * A brand with an open offer can't delete its account: the dialog explains and links to its deals.
 * The brand is the seeded "Masala Box" (brand signup is limited per IP); the open offer goes to a
 * brand-new creator and is withdrawn at the end, which refunds its Spark.
 */
test("a brand with an open deal is asked to close it first", async ({ browser }) => {
  const brandContext = await newContext(browser, "brand2");
  const creatorContext = await newContext(browser);
  const brand = await brandContext.newPage();
  const creatorPage = await creatorContext.newPage();
  let dealId: string | null = null;

  try {
    await ensureSparks(brand, 1);
    const creator = await newCreator(creatorPage, "delguard");

    // An open offer from the brand to the creator.
    const offer = await brand.request.post("/api/v1/deals", {
      headers: { Origin: BASE_URL },
      data: {
        creator_username: creator.username,
        title: `Deletion guard ${uniqueTag("offer")}`.slice(0, 120),
        brief: "One reel about our new spice box.",
        deliverables: [{ kind: "reel", count: 1 }],
        compensation: "paid",
        amount_paisa: 1_500_000,
        deadline: karachiDate(10),
        payment_due: karachiDate(17),
      },
    });
    expect(offer.status(), await offer.text()).toBe(201);
    dealId = ((await offer.json()) as { id: string }).id;

    const dialog = await openDeleteDialog(brand);
    await dialog.getByLabel("Your password").fill(DEMO.brand2.password);
    await dialog.getByLabel("Type DELETE to confirm").fill("DELETE");
    await dialog.getByRole("button", { name: "Delete for good" }).click();
    const alert = dialog.getByRole("alert").filter({ hasText: "You still have open deals." });
    await expect(alert).toBeVisible();
    await expect(alert.getByRole("link", { name: "Go to my deals" })).toHaveAttribute("href", "/brand/deals");

    // Nothing changed: the brand is still signed in.
    await dialog.getByRole("button", { name: "Keep my account" }).click();
    await expect(dialog).toBeHidden();
    expect((await brand.request.get("/api/v1/me")).status()).toBe(200);
  } finally {
    if (dealId) {
      const withdraw = await brand.request.post(`/api/v1/deals/${dealId}/withdraw`, { headers: { Origin: BASE_URL } });
      expect(withdraw.status(), await withdraw.text()).toBe(200);
    }
    await brandContext.close();
    await creatorContext.close();
  }
});
