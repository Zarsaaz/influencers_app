import { NextResponse, type NextRequest } from "next/server";
import { isProtectedPath, SESSION_COOKIE, signinUrl } from "@/lib/auth/routes";

/**
 * Optimistic auth gate (Next 16 "proxy", formerly middleware). It only checks that a session cookie
 * exists; the real check is `requireMe()` in the app layouts, which asks the API.
 * It also passes the current path to server components as `x-dp-path` (layouts can't read the URL).
 */
export function proxy(request: NextRequest) {
  const url = request.nextUrl.clone();
  url.searchParams.delete("_rsc"); // internal flight-request marker, never part of a `next` target
  const { pathname, search } = url;
  const path = `${pathname}${search}`;

  if (isProtectedPath(pathname) && !request.cookies.has(SESSION_COOKIE)) {
    return NextResponse.redirect(new URL(signinUrl(path), request.url));
  }

  const headers = new Headers(request.headers);
  headers.set("x-dp-path", path);
  return NextResponse.next({ request: { headers } });
}

export const config = {
  matcher: [
    "/creator/:path*",
    "/brand/:path*",
    "/admin/:path*",
    "/notifications/:path*",
    "/settings/:path*",
  ],
};
