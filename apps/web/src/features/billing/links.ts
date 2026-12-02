/**
 * Billing links and URL parsing. No "use client": server pages (the `?order=` check) and client
 * components (upsell buttons) both import these.
 */

export type BillingRole = "brand" | "creator";

/** The billing page for a role, optionally with one product preselected. */
export function billingHref(role: BillingRole, product?: string): string {
  return product ? `/${role}/billing?product=${encodeURIComponent(product)}` : `/${role}/billing`;
}

/** Where "Buy Sparks" buttons lead: the smallest pack, preselected. */
export const BUY_SPARKS_HREF = billingHref("brand", "spark_5");
/** Where Brand Pass upsells lead. */
export const BRAND_PASS_HREF = billingHref("brand", "brand_pass");
/** Where Creator Pass upsells lead. */
export const CREATOR_PASS_HREF = billingHref("creator", "creator_pass");

const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

/** `?order=` must look like an order id before we ask the API about it. */
export function parseOrderId(value: string | undefined): string | null {
  return value && UUID.test(value) ? value.toLowerCase() : null;
}
