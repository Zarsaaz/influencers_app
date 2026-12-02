/**
 * Links to a brand's track record page (/creator/brands/[id]) that remember where the creator came
 * from, so its back link returns there. No "use client": the server page parses `?from=`.
 */
import { safeNext } from "@/lib/auth/routes";

export type BrandBackKind = "offers" | "deal" | "campaign" | "campaigns";

/** `/creator/brands/{id}?from=/creator/campaigns/…` (the page the link sits on). */
export function brandHref(id: string, from?: string): string {
  const base = `/creator/brands/${id}`;
  return from ? `${base}?from=${encodeURIComponent(from).replace(/%2F/gi, "/")}` : base;
}

/** Where the brand page's back link goes: a creator page from `?from=`, else the offers inbox. */
export function brandBack(from: unknown): { href: string; kind: BrandBackKind } {
  const path = safeNext(from);
  if (path) {
    const pathname = path.split(/[?#]/)[0] ?? "";
    if (/^\/creator\/campaigns\/[^/]+$/.test(pathname)) return { href: path, kind: "campaign" };
    if (pathname === "/creator/campaigns") return { href: path, kind: "campaigns" };
    if (/^\/creator\/deals\/[^/]+$/.test(pathname)) return { href: path, kind: "deal" };
    if (pathname === "/creator/offers") return { href: path, kind: "offers" };
  }
  return { href: "/creator/offers", kind: "offers" };
}
