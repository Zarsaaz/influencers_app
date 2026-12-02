import { formatDay, formatKarachiDate, formatKarachiTime, formatPercent } from "@/lib/numbers";

/** Bucket keys are calendar days ("2026-12-01", Asia/Karachi) or hour starts (ISO timestamps). */
function isDayKey(key: string): boolean {
  return /^\d{4}-\d{2}-\d{2}$/.test(key);
}

const KARACHI_DAY_MONTH = new Intl.DateTimeFormat("en-GB", { day: "numeric", month: "short", timeZone: "Asia/Karachi" });

/**
 * Short axis label: "1 Dec" for days (calendar keys, or instants with `per = "day"`), "14:00" for
 * hours, with the day in front when the range spans several days.
 */
export function bucketTick(key: string, per: "hour" | "day" = "day", spansDays = true): string {
  if (isDayKey(key)) return formatDay(key);
  const at = Date.parse(key);
  if (Number.isNaN(at)) return key;
  if (per === "day") return KARACHI_DAY_MONTH.format(at);
  return spansDays ? `${KARACHI_DAY_MONTH.format(at)} ${formatKarachiTime(key)}` : formatKarachiTime(key);
}

/** Full label for readouts and tables: "1 Dec 2026", or "1 Dec 2026, 14:00" for hours. */
export function bucketLong(key: string, per: "hour" | "day" = "day"): string {
  if (isDayKey(key)) return formatDay(key, true);
  return per === "day" ? formatKarachiDate(key) : `${formatKarachiDate(key)}, ${formatKarachiTime(key)}`;
}

/** A timestamp as a short Asia/Karachi stamp for dense rows: "2 Dec 08:05". */
export function shortStamp(iso: string): string {
  const at = Date.parse(iso);
  return Number.isNaN(at) ? "" : `${KARACHI_DAY_MONTH.format(at)} ${formatKarachiTime(iso)}`;
}

/** A 0..1 ratio as "12.5%" (null → "-"). */
export function ratio(value: number | null | undefined, digits = 1): string {
  if (value === null || value === undefined || Number.isNaN(value)) return "-";
  return formatPercent(value * 100, digits);
}

/** Milliseconds: "38 ms", "1.2 s". */
export function ms(value: number | null | undefined): string {
  if (value === null || value === undefined) return "-";
  if (value < 1000) return `${Math.round(value)} ms`;
  return `${(Math.round(value / 100) / 10).toLocaleString("en-PK")} s`;
}

/**
 * The API reports p95 as the upper bound of its latency bucket (50, 100, 250, 500, 1000, 2500 ms;
 * 2501 means slower than 2.5 s): "≤ 250 ms", "> 2.5 s".
 */
export function p95(value: number | null | undefined): string {
  if (value === null || value === undefined) return "-";
  return value > 2500 ? "> 2.5 s" : `≤ ${ms(value)}`;
}

/** Uptime from seconds, two units at most: "3d 4h", "5h 12m", "15m". */
export function uptime(seconds: number): string {
  const s = Math.max(0, Math.floor(seconds));
  const d = Math.floor(s / 86_400);
  const h = Math.floor((s % 86_400) / 3600);
  const m = Math.floor((s % 3600) / 60);
  if (d) return `${d}d ${h}h`;
  if (h) return `${h}h ${m}m`;
  return `${m}m`;
}
