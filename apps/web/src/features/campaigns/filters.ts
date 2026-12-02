/**
 * Campaign browse filters (SPEC §9 `GET /campaigns`) and their URL form, plus the tab names of the
 * campaign pages. Framework-free: server pages parse `searchParams` with it for the first render,
 * client views parse `useSearchParams()`. Anything malformed is dropped, so a hand-edited link never
 * turns into a 422.
 */
import type { ApplicationStatus, CampaignListQuery } from "@/lib/api/types";

export const CAMPAIGN_SORTS = ["newest", "deadline"] as const;
export type CampaignSort = (typeof CAMPAIGN_SORTS)[number];

/** Campaign cards per page (the API allows up to 50). */
export const CAMPAIGNS_PER_PAGE = 12;
export const QUERY_MAX = 100;
const MAX_PAGE = 1_000;
const KEY_RE = /^[a-z][a-z0-9_]{0,39}$/;

export type CampaignFilters = {
  q: string;
  niche: string;
  city: string;
  sort: CampaignSort;
  page: number;
};

type Getter = (key: string) => string | null | undefined;

function key(raw: string | null | undefined): string {
  const v = raw?.trim().toLowerCase() ?? "";
  return KEY_RE.test(v) ? v : "";
}

export function parsePageParam(raw: string | null | undefined): number {
  const n = Number(raw ?? "1");
  return Number.isInteger(n) && n >= 1 && n <= MAX_PAGE ? n : 1;
}

export function parseCampaignFilters(get: Getter): CampaignFilters {
  const sort = get("sort")?.trim().toLowerCase() ?? "";
  return {
    q: (get("q") ?? "").replace(/\s+/g, " ").trim().slice(0, QUERY_MAX),
    niche: key(get("niche")),
    city: key(get("city")),
    sort: (CAMPAIGN_SORTS as readonly string[]).includes(sort) ? (sort as CampaignSort) : "newest",
    page: parsePageParam(get("page")),
  };
}

/** URL query for the filters, leaving out defaults. */
export function campaignFiltersToParams(f: CampaignFilters): URLSearchParams {
  const p = new URLSearchParams();
  if (f.q) p.set("q", f.q);
  if (f.niche) p.set("niche", f.niche);
  if (f.city) p.set("city", f.city);
  if (f.sort !== "newest") p.set("sort", f.sort);
  if (f.page > 1) p.set("page", String(f.page));
  return p;
}

/** `GET /campaigns` query for the filters. */
export function campaignQuery(f: CampaignFilters, perPage = CAMPAIGNS_PER_PAGE): CampaignListQuery {
  const q: CampaignListQuery = { sort: f.sort, page: f.page, per_page: perPage };
  if (f.q) q.q = f.q;
  if (f.niche) q.niche = f.niche;
  if (f.city) q.city = f.city;
  return q;
}

export function hasCampaignFilters(f: CampaignFilters): boolean {
  return Boolean(f.q || f.niche || f.city);
}

/** Creator page tabs: open campaigns, or the creator's own applications. */
export const CREATOR_TABS = ["browse", "applications"] as const;
export type CreatorTab = (typeof CREATOR_TABS)[number];

export function parseCreatorTab(value: string | null | undefined): CreatorTab {
  return value === "applications" ? "applications" : "browse";
}

/** Brand-side applicant tabs, in the order a brand works through them. */
export const APPLICANT_TABS = ["pending", "shortlisted", "converted", "rejected"] as const satisfies readonly ApplicationStatus[];

export function parseApplicantTab(value: string | null | undefined): ApplicationStatus {
  return (APPLICANT_TABS as readonly string[]).includes(value ?? "") ? (value as ApplicationStatus) : "pending";
}

/** The brand's campaign list per page. */
export const BRAND_CAMPAIGNS_PER_PAGE = 20;

/** The brand's campaign list filter (`GET /campaigns?status=`, brands only); "all" sends no status. */
export const BRAND_CAMPAIGN_STATUSES = ["all", "open", "closed"] as const;
export type BrandCampaignStatus = (typeof BRAND_CAMPAIGN_STATUSES)[number];

export function parseBrandCampaignStatus(raw: string | null | undefined): BrandCampaignStatus {
  const v = raw?.trim().toLowerCase() ?? "";
  return (BRAND_CAMPAIGN_STATUSES as readonly string[]).includes(v) ? (v as BrandCampaignStatus) : "all";
}

/** The list query for one page of the brand's campaigns. */
export function brandCampaignsQuery(page: number, status: BrandCampaignStatus): CampaignListQuery {
  return status === "all" ? { page, per_page: BRAND_CAMPAIGNS_PER_PAGE } : { page, per_page: BRAND_CAMPAIGNS_PER_PAGE, status };
}
/** Applications per brand-side tab page. */
export const APPLICATIONS_PER_PAGE = 20;
/** The creator's applications per page (page 1 also carries the quota). */
export const MY_APPLICATIONS_PER_PAGE = 20;
