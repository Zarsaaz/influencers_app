/**
 * Money helpers. The API speaks integer paisa (1 PKR = 100 paisa) and so do we: inputs are kept as
 * the raw string the user typed, parsed to whole rupees, then multiplied by 100. No floats, ever.
 */

export const PAISA_PER_RUPEE = 100;
/** Highest rate per deliverable the API accepts: Rs 100,000 (`domain::creator::MAX_RATE`). */
export const MAX_RATE_RUPEES = 100_000;

export type RupeeParse = { ok: true; rupees: number | null } | { ok: false; reason: "format" | "zero" | "max" };

/**
 * "15,000", "Rs 15000" or " 15000 " → 15000 rupees. Empty → null (not set).
 * Decimals, signs and letters are rejected: rates are whole rupees above zero.
 */
export function parseRupees(input: string): RupeeParse {
  const cleaned = input.trim().replace(/^rs\.?/i, "").replace(/[\s,]/g, "");
  if (cleaned === "") return { ok: true, rupees: null };
  if (!/^\d+$/.test(cleaned)) return { ok: false, reason: "format" };
  const rupees = Number(cleaned);
  if (rupees === 0) return { ok: false, reason: "zero" };
  if (!Number.isSafeInteger(rupees) || rupees > MAX_RATE_RUPEES) return { ok: false, reason: "max" };
  return { ok: true, rupees };
}

export function rupeesToPaisa(rupees: number): number {
  return rupees * PAISA_PER_RUPEE;
}

/** Whole rupees of a paisa amount as a plain string for an input ("" when not set). */
export function paisaToRupeeInput(paisa: number | null | undefined): string {
  if (paisa == null) return "";
  return String((paisa - (paisa % PAISA_PER_RUPEE)) / PAISA_PER_RUPEE);
}

/** 1500000 paisa → "Rs 15,000" (paisa shown only when there are any). */
export function formatPkr(paisa: number): string {
  const rest = Math.abs(paisa % PAISA_PER_RUPEE);
  const rupees = (paisa - (paisa % PAISA_PER_RUPEE)) / PAISA_PER_RUPEE;
  const whole = rupees.toLocaleString("en-PK");
  return rest ? `Rs ${whole}.${String(rest).padStart(2, "0")}` : `Rs ${whole}`;
}

/** Live preview while typing: "15000" → "Rs 15,000", invalid or empty → null. */
export function previewRupees(input: string): string | null {
  const parsed = parseRupees(input);
  return parsed.ok && parsed.rupees !== null ? formatPkr(rupeesToPaisa(parsed.rupees)) : null;
}

/** Short PKR for tight spots (deck stats): 500000 → "Rs 5k", 750000 → "Rs 7.5k", 50000 → "Rs 500". */
export function formatPkrCompact(paisa: number): string {
  const rupees = Math.floor(paisa / PAISA_PER_RUPEE);
  if (rupees < 1000) return `Rs ${rupees.toLocaleString("en-PK")}`;
  if (rupees < 1_000_000) {
    const k = rupees / 1000;
    return `Rs ${k < 10 ? Math.floor(k * 10) / 10 : Math.round(k)}k`;
  }
  return `Rs ${Math.floor(rupees / 100_000) / 10}M`;
}
