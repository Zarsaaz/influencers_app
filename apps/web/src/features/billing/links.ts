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

/** JazzCash hosted checkout (sandbox and live). Keep in sync with `form-action` in proxy.ts. */
export const CHECKOUT_HOSTS: readonly string[] = ["sandbox.jazzcash.com.pk", "payments.jazzcash.com.pk"];
/** The local mock checkout page the API serves in development (`/api/v1/dev/payments/{order_id}`). */
const MOCK_CHECKOUT_PATH = "/api/v1/dev/payments/";

/**
 * Where a checkout may send the buyer: the app's own mock checkout page, or JazzCash over HTTPS on its
 * default port. Anything else is null, so a bad or tampered URL never receives the signed form
 * (which carries merchant fields such as `pp_Password`).
 */
export function allowedCheckoutUrl(url: string, origin: string): string | null {
  try {
    const parsed = new URL(url, origin);
    if (parsed.username || parsed.password) return null;
    if (parsed.origin === origin) {
      return parsed.pathname.startsWith(MOCK_CHECKOUT_PATH) ? parsed.toString() : null;
    }
    if (parsed.protocol === "https:" && parsed.port === "" && CHECKOUT_HOSTS.includes(parsed.hostname)) {
      return parsed.toString();
    }
    return null;
  } catch {
    return null;
  }
}
