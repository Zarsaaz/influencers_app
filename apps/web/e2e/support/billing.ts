import { expect, type Page } from "@playwright/test";
import { apiAs } from "./api";
import { chooseRadio } from "./ui";

const PRODUCT_NAMES = {
  spark_5: /^5 Sparks/,
  spark_15: /^15 Sparks/,
  brand_pass: /^Brand Pass/,
} as const;

/**
 * Buys a product as the signed-in brand: billing → product + JazzCash → Pay → the mock checkout
 * page (`/api/v1/dev/payments/{order}`) → Pay → back on billing with the success panel.
 */
export async function buyProduct(page: Page, product: keyof typeof PRODUCT_NAMES): Promise<void> {
  await page.goto("/brand/billing");
  await expect(page.getByRole("heading", { name: "Buy Sparks or a pass" })).toBeVisible();
  await chooseRadio(page.getByRole("radio", { name: PRODUCT_NAMES[product] }));
  await chooseRadio(page.getByRole("radio", { name: /^JazzCash/ }));
  await page.getByRole("button", { name: /^Pay Rs/ }).click();

  await page.waitForURL(/\/api\/v1\/dev\/payments\/[0-9a-f-]{36}$/);
  await expect(page.getByRole("heading", { name: "Mock checkout" })).toBeVisible();
  await page.getByRole("button", { name: /^Pay Rs/ }).click();

  await page.waitForURL((url) => url.pathname === "/brand/billing");
  await expect(page.getByRole("heading", { name: "Payment received." })).toBeVisible();
}

/**
 * Seeded brands spend Sparks on every run (an accepted offer keeps its Spark): top the wallet up
 * through the real checkout when it runs low, so reruns keep working on the same demo database.
 */
export async function ensureSparks(page: Page, min = 1): Promise<void> {
  const me = await apiAs(page).me();
  if (me.wallet.sparks >= min) return;
  await buyProduct(page, "spark_5");
}

/** The seeded Brand Pass lasts 30 days from `seed-demo`: renew it through checkout when it has run out. */
export async function ensureBrandPass(page: Page): Promise<void> {
  const me = await apiAs(page).me();
  if (me.passes.some((p) => p.kind === "brand_pass")) return;
  await buyProduct(page, "brand_pass");
}
