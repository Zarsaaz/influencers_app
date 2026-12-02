/**
 * Number and date formatting for stats. Locale-neutral digits ("en-PK" grouping) in both languages:
 * Roman Urdu readers use the same Latin numerals.
 */

/** 18400 → "18,400". */
export function formatCount(n: number): string {
  return Math.round(n).toLocaleString("en-PK");
}

/** 18400 → "18.4k", 1250000 → "1.3M". Under 10,000 stays in full. */
export function formatCompact(n: number): string {
  const abs = Math.abs(n);
  if (abs < 10_000) return formatCount(n);
  if (abs < 1_000_000) {
    const k = n / 1000;
    return `${abs < 100_000 ? Math.round(k * 10) / 10 : Math.round(k)}k`;
  }
  return `${Math.round((n / 1_000_000) * 10) / 10}M`;
}

/** Engagement rate (already a percentage, e.g. 4.256) → "4.26%". */
export function formatPercent(value: number, digits = 2): string {
  const factor = 10 ** digits;
  return `${(Math.round(value * factor) / factor).toLocaleString("en-PK", { maximumFractionDigits: digits })}%`;
}

/** Signed change: +320, -12 → "+320", "-12" (with the real minus sign). */
export function formatSigned(n: number, format: (v: number) => string = formatCount): string {
  if (n === 0) return format(0);
  return n > 0 ? `+${format(n)}` : `−${format(-n)}`;
}

const MONTHS_EN = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/** "2026-11-30" (a calendar date) → "30 Nov". Parsed by hand, so no time zone can shift the day. */
export function formatDay(isoDate: string, withYear = false): string {
  const [y, m, d] = isoDate.slice(0, 10).split("-").map(Number);
  if (!y || !m || !d) return isoDate;
  return withYear ? `${d} ${MONTHS_EN[m - 1]} ${y}` : `${d} ${MONTHS_EN[m - 1]}`;
}

/** "2026-12" (a calendar month) → "Dec", or "Dec 2026" with the year. */
export function formatMonth(isoMonth: string, withYear = false): string {
  const [y, m] = isoMonth.slice(0, 7).split("-").map(Number);
  if (!y || !m || m < 1 || m > 12) return isoMonth;
  return withYear ? `${MONTHS_EN[m - 1]} ${y}` : `${MONTHS_EN[m - 1]}`;
}

export type RelativeUnits = {
  justNow: string;
  minutes: string;
  hours: string;
  days: string;
};

/** "{n} min ago" style, from copy templates (Roman Urdu has no Intl locale). */
export function formatRelative(iso: string, units: RelativeUnits, now = Date.now()): string {
  const then = Date.parse(iso);
  if (Number.isNaN(then)) return "";
  const minutes = Math.max(0, Math.floor((now - then) / 60_000));
  if (minutes < 1) return units.justNow;
  if (minutes < 60) return units.minutes.replace("{n}", String(minutes));
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return units.hours.replace("{n}", String(hours));
  return units.days.replace("{n}", String(Math.floor(hours / 24)));
}

const KARACHI_DATE = new Intl.DateTimeFormat("en-GB", {
  day: "numeric",
  month: "short",
  year: "numeric",
  timeZone: "Asia/Karachi",
});

/** A timestamp as its Asia/Karachi calendar day: "2026-12-31T20:00:00Z" → "1 Jan 2027". Same on server and client. */
export function formatKarachiDate(iso: string): string {
  const at = Date.parse(iso);
  return Number.isNaN(at) ? "" : KARACHI_DATE.format(at);
}

const KARACHI_TIME = new Intl.DateTimeFormat("en-GB", {
  hour: "2-digit",
  minute: "2-digit",
  hourCycle: "h23",
  timeZone: "Asia/Karachi",
});

/** A timestamp's Asia/Karachi wall-clock time: "2026-12-02T09:05:00Z" → "14:05". */
export function formatKarachiTime(iso: string): string {
  const at = Date.parse(iso);
  return Number.isNaN(at) ? "" : KARACHI_TIME.format(at);
}
