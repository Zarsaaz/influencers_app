"use client";

import { usePathname } from "next/navigation";
import { useEffect } from "react";
import { isOwnerPath } from "@/lib/auth/routes";
import { routePattern } from "@/lib/route-pattern";

const ENDPOINT = "/api/v1/t";
const STORAGE_KEY = "dp_pv";
/** The same path in the same tab counts once per 30 minutes. */
const DEDUPE_MS = 30 * 60_000;
const BOT_UA = /bot|crawl|spider|slurp|headless|lighthouse|preview/i;

/** Last send per path in this tab. Mirrors sessionStorage, and stands in for it when storage is blocked. */
const memory = new Map<string, number>();

function readSent(): Record<string, number> {
  try {
    const raw = window.sessionStorage.getItem(STORAGE_KEY);
    const parsed: unknown = raw ? JSON.parse(raw) : null;
    if (parsed && typeof parsed === "object") return parsed as Record<string, number>;
  } catch {
    // Private mode, blocked storage or a hand-edited value: fall back to memory only.
  }
  return {};
}

function writeSent(sent: Record<string, number>) {
  try {
    window.sessionStorage.setItem(STORAGE_KEY, JSON.stringify(sent));
  } catch {
    // Storage full or blocked: the in-memory copy still dedupes this tab.
  }
}

/**
 * One page view: route pattern only, fire and forget. Skipped for the owner console, prerendered
 * pages, automated browsers and bots, browsers without `sendBeacon`, and a path this tab already
 * sent in the last 30 minutes. Never throws.
 */
function sendPageView(pathname: string) {
  try {
    if (isOwnerPath(pathname)) return;
    if (typeof navigator.sendBeacon !== "function" || navigator.webdriver) return;
    if (BOT_UA.test(navigator.userAgent)) return;
    const doc = document as Document & { prerendering?: boolean };
    if ((doc.visibilityState as string) === "prerender" || doc.prerendering) return;

    const path = routePattern(pathname);
    const now = Date.now();
    const sent = readSent();
    const last = Math.max(sent[path] ?? 0, memory.get(path) ?? 0);
    if (now - last < DEDUPE_MS) return;

    // Record first, so a double effect (React strict mode) can't send twice.
    memory.set(path, now);
    const fresh: Record<string, number> = { [path]: now };
    for (const [key, at] of Object.entries(sent)) {
      if (typeof at === "number" && now - at < DEDUPE_MS && key !== path) fresh[key] = at;
    }
    writeSent(fresh);

    navigator.sendBeacon(ENDPOINT, new Blob([JSON.stringify({ path })], { type: "text/plain" }));
  } catch {
    // Analytics must never break a page.
  }
}

/** Mounted once in the root layout: one beacon per client navigation (and the first load). Renders nothing. */
export function PageViewBeacon() {
  const pathname = usePathname();
  useEffect(() => {
    if (pathname) sendPageView(pathname);
  }, [pathname]);
  return null;
}
