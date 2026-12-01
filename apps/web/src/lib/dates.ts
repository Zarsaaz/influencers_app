/**
 * Calendar dates (`YYYY-MM-DD`) in Asia/Karachi, the zone deal deadlines and payment dates live in
 * (SPEC §0). Arithmetic runs on UTC midnights, so no local time zone or DST can shift a day.
 */

const KARACHI_ISO = new Intl.DateTimeFormat("en-CA", {
  timeZone: "Asia/Karachi",
  year: "numeric",
  month: "2-digit",
  day: "2-digit",
});

/** Today in Pakistan, e.g. "2026-12-02". */
export function karachiToday(now: number = Date.now()): string {
  return KARACHI_ISO.format(now);
}

const ISO_DATE = /^(\d{4})-(\d{2})-(\d{2})$/;

/** "2026-12-30" + 5 → "2027-01-04". Invalid input comes back unchanged. */
export function addDays(isoDate: string, days: number): string {
  const m = ISO_DATE.exec(isoDate);
  if (!m) return isoDate;
  const at = Date.UTC(Number(m[1]), Number(m[2]) - 1, Number(m[3]) + days);
  return new Date(at).toISOString().slice(0, 10);
}

/** A real calendar date in `YYYY-MM-DD` form (rejects "2026-02-31"). */
export function isIsoDate(value: string): boolean {
  const m = ISO_DATE.exec(value);
  if (!m) return false;
  return addDays(value, 0) === value;
}
