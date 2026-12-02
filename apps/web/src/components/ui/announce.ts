/**
 * Says `message` to screen readers through one polite live region kept on <body>, outside React. For
 * results whose own component is about to unmount (a declined offer leaves the list), where an
 * in-component status line would vanish before it is read. Browser only; a no-op on the server.
 */
let region: HTMLElement | null = null;

export function announce(message: string) {
  if (typeof document === "undefined" || !message) return;
  if (!region?.isConnected) {
    region = document.createElement("div");
    region.setAttribute("role", "status");
    region.setAttribute("aria-live", "polite");
    region.className = "sr-only";
    document.body.appendChild(region);
  }
  const live = region;
  // Clear first, so the same message twice in a row is read again.
  live.textContent = "";
  window.setTimeout(() => {
    live.textContent = message;
  }, 50);
}
