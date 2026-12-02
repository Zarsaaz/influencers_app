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

/**
 * Accepts `next` only when it is a same-site relative path ("/brand/deals?x=1").
 * Rejects absolute URLs, protocol-relative ("//evil.com"), backslash tricks and the auth pages themselves.
 */
export function safeNext(next: unknown): string | null {
  if (typeof next !== "string" || next.length === 0 || next.length > 512) return null;
  if (!next.startsWith("/") || next.startsWith("//") || next.startsWith("/\\")) return null;
  // Control characters or whitespace can smuggle a different URL past naive checks.
  if (/[\u0000-\u001f\u007f\s\\]/.test(next)) return null;
  try {
    const url = new URL(next, "http://same.site");
    if (url.origin !== "http://same.site") return null;
    if (url.pathname === "/signin" || url.pathname === "/signup") return null;
    return `${url.pathname}${url.search}${url.hash}`;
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
