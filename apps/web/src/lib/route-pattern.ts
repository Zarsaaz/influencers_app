/**
 * Page-view paths for the traffic beacon (SPEC §17): the route pattern, never the real URL, so no
 * usernames, ids, query strings or other personal data leave the browser.
 */

/** A dynamic segment under `base`, with the static pages that share its slot. Keep in sync with `src/app`. */
const DYNAMIC: { base: readonly string[]; param: string; except?: readonly string[] }[] = [
  { base: ["c"], param: "[username]" },
  { base: ["brand", "creators"], param: "[username]" },
  { base: ["brand", "deals"], param: "[id]" },
  { base: ["brand", "campaigns"], param: "[id]", except: ["new"] },
  { base: ["creator", "deals"], param: "[id]" },
  { base: ["creator", "brands"], param: "[id]" },
  { base: ["creator", "campaigns"], param: "[id]" },
  { base: ["admin", "users"], param: "[id]" },
  { base: ["admin", "deals"], param: "[id]" },
];

const ID_LIKE = /^(?:[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}|\d+)$/i;
const MAX_SEGMENTS = 6;
const MAX_LENGTH = 200;

/**
 * "/brand/deals/0193…?tab=chat#x" → "/brand/deals/[id]", "/c/ayesha.eats" → "/c/[username]".
 * Anything id-shaped left over (a UUID or a number) also becomes `[id]`, and the result is capped.
 */
export function routePattern(url: string): string {
  const pathname = url.split(/[?#]/, 1)[0] ?? "/";
  const segments = pathname.split("/").filter(Boolean).slice(0, MAX_SEGMENTS);
  for (const rule of DYNAMIC) {
    const at = rule.base.length;
    const slot = segments[at];
    if (slot === undefined || !rule.base.every((part, i) => segments[i] === part)) continue;
    if (!rule.except?.includes(slot)) segments[at] = rule.param;
    break;
  }
  const path = `/${segments.map((s) => (ID_LIKE.test(s) ? "[id]" : s)).join("/")}`;
  return path.slice(0, MAX_LENGTH);
}
