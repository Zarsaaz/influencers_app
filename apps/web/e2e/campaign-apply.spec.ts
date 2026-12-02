import { expect, test } from "./support/test";
import { newContext, newCreator } from "./support/auth";
import { ensureBrandPass, ensureSparks } from "./support/billing";
import { expectDealStatus, sendOffer } from "./support/deals";
import { karachiDate, uniqueTag } from "./support/ids";
import { idFromUrl, UUID } from "./support/ui";

/**
 * Campaigns (C7): a brand with a Brand Pass posts a campaign, a new creator applies, the brand
 * shortlists the application and sends an offer from it, and the creator sees the offer.
 *
 * The brand is the seeded "Noor Threads" (brand1). The API allows 10 new campaigns per brand per
 * day, so this spec can run 10 times a day against one database.
 */
test("a creator applies to a campaign and gets an offer from it", async ({ browser }) => {
  test.setTimeout(240_000);

  const brandContext = await newContext(browser, "brand1");
  const creatorContext = await newContext(browser);
  const brand = await brandContext.newPage();
  const creator = await creatorContext.newPage();

  try {
    await ensureBrandPass(brand);
    await ensureSparks(brand, 1);

    // Brand posts a campaign.
    const title = `Campaign ${uniqueTag("camp")}`;
    await brand.goto("/brand/campaigns/new");
    await expect(brand.getByRole("heading", { level: 1, name: "Post a campaign" })).toBeVisible();
    await brand.getByLabel("Campaign title").fill(title);
    await brand.getByLabel("Description", { exact: true }).fill(`End-to-end test campaign "${title}".\nOne styled reel per creator.`);
    await brand.getByLabel("Niche", { exact: true }).selectOption({ label: "Fashion" });
    await brand.getByLabel("Budget per creator").fill("20000");
    await brand.getByLabel("Apply by").fill(karachiDate(14));
    await brand.getByRole("button", { name: "Post campaign" }).click();
    await brand.waitForURL(new RegExp(`/brand/campaigns/${UUID}$`));
    const campaignId = idFromUrl(brand);
    await expect(brand.getByRole("heading", { level: 1, name: title })).toBeVisible();

    // A new creator applies with a pitch.
    const applicant = await newCreator(creator, "camp");
    await creator.goto(`/creator/campaigns/${campaignId}`);
    await expect(creator.getByRole("heading", { level: 1, name: title })).toBeVisible();
    await creator.getByLabel("Your pitch").fill("Lahore fashion creator, my audience loves styling reels.");
    await creator.getByRole("button", { name: "Send application" }).click();
    await expect(creator.getByRole("heading", { name: "Application sent" })).toBeVisible();

    // Brand shortlists the application, then sends an offer from it.
    await brand.reload();
    const pending = brand.getByRole("tabpanel").getByRole("listitem").filter({ hasText: applicant.displayName });
    await expect(pending).toBeVisible();
    await pending.getByRole("button", { name: "Shortlist" }).click();
    await expect(brand.getByText(`${applicant.displayName} is on your shortlist.`)).toBeVisible();

    await brand.getByRole("tab", { name: /^Shortlisted/ }).click();
    await brand.getByRole("link", { name: `Send ${applicant.displayName} an offer` }).click();
    await brand.waitForURL(new RegExp(`/brand/campaigns/${campaignId}/offer\\?application=${UUID}`));
    await expect(brand.getByRole("heading", { level: 1, name: "Send an offer" })).toBeVisible();
    // Prefilled from the campaign.
    await expect(brand.getByLabel("Offer title")).toHaveValue(title);
    await expect(brand.getByLabel("Amount", { exact: true })).toHaveValue("20000");
    const dealId = await sendOffer(brand);
    await expectDealStatus(brand, "Offered");

    // The creator sees the offer on the campaign and in the deal room.
    await creator.reload();
    await expect(creator.getByRole("heading", { name: "You got an offer" })).toBeVisible();
    await creator.getByRole("link", { name: "Open the offer" }).click();
    await creator.waitForURL((url) => url.pathname === `/creator/deals/${dealId}`);
    await expectDealStatus(creator, "Offered");
    await expect(creator.getByRole("heading", { level: 1, name: title })).toBeVisible();
    await expect(creator.getByRole("group", { name: "What's next" }).getByRole("button", { name: "Accept offer" })).toBeVisible();
  } finally {
    await brandContext.close();
    await creatorContext.close();
  }
});
