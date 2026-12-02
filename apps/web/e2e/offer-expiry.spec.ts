import { expect, test } from "./support/test";
import { apiAs } from "./support/api";
import { newContext, newCreator } from "./support/auth";
import { ensureSparks } from "./support/billing";
import { expectDealStatus, fillOffer, offerDraft, sendOffer } from "./support/deals";
import { sparksPill } from "./support/ui";

/**
 * SPEC §15 e2e 3: an offer that gets no reply expires and its Spark comes back. Uses the dev-only
 * `force-expire` endpoint and runs the `expire_offers` job right away instead of waiting 72 hours.
 */
test("an unanswered offer expires and refunds its Spark", async ({ browser }) => {
  const brandContext = await newContext(browser, "brand2");
  const creatorContext = await newContext(browser);
  const brand = await brandContext.newPage();

  try {
    await ensureSparks(brand, 1);
    const creator = await newCreator(await creatorContext.newPage(), "expiry");
    const before = (await apiAs(brand).me()).wallet.sparks;

    await brand.goto(`/brand/offers/new?creator=${creator.username}`);
    const draft = offerDraft("expiry");
    await fillOffer(brand, draft);
    const dealId = await sendOffer(brand);
    await expectDealStatus(brand, "Offered");
    await expect(sparksPill(brand, before - 1)).toBeVisible();

    // Past its expiry, then the job (the scheduler would get there within a minute anyway).
    const api = apiAs(brand);
    await api.forceExpire(dealId);
    const report = await api.runJob("expire_offers");
    expect(report.job).toBe("expire_offers");

    // `ran: false` means the scheduled run held the lock at that moment and expires it instead.
    await expect(async () => {
      await brand.reload();
      await expectDealStatus(brand, "Expired");
    }).toPass({ timeout: 90_000, intervals: [1_000, 2_000, 5_000] });
    await expect(brand.getByText("No reply within 72 hours. Your Spark was refunded.")).toBeVisible();
    await expect(sparksPill(brand, before)).toBeVisible();

    // The ledger records the refund against this deal.
    expect((await api.me()).wallet.sparks).toBe(before);
    const refund = (await api.ledger()).find((e) => e.reason === "offer_refund" && e.ref_id === dealId);
    expect(refund).toMatchObject({ delta: 1, ref_type: "deal" });

    await brand.goto("/brand/billing");
    await brand.getByRole("tab", { name: "Sparks ledger" }).click();
    await expect(brand.getByRole("tabpanel").getByText("Spark back, no reply").first()).toBeVisible();
  } finally {
    await brandContext.close();
    await creatorContext.close();
  }
});
