"use client";

import { useEffect, useState } from "react";

/**
 * The current time, refreshed every `intervalMs`, or `null` until the component has mounted.
 * Relative times ("3 min ago") must not render on the server: the minute can change between the
 * server render and hydration, which React reports as a mismatch.
 */
export function useNow(intervalMs = 60_000): number | null {
  const [now, setNow] = useState<number | null>(null);
  useEffect(() => {
    const tick = () => setNow(Date.now());
    tick();
    const id = setInterval(tick, intervalMs);
    return () => clearInterval(id);
  }, [intervalMs]);
  return now;
}
