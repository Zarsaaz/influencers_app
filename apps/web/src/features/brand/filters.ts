/**
 * Discovery filters (SPEC §9 `GET /creators`) and their URL form. Framework-free: the server page
 * parses `searchParams` with it for the first render, the client parses `useSearchParams()`.
 * Values are kept as the strings the URL and the API use; anything malformed is dropped, so a
 * hand-edited link never turns into a 422.
 */
import type { DiscoverQuery } from "@/lib/api/types";

export const SORTS = ["realness", "followers", "er", "newest"] as const;
export type Sort = (typeof SORTS)[number];

/** Cards per page in the grid (the API allows up to 50). */
export const GRID_PER_PAGE = 12;
/** Cards fetched per batch in swipe mode. */
export const DECK_PER_PAGE = 10;

export const FOLLOWER_MIN_PRESETS = [2_000, 5_000, 10_000, 20_000, 50_000] as const;
export const FOLLOWER_MAX_PRESETS = [5_000, 10_000, 20_000, 50_000, 100_000] as const;
/** Minimum engagement rate presets, in percent (Brand Pass). */
export const ER_PRESETS = [2, 3, 4, 5, 8] as const;
/** Minimum Real-ness presets (Brand Pass). */
export const REALNESS_PRESETS = [50, 60, 70, 80, 90] as const;

const MAX_FOLLOWERS = 1_000_000_000;
const MAX_PAGE = 1_000;
export const QUERY_MAX = 100;

export type Filters = {
  q: string;
  niche: string;
  city: string;
  min_followers: string;
  max_followers: string;
  min_er: string;
  min_realness: string;
  paid_only: boolean;
  sort: Sort;
  page: number;
};

export const EMPTY_FILTERS: Filters = {
  q: "",
  niche: "",
  city: "",
  min_followers: "",
  max_followers: "",
  min_er: "",
  min_realness: "",
  paid_only: false,
  sort: "realness",
  page: 1,
};

type Getter = (key: string) => string | null | undefined;

const KEY_RE = /^[a-z][a-z0-9_]{0,39}$/;

function key(raw: string | null | undefined): string {
  const v = raw?.trim().toLowerCase() ?? "";
  return KEY_RE.test(v) ? v : "";
}

function wholeNumber(raw: string | null | undefined, max: number): string {
  const v = raw?.trim() ?? "";
  if (!/^\d{1,10}$/.test(v)) return "";
  const n = Number(v);
  return n <= max ? String(n) : "";
}

function percent(raw: string | null | undefined): string {
  const v = raw?.trim() ?? "";
  if (!/^\d{1,3}(\.\d{1,2})?$/.test(v)) return "";
  const n = Number(v);
  return n >= 0 && n <= 100 ? String(n) : "";
}

/** Reads filters from anything with a `get` (URLSearchParams, or a wrapper over page `searchParams`). */
export function parseFilters(get: Getter): Filters {
  const sortRaw = get("sort")?.trim().toLowerCase() ?? "";
  const pageRaw = Number(get("page") ?? "1");
  let min = wholeNumber(get("min_followers"), MAX_FOLLOWERS);
  let max = wholeNumber(get("max_followers"), MAX_FOLLOWERS);
  // A reversed range would be a 422: drop the upper bound instead.
  if (min && max && Number(min) > Number(max)) max = "";
  if (min === "0") min = "";
  return {
    q: (get("q") ?? "").replace(/\s+/g, " ").trim().slice(0, QUERY_MAX),
    niche: key(get("niche")),
    city: key(get("city")),
    min_followers: min,
    max_followers: max,
    min_er: percent(get("min_er")),
    min_realness: wholeNumber(get("min_realness"), 100),
    // "on" is what the no-JS form's checkbox submits.
    paid_only: get("paid_only") === "true" || get("paid_only") === "on",
    sort: (SORTS as readonly string[]).includes(sortRaw) ? (sortRaw as Sort) : "realness",
    page: Number.isInteger(pageRaw) && pageRaw >= 1 && pageRaw <= MAX_PAGE ? pageRaw : 1,
  };
}

/** The URL query for these filters, leaving out defaults (so `/brand/discover` stays clean). */
export function filtersToParams(f: Filters, opts: { page?: boolean } = {}): URLSearchParams {
  const p = new URLSearchParams();
  if (f.q) p.set("q", f.q);
  if (f.niche) p.set("niche", f.niche);
  if (f.city) p.set("city", f.city);
  if (f.min_followers) p.set("min_followers", f.min_followers);
  if (f.max_followers) p.set("max_followers", f.max_followers);
  if (f.min_er) p.set("min_er", f.min_er);
  if (f.min_realness) p.set("min_realness", f.min_realness);
  if (f.paid_only) p.set("paid_only", "true");
  if (f.sort !== "realness") p.set("sort", f.sort);
  if (opts.page !== false && f.page > 1) p.set("page", String(f.page));
  return p;
}

/** `GET /creators` query for these filters. */
export function toQuery(f: Filters, perPage: number, page = f.page): DiscoverQuery {
  const q: DiscoverQuery = { sort: f.sort, page, per_page: perPage };
  if (f.q) q.q = f.q;
  if (f.niche) q.niche = f.niche;
  if (f.city) q.city = f.city;
  if (f.min_followers) q.min_followers = Number(f.min_followers);
  if (f.max_followers) q.max_followers = Number(f.max_followers);
  if (f.min_er) q.min_er = Number(f.min_er);
  if (f.min_realness) q.min_realness = Number(f.min_realness);
  // Off means "no filter", not `paid_only=false` (which the API reads as "barter only").
  if (f.paid_only) q.paid_only = true;
  return q;
}

/** Everything "Clear filters" resets (the sort order stays). */
export const CLEARED: Partial<Filters> = {
  q: "",
  niche: "",
  city: "",
  min_followers: "",
  max_followers: "",
  min_er: "",
  min_realness: "",
  paid_only: false,
  page: 1,
};

/** Filters that narrow the results (search and sort don't count), for the "Filters (n)" button. */
export function activeFilterCount(f: Filters): number {
  return [f.niche, f.city, f.min_followers, f.max_followers, f.min_er, f.min_realness, f.paid_only].filter(Boolean)
    .length;
}

/** Whether a Brand Pass filter is set (SPEC §6: `min_er`, `min_realness`). */
export function usesPassFilters(f: Filters): boolean {
  return Boolean(f.min_er || f.min_realness);
}

/** A stable identity for "the same search" (everything but the page), e.g. for the swipe position. */
export function searchKey(f: Filters): string {
  return filtersToParams(f, { page: false }).toString();
}

/** Dashboard "Recommended creators": the six highest Real-ness creators (SPEC §12). */
export const RECOMMENDED_QUERY: DiscoverQuery = { sort: "realness", page: 1, per_page: 6 };

/** sessionStorage: the last discovery search, so "Back to Discover" returns to the same results. */
export const LAST_SEARCH_KEY = "dp.discover.last";
/** sessionStorage: where the swipe deck was, per search. */
export const DECK_POSITION_KEY = "dp.discover.deck";
