import type { AppCopy } from "@/i18n/app";
import { ApiError } from "./client";

/**
 * Localized message for a failed call: a known problem `code` uses our copy (en/ur),
 * an unknown one falls back to the server's `detail`, then a generic line.
 */
export function problemMessage(error: unknown, t: Pick<AppCopy, "errors">): string {
  if (error instanceof ApiError) {
    return t.errors[error.code] ?? (error.problem.detail || t.errors.generic);
  }
  return t.errors.generic;
}

/** `validation_failed` → `{ field: message }` for inline errors (first message per field wins). */
export function fieldErrors(error: unknown): Record<string, string> {
  if (!(error instanceof ApiError) || error.code !== "validation_failed") return {};
  const out: Record<string, string> = {};
  for (const e of error.problem.errors ?? []) {
    if (!(e.field in out)) out[e.field] = e.message;
  }
  return out;
}

export function hasCode(error: unknown, ...codes: string[]): boolean {
  return error instanceof ApiError && codes.includes(error.code);
}

/**
 * Message for the form-level alert, or null when every problem is already shown inline
 * next to one of `inlineFields`.
 */
export function formError(
  error: unknown,
  inlineFields: readonly string[],
  t: Pick<AppCopy, "errors">,
): string | null {
  if (!error) return null;
  const fields = fieldErrors(error);
  const keys = Object.keys(fields);
  if (keys.length && keys.every((k) => inlineFields.includes(k))) return null;
  return problemMessage(error, t);
}
