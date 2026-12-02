import { expect, type Locator, type Page } from "@playwright/test";
import { karachiDate, uniqueTag } from "./ids";
import { chooseRadio, idFromUrl, UUID } from "./ui";

export type OfferDraft = { title: string; brief: string; amountRupees: number; deadline: string; paymentDue: string };

/** A paid offer with a unique title, posting in 10 days and paid 10 days after that. */
export function offerDraft(tag: string): OfferDraft {
  const title = `Offer ${uniqueTag(tag)}`;
  return {
    title,
    brief: `End-to-end test brief for "${title}".\nShow the product in the first three seconds and tag the brand.`,
    amountRupees: 12_000,
    deadline: karachiDate(10),
    paymentDue: karachiDate(20),
  };
}

/**
 * Fills the offer composer (`/brand/offers/new`, or the campaign version): title, brief, one reel
 * deliverable with a note, Paid with an amount, and both dates. Leaves the form unsent.
 */
export async function fillOffer(page: Page, draft: OfferDraft): Promise<void> {
  await expect(page.getByRole("heading", { level: 1, name: "Send an offer" })).toBeVisible();
  await page.getByLabel("Offer title").fill(draft.title);
  await page.getByLabel("Brief", { exact: true }).fill(draft.brief);

  const deliverable = page.getByRole("group", { name: "Deliverable 1" });
  await deliverable.getByLabel("Type", { exact: true }).selectOption("reel");
  await deliverable.getByLabel("Notes (optional)").fill("30 to 45 seconds");
  await expect(page.getByRole("group", { name: "Deliverable 2" })).toHaveCount(0);

  await chooseRadio(page.getByRole("radio", { name: /^Paid\b(?! \+)/ }));
  await page.getByLabel("Amount", { exact: true }).fill(String(draft.amountRupees));
  await page.getByLabel("Post by").fill(draft.deadline);
  await page.getByLabel("Payment due").fill(draft.paymentDue);
}

/**
 * On a creator's profile (`/brand/creators/{username}`), follows "Send offer" to the composer. The
 * media kit and the sticky bar at the bottom both have one; they lead to the same place.
 */
export async function openComposerFromProfile(page: Page, username: string): Promise<void> {
  await expect(page).toHaveURL((url) => url.pathname === `/brand/creators/${username}`);
  await page.getByRole("link", { name: "Send offer", exact: true }).filter({ visible: true }).first().click();
  await page.waitForURL((url) => url.pathname === "/brand/offers/new" && url.searchParams.get("creator") === username);
}

/** Sends the filled composer and waits for the new deal room; returns the deal id. */
export async function sendOffer(page: Page): Promise<string> {
  await page.getByRole("button", { name: "Send offer", exact: true }).click();
  await expect(page.getByText("Offer sent.")).toBeVisible();
  await page.waitForURL(new RegExp(`/brand/deals/${UUID}$`));
  return idFromUrl(page);
}

/** The deal room's header box (status chip, title, status line, the parties and the action buttons). */
export function dealHeader(page: Page): Locator {
  return page.locator("header").filter({ has: page.getByRole("heading", { level: 1 }) });
}

/**
 * The status chip in the deal room header, e.g. "Offered", "Revision requested", "Completed". The
 * chip comes first in the header; a state banner may repeat the words ("Revision requested").
 */
export async function expectDealStatus(page: Page, status: string): Promise<void> {
  await expect(dealHeader(page).getByText(status, { exact: true }).first()).toBeVisible();
}

/** The deal room's "What's next" buttons. */
export function actionButton(page: Page, name: string): Locator {
  return page.getByRole("group", { name: "What's next" }).getByRole("button", { name, exact: true });
}

/**
 * Runs a deal action that asks for confirmation: the button, then the native modal dialog (an
 * optional text field), then its confirm button. Waits for the dialog to close (the action landed).
 */
export async function runConfirmedAction(
  page: Page,
  button: string,
  { field, confirm }: { field?: { label: string; value: string }; confirm: string | RegExp },
): Promise<void> {
  await actionButton(page, button).click();
  const dialog = page.getByRole("dialog");
  await expect(dialog).toBeVisible();
  if (field) await dialog.getByLabel(field.label).fill(field.value);
  await dialog.getByRole("button", { name: confirm }).click();
  await expect(dialog).toBeHidden();
}

/** The chat history of the deal room. */
export function chatLog(page: Page): Locator {
  return page.getByRole("log", { name: "Messages" });
}

/** Sends a chat message and waits until it shows in the sender's own history. */
export async function sendChatMessage(page: Page, text: string): Promise<void> {
  await page.getByLabel("Message", { exact: true }).fill(text);
  await page.getByRole("button", { name: "Send", exact: true }).click();
  await expect(chatLog(page).getByText(text, { exact: true })).toBeVisible();
}

/** Leaves a review in the deal room's review form ("Rate {name}"). */
export async function leaveReview(page: Page, otherName: string, stars: 1 | 2 | 3 | 4 | 5, comment: string): Promise<void> {
  await expect(page.getByRole("heading", { name: `Rate ${otherName}` })).toBeVisible();
  await chooseRadio(page.getByRole("radio", { name: new RegExp(`^${stars} stars?,`) }));
  await page.getByLabel("Comment (optional)").fill(comment);
  await page.getByRole("button", { name: "Post review" }).click();
  await expect(page.getByText("Thanks. Your review is live.")).toBeVisible();
}
