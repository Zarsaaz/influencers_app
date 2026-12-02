import type { KeyboardEvent } from "react";

const KEYS = ["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown", "Home", "End"];

/**
 * Arrow-key movement for a tablist or radio group whose options are one tab stop (roving
 * `tabIndex`): Left/Up and Right/Down move with wrap-around, Home/End jump. Selects the new option
 * and returns it so the caller can focus it; ignores every other key.
 */
export function rovingKeyDown<T>(e: KeyboardEvent, options: readonly T[], current: T, select: (value: T) => void): T | null {
  if (!KEYS.includes(e.key) || options.length === 0) return null;
  e.preventDefault();
  const i = Math.max(0, options.indexOf(current));
  const n = options.length;
  const step = e.key === "ArrowLeft" || e.key === "ArrowUp" ? -1 : 1;
  const next = e.key === "Home" ? 0 : e.key === "End" ? n - 1 : (i + step + n) % n;
  const value = options[next] as T;
  select(value);
  return value;
}
