/**
 * Unit tests for the auth redirect helpers. Run with Node's built-in runner (Node 24 strips types):
 *   node --test src/lib/auth/routes.test.ts
 */
import assert from "node:assert/strict";
import { test } from "node:test";

// Node needs the file extension at runtime; the type comes from the extensionless module.
const { safeNext, signinUrl } = (await import(new URL("./routes.ts", import.meta.url).href)) as typeof import("./routes");

test("safeNext keeps same-site paths", () => {
  assert.equal(safeNext("/brand/deals"), "/brand/deals");
  assert.equal(safeNext("/brand/deals?tab=active#top"), "/brand/deals?tab=active#top");
  assert.equal(safeNext("/c/ayesha.threads"), "/c/ayesha.threads");
  assert.equal(safeNext("/brand/./deals"), "/brand/deals");
});

test("safeNext rejects open redirects", () => {
  const bad = [
    "//evil.com",
    "/.//evil.com", // normalizes to //evil.com
    "/..//evil.com",
    "/%2e%2e//evil.com",
    "/./%2e//evil.com",
    "/\\evil.com",
    "/\\/evil.com",
    "\\\\evil.com",
    "https://evil.com",
    "http:evil.com",
    "javascript:alert(1)",
    "evil.com",
    "/\tevil",
    "/\nevil",
    "/ evil",
    "/\u0000evil",
    "/\u007fevil",
    "",
    "/" + "a".repeat(600),
  ];
  for (const next of bad) assert.equal(safeNext(next), null, JSON.stringify(next));
});

test("safeNext rejects non-strings and the auth pages", () => {
  assert.equal(safeNext(undefined), null);
  assert.equal(safeNext(["/brand"]), null);
  assert.equal(safeNext("/signin"), null);
  assert.equal(safeNext("/signup?role=brand"), null);
});

test("signinUrl only carries a safe next", () => {
  assert.equal(signinUrl("/brand/deals?x=1"), "/signin?next=/brand/deals%3Fx%3D1");
  assert.equal(signinUrl("/.//evil.com"), "/signin");
  assert.equal(signinUrl(null), "/signin");
});
