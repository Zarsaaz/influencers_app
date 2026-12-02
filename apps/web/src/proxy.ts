import { NextResponse, type NextRequest } from "next/server";
import { isOwnerPath, isProtectedPath, OWNER_COOKIE, OWNER_SIGNIN, SESSION_COOKIE, signinUrl } from "@/lib/auth/routes";
import { CHECKOUT_HOSTS } from "@/features/billing/links";
import { site } from "@/lib/site";

const isDev = process.env.NODE_ENV === "development";
/** `upgrade-insecure-requests` only where the site itself is served over HTTPS (not a local `next start`). */
const upgradeInsecure = !isDev && site.url.startsWith("https://");

/** A fresh, unguessable nonce per request (128 random bits, base64). */
function makeNonce(): string {
  const bytes = crypto.getRandomValues(new Uint8Array(16));
  return btoa(String.fromCharCode(...bytes));
}

/**
 * The Content-Security-Policy for one page response (SPEC §14, security checklist §6).
 *
 * - Scripts: only Next's own scripts, which carry this request's nonce, plus whatever they load
 *   (`'strict-dynamic'`). React needs `eval` in development only (server error stacks).
 * - Styles: `'unsafe-inline'` because motion/react animates through inline `style` attributes and
 *   a few components set CSS variables inline (`--accent`, progress widths); a nonce cannot cover
 *   style attributes. Stylesheets themselves are same-origin. Script injection stays blocked.
 * - Images: mock Instagram media (picsum.photos, which redirects to fastly.picsum.photos) and live
 *   Instagram media (cdninstagram / fbcdn). `data:`/`blob:` for inline art and local previews.
 * - Forms may post to ourselves and to JazzCash's hosted checkout (sandbox and live endpoints, see
 *   `JAZZCASH_ENDPOINT` in .env.example and the API config); the same list gates checkout URLs.
 * - The browser only talks to same-origin `/api/*`; development adds the HMR websocket.
 */
function contentSecurityPolicy(nonce: string, host: string): string {
  const directives = [
    "default-src 'self'",
    `script-src 'self' 'nonce-${nonce}' 'strict-dynamic'${isDev ? " 'unsafe-eval'" : ""}`,
    "style-src 'self' 'unsafe-inline'",
    "img-src 'self' data: blob: https://picsum.photos https://fastly.picsum.photos https://*.cdninstagram.com https://*.fbcdn.net",
    "font-src 'self'",
    `connect-src 'self'${isDev ? ` ws://${host} wss://${host}` : ""}`,
    "frame-ancestors 'none'",
    `form-action 'self' ${CHECKOUT_HOSTS.map((host) => `https://${host}`).join(" ")}`,
    "base-uri 'self'",
    "object-src 'none'",
    ...(upgradeInsecure ? ["upgrade-insecure-requests"] : []),
  ];
  return directives.join("; ");
}

/**
 * Runs before every page (Next 16 "proxy", formerly middleware):
 *
 * 1. Optimistic auth gate. It only checks that a session cookie exists; the real check is
 *    `requireMe()` in the app layouts (or `requireOwner()` in the owner console), which asks the API.
 * 2. Nonce-based CSP. The nonce goes on the request (`Content-Security-Policy` + `x-nonce`) so Next
 *    stamps it on its own scripts while rendering, and the same policy goes on the response.
 * 3. Passes the current path to server components as `x-dp-path` (layouts can't read the URL).
 */
export function proxy(request: NextRequest) {
  const url = request.nextUrl.clone();
  url.searchParams.delete("_rsc"); // internal flight-request marker, never part of a `next` target
  const { pathname, search } = url;
  const path = `${pathname}${search}`;

  // The owner console only ever looks at `dp_owner`: a user session is irrelevant here.
  if (isOwnerPath(pathname)) {
    if (pathname !== OWNER_SIGNIN && !request.cookies.has(OWNER_COOKIE)) {
      return NextResponse.redirect(new URL(OWNER_SIGNIN, request.url));
    }
  } else if (isProtectedPath(pathname) && !request.cookies.has(SESSION_COOKIE)) {
    return NextResponse.redirect(new URL(signinUrl(path), request.url));
  }

  const nonce = makeNonce();
  const csp = contentSecurityPolicy(nonce, request.nextUrl.host);

  const headers = new Headers(request.headers);
  headers.set("x-dp-path", path);
  headers.set("x-nonce", nonce);
  headers.set("Content-Security-Policy", csp);

  const response = NextResponse.next({ request: { headers } });
  response.headers.set("Content-Security-Policy", csp);
  return response;
}

export const config = {
  matcher: [
    /*
     * Every page, including RSC and prefetch requests (they keep the auth gate and `x-dp-path`).
     * Skipped: the API rewrite (`/api/*`, the API sets its own headers), Next's static files and
     * image optimizer, and root-level static files (icons, OG image, robots). Only known static
     * extensions at the root: usernames have dots (`/c/ayesha.threads` is a page).
     */
    "/((?!api/|_next/static/|_next/image|[^/]+\\.(?:ico|png|jpe?g|gif|svg|webp|avif|txt|xml|webmanifest)$).*)",
  ],
};
