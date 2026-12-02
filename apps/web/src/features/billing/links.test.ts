/**
 * Unit tests for the checkout URL allowlist. Run with Node's built-in runner (Node 24 strips types):
 *   node --test src/features/billing/links.test.ts
 */
import assert from "node:assert/strict";
import { test } from "node:test";

// Node needs the file extension at runtime; the type comes from the extensionless module.
const { allowedCheckoutUrl } = (await import(new URL("./links.ts", import.meta.url).href)) as typeof import("./links");

const ORIGIN = "http://localhost:3002";
const ORDER = "/api/v1/dev/payments/0190b5e2-7c1a-7cc0-9a51-6f0d0c0e7a11";

test("allows the app's own mock checkout page", () => {
  assert.equal(allowedCheckoutUrl(`${ORIGIN}${ORDER}`, ORIGIN), `${ORIGIN}${ORDER}`);
  assert.equal(allowedCheckoutUrl(ORDER, ORIGIN), `${ORIGIN}${ORDER}`);
});

test("allows JazzCash hosted checkout over https", () => {
  const sandbox = "https://sandbox.jazzcash.com.pk/CustomerPortal/transactionmanagement/merchantform/";
  const live = "https://payments.jazzcash.com.pk/CustomerPortal/transactionmanagement/merchantform/";
  assert.equal(allowedCheckoutUrl(sandbox, ORIGIN), sandbox);
  assert.equal(allowedCheckoutUrl(live, ORIGIN), live);
});

test("rejects everything else", () => {
  const bad = [
    "https://evil.com/api/v1/dev/payments/x",
    "http://sandbox.jazzcash.com.pk/CustomerPortal/", // plain http
    "https://sandbox.jazzcash.com.pk:8443/CustomerPortal/", // other port
    "https://user:pw@sandbox.jazzcash.com.pk/", // credentials
    "https://sandbox.jazzcash.com.pk.evil.com/",
    "https://evilsandbox.jazzcash.com.pk/",
    "//evil.com/api/v1/dev/payments/x",
    `${ORIGIN}/brand/billing`, // same origin, not the mock page
    "http://localhost:3000/api/v1/dev/payments/x", // another local origin
    "javascript:alert(1)",
    "data:text/html,hi",
    "http://[::1",
  ];
  for (const url of bad) assert.equal(allowedCheckoutUrl(url, ORIGIN), null, url);
});
