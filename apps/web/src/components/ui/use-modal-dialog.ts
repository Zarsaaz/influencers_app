"use client";

import { useEffect, useRef, type RefObject } from "react";

/**
 * Opens a native `<dialog>` as a modal while `open` (focus moves in, Escape closes it, the rest of the
 * page is inert) and gives focus back afterwards. React usually unmounts the dialog instead of calling
 * `close()`, and the browser only restores focus on `close()`, so the opener is remembered here: focus
 * returns to it, or to the page's main region when the action removed it (a declined offer's row).
 *
 * `onClose` runs when the browser closes the dialog by itself (Escape). Pass it here, not as the
 * element's `onClose` prop: the `close` event is queued, so the one our own cleanup causes arrives
 * after the effect has already run again (React StrictMode in `next dev` mounts, cleans up and mounts
 * effects once more: `showModal` → `close` → `showModal`). Such a stale event finds the dialog open
 * again, or a listener that was already removed, and is ignored instead of unmounting the dialog.
 */
export function useModalDialog(ref: RefObject<HTMLDialogElement | null>, open = true, onClose?: () => void) {
  const onCloseRef = useRef(onClose);
  useEffect(() => {
    onCloseRef.current = onClose;
  });

  useEffect(() => {
    const dialog = ref.current;
    if (!dialog || !open) return;
    const opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    if (!dialog.open) dialog.showModal();
    const handleClose = () => {
      // Only a close that left the dialog closed counts (not one that a reopen already undid).
      if (dialog.open) return;
      onCloseRef.current?.();
    };
    dialog.addEventListener("close", handleClose);
    return () => {
      // Removed before our own `close()`, so its queued event never reaches this listener.
      dialog.removeEventListener("close", handleClose);
      if (dialog.isConnected && dialog.open) dialog.close();
      const target = opener?.isConnected ? opener : document.getElementById("main");
      target?.focus({ preventScroll: Boolean(opener?.isConnected) });
    };
  }, [ref, open]);
}
