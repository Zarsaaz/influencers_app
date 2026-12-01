"use client";

import { useSyncExternalStore } from "react";

const noSubscribe = () => () => {};

/**
 * `false` on the server and during hydration, `true` after. For values the client may already hold
 * when a streamed page hydrates (a query the app shell fetched first), so the first client render
 * matches the server HTML.
 */
export function useHydrated(): boolean {
  return useSyncExternalStore(
    noSubscribe,
    () => true,
    () => false,
  );
}
