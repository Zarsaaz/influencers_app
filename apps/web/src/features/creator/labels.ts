import { fmt } from "@/i18n/format";
import type { OptionItem, RealnessFactor, RealnessReason } from "@/lib/api/types";
import type { Lang } from "@/lib/site";

/** Readable fallback for an unknown key: "modest_fashion" → "Modest fashion". */
function humanize(key: string): string {
  const s = key.replace(/[_-]+/g, " ").trim();
  return s ? s.charAt(0).toUpperCase() + s.slice(1) : key;
}

/** Label for an option from `GET /options`, in the current language (the API sends both). */
export function optionLabel(item: OptionItem, lang: Lang): string {
  return (lang === "ur" ? item.label_ur : item.label_en) || item.label_en || humanize(item.key);
}

/** Label for a stored key (a creator's niche or city), looked up in the options when we have them. */
export function keyLabel(key: string | null | undefined, options: OptionItem[] | undefined, lang: Lang): string | null {
  if (!key) return null;
  const item = options?.find((o) => o.key === key);
  return item ? optionLabel(item, lang) : humanize(key);
}

type RealnessCopy = {
  factors: Record<RealnessFactor["key"], string>;
  reasons: Record<RealnessReason["key"], string>;
};

/** Factor name in the current language (the API sends only the key). */
export function factorLabel(factor: RealnessFactor, t: RealnessCopy): string {
  return t.factors[factor.key] ?? humanize(factor.key);
}

/**
 * Reason sentence: our translation of its `key` with `{value}` filled in, else the API's English text.
 * Growth jumps read as whole percents, everything else with one decimal (as the API words them).
 * Works for the full breakdown and for the slimmer reasons on discovery cards (same fields).
 */
export function reasonText(reason: Pick<RealnessReason, "key" | "text" | "value">, t: RealnessCopy): string {
  const template = t.reasons[reason.key];
  if (!template) return reason.text;
  const digits = reason.key.startsWith("growth") ? 0 : 1;
  const value = reason.value === null ? "" : reason.value.toFixed(digits);
  return fmt(template, { value });
}
