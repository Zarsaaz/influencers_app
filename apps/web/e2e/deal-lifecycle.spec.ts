import { expect, test } from "./support/test";
import { apiAs } from "./support/api";
import { newContext, newCreator } from "./support/auth";
import { ensureSparks } from "./support/billing";
import {
  actionButton,
  chatLog,
  expectDealStatus,
  fillOffer,
  leaveReview,
  openComposerFromProfile,
  offerDraft,
  runConfirmedAction,
  sendChatMessage,
  sendOffer,
} from "./support/deals";
import { instagramPostUrl, uniqueTag } from "./support/ids";

/**
 * SPEC §15 e2e 2: a creator signs in with (mock) Instagram and onboards, accepts an offer, both
 * sides chat, the creator submits a post, the brand asks for changes, the creator resubmits, the
 * brand approves and marks it paid, the creator confirms, and both leave reviews. Two browser
 * contexts: the brand (seeded "Masala Box", signed in by the setup project) and the new creator.
 *
 * The brand is a seeded one on purpose: brand signup is limited to 5 per hour per IP, and locally
 * every request comes from 127.0.0.1. Signup + verification is covered by brand-offer.spec.ts.
 */
test("a full deal from offer to two reviews", async ({ browser }) => {
  test.setTimeout(300_000);

  const brandContext = await newContext(browser, "brand2");
  const creatorContext = await newContext(browser);
  const brand = await brandContext.newPage();
  const creator = await creatorContext.newPage();

  try {
    await ensureSparks(brand, 1);
    const brandName = (await apiAs(brand).me()).brand_profile?.brand_name ?? "";
    expect(brandName).not.toBe("");

    // A brand-new creator: mock Instagram login, then onboarding.
    const newbie = await newCreator(creator, "deal");
    await expect(creator.getByRole("heading", { level: 1, name: `Hi, ${newbie.displayName}.` })).toBeVisible();

    // The brand finds the creator's profile and sends an offer.
    await brand.goto(`/brand/creators/${newbie.username}`);
    await openComposerFromProfile(brand, newbie.username);
    const draft = offerDraft("deal");
    await fillOffer(brand, draft);
    const dealId = await sendOffer(brand);
    await expectDealStatus(brand, "Offered");

    // Creator accepts; the chat opens.
    await creator.goto(`/creator/deals/${dealId}`);
    await expect(creator.getByRole("heading", { level: 1, name: draft.title })).toBeVisible();
    await expectDealStatus(creator, "Offered");
    await actionButton(creator, "Accept offer").click();
    await expectDealStatus(creator, "Accepted");

    // Both chat. Each side sees the other's message through the chat's 4 s polling (no reload).
    await brand.reload();
    await expectDealStatus(brand, "Accepted");
    const hello = `Salam! ${uniqueTag("chat")}`;
    await sendChatMessage(creator, hello);
    await expect(chatLog(brand).getByText(hello, { exact: true })).toBeVisible({ timeout: 20_000 });
    const reply = `Great, post by the date please. ${uniqueTag("chat")}`;
    await sendChatMessage(brand, reply);
    await expect(chatLog(creator).getByText(reply, { exact: true })).toBeVisible({ timeout: 20_000 });

    // Creator submits the post (mock Instagram verifies any /p/ permalink).
    await runConfirmedAction(creator, "Submit post", {
      field: { label: "Post or reel link", value: instagramPostUrl() },
      confirm: "Submit post",
    });
    await expectDealStatus(creator, "Submitted");

    // Brand asks for changes.
    await brand.reload();
    await expectDealStatus(brand, "Submitted");
    const note = "Please show the label in the first three seconds.";
    await runConfirmedAction(brand, "Request changes", {
      field: { label: "What should change", value: note },
      confirm: `Send to ${newbie.displayName}`,
    });
    await expectDealStatus(brand, "Revision requested");

    // Creator sees the note and resubmits.
    await creator.reload();
    await expectDealStatus(creator, "Revision requested");
    await expect(creator.getByText(note)).toBeVisible();
    await runConfirmedAction(creator, "Submit new version", {
      field: { label: "Post or reel link", value: instagramPostUrl() },
      confirm: "Submit new version",
    });
    await expectDealStatus(creator, "Submitted");

    // Brand approves, then marks it paid with a reference.
    await brand.reload();
    await expectDealStatus(brand, "Submitted");
    await runConfirmedAction(brand, "Approve post", { confirm: "Approve post" });
    await expectDealStatus(brand, "Approved");
    const reference = `JazzCash TXN ${uniqueTag("ref")}`;
    await runConfirmedAction(brand, "Mark as paid", {
      field: { label: "Payment reference (optional)", value: reference },
      confirm: "Mark as paid",
    });
    await expectDealStatus(brand, "Paid");

    // Creator confirms the payment: the deal completes.
    await creator.reload();
    await expectDealStatus(creator, "Paid");
    await expect(creator.getByText(reference)).toBeVisible();
    await runConfirmedAction(creator, "Confirm payment", { confirm: "Yes, I got paid" });
    await expectDealStatus(creator, "Completed");

    // Both review each other.
    await leaveReview(creator, brandName, 5, "Clear brief and paid on time.");
    await brand.reload();
    await expectDealStatus(brand, "Completed");
    await leaveReview(brand, newbie.displayName, 4, "Posted on time, one round of changes.");

    // Completed, with both reviews, on both sides.
    for (const [page, other] of [
      [brand, newbie.displayName],
      [creator, brandName],
    ] as const) {
      await page.reload();
      await expectDealStatus(page, "Completed");
      await expect(page.getByRole("status").filter({ hasText: "Deal complete" })).toBeVisible();
      await expect(page.getByText("Your review", { exact: true })).toBeVisible();
      await expect(page.getByText(`${other}'s review`, { exact: true })).toBeVisible();
    }
    await expect(creator.getByText("Posted on time, one round of changes.")).toBeVisible();
    await expect(brand.getByText("Clear brief and paid on time.")).toBeVisible();
  } finally {
    await brandContext.close();
    await creatorContext.close();
  }
});
