/**
 * Unique values per run, so reruns never collide with users, deals or campaigns from earlier runs.
 * `RUN` is fixed per worker process; the counter keeps values unique inside one run.
 */
const RUN = `${Date.now().toString(36)}${Math.random().toString(36).slice(2, 6)}`;
let counter = 0;

function next(): string {
  counter += 1;
  return `${RUN}${counter}`;
}

/** A short unique token for titles and messages, e.g. `e2e-offer-mi3k2x9a4b1`. */
export function uniqueTag(tag: string): string {
  return `e2e-${tag}-${next()}`;
}

/** A fresh mailbox that Mailpit catches (the API never delivers mail outside the local SMTP). */
export function uniqueEmail(tag: string): string {
  return `e2e-${tag}-${next()}@example.com`;
}

/** An Instagram-shaped username: letters, digits and underscores, at most 30 characters. */
export function uniqueUsername(tag: string): string {
  return `e2e_${tag}_${next()}`.slice(0, 30);
}

/** A password that passes the API's rules (10 to 128 characters, not a common password). */
export function uniquePassword(): string {
  return `E2e-pass-${next()}-Zq`;
}

/** An Instagram post permalink the mock provider accepts (`/p/{code}/`, code of 5 to 64 characters). */
export function instagramPostUrl(): string {
  const code = `E2e${next()}`.replace(/[^A-Za-z0-9_-]/g, "").slice(0, 40);
  return `https://www.instagram.com/p/${code}/`;
}

/** `YYYY-MM-DD` in Asia/Karachi (UTC+5, no DST), `days` from today. Offer and campaign dates are Karachi dates. */
export function karachiDate(days: number): string {
  const now = new Date(Date.now() + 5 * 60 * 60 * 1000);
  now.setUTCDate(now.getUTCDate() + days);
  return now.toISOString().slice(0, 10);
}
