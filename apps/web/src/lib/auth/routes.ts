/**
 * Framework-free auth routing helpers shared by proxy.ts, server layouts and client forms.
 */

export const SESSION_COOKIE = "dp_session";

/** The platform owner's console session (SPEC §17). Independent of `dp_session`. */
export const OWNER_COOKIE = "dp_owner";
export const OWNER_SIGNIN = "/owner/signin";

/** The owner console (`/owner` and everything under it). */
export function isOwnerPath(pathname: string): boolean {
  return pathname === "/owner" || pathname.startsWith("/owner/");
}

type AnyRole = "brand" | "creator" | "admin";

/** Where each role lands after signing in. */
export function roleHome(role: AnyRole | string): string {
  if (role === "brand") return "/brand";
  if (role === "admin") return "/admin";
  return "/creator";
}

/** App areas that need a session (proxy.ts redirects to /signin without one). */
export const PROTECTED_PREFIXES = ["/creator", "/brand", "/admin", "/notifications", "/settings"] as const;

export function isProtectedPath(pathname: string): boolean {
  return PROTECTED_PREFIXES.some((p) => pathname === p || pathname.startsWith(`${p}/`));
}

const SAME_SITE = "http://same.site";

/** A same-site absolute path: one leading slash, no backslash, whitespace or control characters. */
function isPlainPath(path: string): boolean {
  if (!path.startsWith("/") || path.startsWith("//")) return false;
  // Backslashes act as slashes in browsers ("/\\evil.com"); control characters and whitespace can
  // smuggle a different URL past naive checks.
  return !/[\u0000-\u001f\u007f\s\\]/.test(path);
}

/**
 * Accepts `next` only when it is a same-site relative path ("/brand/deals?x=1"), else null (callers
 * then fall back to the role home).
 * Rejects absolute URLs, protocol-relative ("//evil.com"), backslash tricks, control characters, the
 * auth pages themselves, and paths that only become protocol-relative once normalized
 * ("/.//evil.com" resolves to "//evil.com").
 */
export function safeNext(next: unknown): string | null {
  if (typeof next !== "string" || next.length === 0 || next.length > 512) return null;
  if (!isPlainPath(next)) return null;
  try {
    const url = new URL(next, SAME_SITE);
    if (url.origin !== SAME_SITE) return null;
    if (url.pathname === "/signin" || url.pathname === "/signup") return null;
    const result = `${url.pathname}${url.search}${url.hash}`;
    // Check the normalized form again: dot segments can collapse into "//host".
    if (!isPlainPath(result) || new URL(result, SAME_SITE).origin !== SAME_SITE) return null;
    return result;
  } catch {
    return null;
  }
}

/** `/signin?next=/brand/deals` with readable slashes (still a valid, encoded query value). */
export function signinUrl(next?: string | null): string {
  const safe = safeNext(next);
  if (!safe) return "/signin";
  return `/signin?next=${encodeURIComponent(safe).replace(/%2F/gi, "/")}`;
}
