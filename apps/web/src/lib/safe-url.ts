/**
 * Returns `url` only when it is an absolute http(s) URL, else `null`.
 *
 * Use it for every `href` built from API data (brand websites, Instagram
 * permalinks, provider redirect URLs). The API already validates these, but a
 * `javascript:` or `data:` URL must never reach an anchor even if a bad value
 * slips into the database some other way.
 */
export function safeExternalHref(url: string | null | undefined): string | null {
  if (!url) return null;
  try {
    const parsed = new URL(url);
    return parsed.protocol === "https:" || parsed.protocol === "http:" ? parsed.href : null;
  } catch {
    return null;
  }
}
