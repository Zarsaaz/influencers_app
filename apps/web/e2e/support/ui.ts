import { expect, type Locator, type Page } from "@playwright/test";

/**
 * Picks a radio that is visually hidden inside its `<label>` card (product, payment method, niche
 * chip, review star): clicks the card, as a person would, then checks the radio really is selected.
 */
export async function chooseRadio(radio: Locator): Promise<void> {
  await radio.locator("xpath=ancestor::label[1]").click();
  await expect(radio).toBeChecked();
}

/** The brand Sparks pill in the top bar (`"{n} Sparks. Buy more"`). */
export function sparksPill(page: Page, sparks: number): Locator {
  return page.getByRole("link", { name: `${sparks} Sparks. Buy more`, exact: true });
}

/** The last path segment of the current URL (a deal or campaign id after a redirect). */
export function idFromUrl(page: Page): string {
  const id = new URL(page.url()).pathname.split("/").filter(Boolean).pop();
  expect(id, `an id at the end of ${page.url()}`).toMatch(/^[0-9a-f-]{36}$/);
  return id ?? "";
}

/** UUID path segment, for `waitForURL` patterns. */
export const UUID = "[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}";
