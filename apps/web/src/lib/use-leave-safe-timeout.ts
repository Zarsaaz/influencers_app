"use client";

import { useCallback, useEffect, useRef } from "react";

/** Fired on `window` just before code navigates away itself (e.g. a swipe that opens the composer). */
const LEAVE_EVENT = "dp:leave-page";

/** Tells pending debounced work on this page that the page is being left. */
export function announceLeavingPage() {
  window.dispatchEvent(new Event(LEAVE_EVENT));
}

/** Whether a click follows a link to another page in this tab (plain left click, same origin, another path). */
function leavesPage(event: MouseEvent): boolean {
  if (event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return false;
  const link = event.target instanceof Element ? event.target.closest("a[href]") : null;
  if (!(link instanceof HTMLAnchorElement) || link.hasAttribute("download")) return false;
  if (link.target && link.target !== "_self") return false;
  const url = new URL(link.href, window.location.href);
  return url.origin === window.location.origin && url.pathname !== window.location.pathname;
}

/**
 * `setTimeout` for debounced URL writes (a search applied after a pause), returning its cleanup for an
 * effect. A pending call is dropped as soon as the user follows a link to another page (or code calls
 * `announceLeavingPage`): the old page stays mounted until the next one arrives, and a late
 * `history.replaceState` would pull the user back here, so unmounting alone is too late to cancel it.
 */
export function useLeaveSafeTimeout() {
  const pending = useRef<number | null>(null);

  useEffect(() => {
    const cancel = () => {
      if (pending.current === null) return;
      window.clearTimeout(pending.current);
      pending.current = null;
    };
    const onClick = (event: MouseEvent) => {
      if (leavesPage(event)) cancel();
    };
    // Capture phase: runs before the link's own handler starts the navigation.
    document.addEventListener("click", onClick, true);
    window.addEventListener(LEAVE_EVENT, cancel);
    return () => {
      document.removeEventListener("click", onClick, true);
      window.removeEventListener(LEAVE_EVENT, cancel);
      cancel();
    };
  }, []);

  return useCallback((run: () => void, ms: number) => {
    const id = window.setTimeout(() => {
      if (pending.current === id) pending.current = null;
      run();
    }, ms);
    pending.current = id;
    return () => {
      window.clearTimeout(id);
      if (pending.current === id) pending.current = null;
    };
  }, []);
}
