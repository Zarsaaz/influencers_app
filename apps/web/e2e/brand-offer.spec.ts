import { expect, test } from "./support/test";
import { apiAs } from "./support/api";
import { signUpBrand, verifyEmailFromMailpit } from "./support/auth";
import { buyProduct } from "./support/billing";
import { expectDealStatus, fillOffer, offerDraft, openComposerFromProfile, sendOffer } from "./support/deals";
import { SEEDED_CREATOR } from "./support/env";
import { sparksPill } from "./support/ui";

/** SPEC §15 e2e 1: brand signup → verify via Mailpit → buy spark_5 (mock checkout) → discover → send offer. */
test("a new brand verifies its email, buys Sparks and sends an offer", async ({ page, request }) => {
  // Signup lands on the dashboard, signed in but unverified.
  const brand = await signUpBrand(page, "offer");
  await expect(page.getByText(`We sent a link to ${brand.email}`)).toBeVisible();

  await verifyEmailFromMailpit(page, request, brand.email);
  expect((await apiAs(page).me()).user.email_verified_at).not.toBeNull();

  // 5 Sparks through JazzCash on the mock checkout page.
  await buyProduct(page, "spark_5");
  await expect(page.getByText("+5 Sparks added to your wallet.")).toBeVisible();
  await expect(sparksPill(page, 5)).toBeVisible();

  // Discover → the seeded creator's profile → the offer composer.
  await page.goto("/brand/discover");
  await page.getByRole("searchbox", { name: "Search" }).fill(SEEDED_CREATOR.username);
  // The search commits to the URL after a short pause; click only once the filtered list is in.
  await page.waitForURL((url) => url.searchParams.get("q") === SEEDED_CREATOR.username);
  await expect(page.getByRole("link", { name: /^Send an offer to / })).toHaveCount(1);
  const card = page.getByRole("link", { name: SEEDED_CREATOR.displayName, exact: true });
  await expect(card).toBeVisible();
  await card.click();
  await page.waitForURL((url) => url.pathname === `/brand/creators/${SEEDED_CREATOR.username}`);
  await openComposerFromProfile(page, SEEDED_CREATOR.username);

  const draft = offerDraft("brand");
  await fillOffer(page, draft);
  await expect(page.getByText("You have 5 Sparks.")).toBeVisible();
  const dealId = await sendOffer(page);

  // The deal room: offered, 72h countdown, one Spark held.
  await expect(page.getByRole("heading", { level: 1, name: draft.title })).toBeVisible();
  await expectDealStatus(page, "Offered");
  await expect(sparksPill(page, 4)).toBeVisible();

  const me = await apiAs(page).me();
  expect(me.wallet.sparks).toBe(4);
  const hold = (await apiAs(page).ledger()).find((e) => e.reason === "offer_hold");
  expect(hold).toMatchObject({ delta: -1, ref_id: dealId });
});
