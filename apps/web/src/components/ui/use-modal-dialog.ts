"use client";

import { useEffect, type RefObject } from "react";

/**
 * Opens a native `<dialog>` as a modal while `open` (focus moves in, Escape closes it, the rest of the
 * page is inert) and gives focus back afterwards. React usually unmounts the dialog instead of calling
 * `close()`, and the browser only restores focus on `close()`, so the opener is remembered here: focus
 * returns to it, or to the page's main region when the action removed it (a declined offer's row).
 */
export function useModalDialog(ref: RefObject<HTMLDialogElement | null>, open = true) {
  useEffect(() => {
    const dialog = ref.current;
    if (!dialog || !open) return;
    const opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    if (!dialog.open) dialog.showModal();
    return () => {
      if (dialog.isConnected && dialog.open) dialog.close();
      const target = opener?.isConnected ? opener : document.getElementById("main");
      target?.focus({ preventScroll: Boolean(opener?.isConnected) });
    };
  }, [ref, open]);
}
