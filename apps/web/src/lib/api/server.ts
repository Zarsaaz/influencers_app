import "server-only";
import createClient from "openapi-fetch";
import { cookies, headers } from "next/headers";
import { redirect } from "next/navigation";
import { cache } from "react";
import { roleHome, SESSION_COOKIE, signinUrl } from "@/lib/auth/routes";
import type { paths } from "./schema";
import type {
  Application,
  ApplicationPage,
  BillingSummary,
  Campaign,
  CampaignListQuery,
  CampaignPage,
  CreatorPage,
  Deal,
  DealCounts,
  DealListQuery,
  DealPage,
  DiscoverQuery,
  Me,
  Message,
  MyApplications,
  NotificationPage,
  Options,
  PublicBrand,
  PublicCreator,
  Role,
} from "./types";

/** Server-side client: talks to the API directly (never through the public origin). */
const API_INTERNAL_URL = process.env.API_INTERNAL_URL ?? "http://localhost:8080";
const serverApi = createClient<paths>({ baseUrl: API_INTERNAL_URL });

export type MeResult =
  | { status: "ok"; me: Me }
  | { status: "signed-out" }
  /** 403 `account_suspended`: an admin suspended the account (the API ends this session as it answers). */
  | { status: "suspended" }
  | { status: "unavailable"; httpStatus: number };

/**
 * `GET /api/v1/me` for the current request, forwarding only the `dp_session` cookie.
 * Deduped per request with React `cache`, so layouts and pages can all call it.
 */
export const fetchMe = cache(async (): Promise<MeResult> => {
  const token = (await cookies()).get(SESSION_COOKIE)?.value;
  if (!token) return { status: "signed-out" };
  try {
    const { data, error, response } = await serverApi.GET("/api/v1/me", {
      headers: { cookie: `${SESSION_COOKIE}=${token}`, accept: "application/json" },
      cache: "no-store",
    });
    if (response.status === 401) return { status: "signed-out" };
    if (response.status === 403 && (error as { code?: unknown } | undefined)?.code === "account_suspended") {
      return { status: "suspended" };
    }
    if (!response.ok || !data) return { status: "unavailable", httpStatus: response.status };
    return { status: "ok", me: data };
  } catch {
    return { status: "unavailable", httpStatus: 0 };
  }
});

/** The signed-in user or null. Never throws: for public pages (landing nav, auth pages). */
export async function getMeOrNull(): Promise<Me | null> {
  const result = await fetchMe();
  return result.status === "ok" ? result.me : null;
}

/** Path + query of the current request, set by proxy.ts as `x-dp-path`. */
export async function currentPath(): Promise<string | null> {
  return (await headers()).get("x-dp-path");
}

/**
 * Guard for app layouts and pages. Signed out → /signin?next=<path>; suspended → /signin with the
 * suspended message; wrong role → the user's own home; creators who haven't onboarded →
 * /creator/onboarding. Throws (error boundary) when the API is down.
 */
export async function requireMe(opts: { role?: Role; allowIncompleteOnboarding?: boolean } = {}): Promise<Me> {
  const result = await fetchMe();
  if (result.status === "signed-out") redirect(signinUrl(await currentPath()));
  if (result.status === "suspended") redirect("/signin?error=account_suspended");
  if (result.status === "unavailable") throw new Error(`GET /me failed (${result.httpStatus})`);
  const { me } = result;
  if (opts.role && me.user.role !== opts.role) redirect(roleHome(me.user.role));
  if (me.user.role === "creator" && !me.onboarding_complete && !opts.allowIncompleteOnboarding) {
    redirect("/creator/onboarding");
  }
  return me;
}

/** Forwards only the session cookie (if any) to the API. */
async function sessionHeaders(): Promise<Record<string, string>> {
  const token = (await cookies()).get(SESSION_COOKIE)?.value;
  return token ? { cookie: `${SESSION_COOKIE}=${token}`, accept: "application/json" } : { accept: "application/json" };
}

/**
 * `GET /options` (public): niches and cities with en/ur labels, for the profile form and media kit.
 * Null when the API is unreachable; the client form then retries on its own.
 */
export async function fetchOptions(): Promise<Options | null> {
  try {
    const { data } = await serverApi.GET("/api/v1/options", { headers: { accept: "application/json" } });
    return data ?? null;
  } catch {
    return null;
  }
}

export type PublicCreatorResult =
  | { status: "ok"; creator: PublicCreator }
  | { status: "not-found" }
  | { status: "unavailable"; httpStatus: number };

/**
 * `GET /creators/{username}` with the viewer's cookie, so signed-in brands get rates.
 * Deduped per request: `generateMetadata` and the page share one call.
 */
export const fetchPublicCreator = cache(async (username: string): Promise<PublicCreatorResult> => {
  try {
    const request = async (withSession: boolean) => {
      const { data, response } = await serverApi.GET("/api/v1/creators/{username}", {
        params: { path: { username } },
        headers: withSession ? await sessionHeaders() : { accept: "application/json" },
        cache: "no-store",
      });
      return { status: response.status, data: data ?? null };
    };
    let { status, data } = await request(true);
    // A stale cookie must not hide a public page: ask again as a guest.
    if (status === 401) ({ status, data } = await request(false));
    // 404 (unknown, suspended or not onboarded) and any other 4xx read as "no creator here".
    if (status >= 400 && status < 500) return { status: "not-found" };
    if (!data) return { status: "unavailable", httpStatus: status };
    return { status: "ok", creator: data };
  } catch {
    return { status: "unavailable", httpStatus: 0 };
  }
});

export type CreatorsResult =
  | { status: "ok"; page: CreatorPage }
  /** 403 `pass_required`: a Brand Pass filter without an active pass. */
  | { status: "pass-required" }
  | { status: "unavailable"; httpStatus: number };

/**
 * `GET /creators` for the signed-in brand (cookie forwarded), so discovery and the dashboard render
 * their first results on the server. Anything but a page or `pass_required` reads as "unavailable";
 * the client query then retries and shows its own error state.
 */
export async function fetchCreators(query: DiscoverQuery): Promise<CreatorsResult> {
  try {
    const { data, error, response } = await serverApi.GET("/api/v1/creators", {
      params: { query },
      headers: await sessionHeaders(),
      cache: "no-store",
    });
    if (response.status === 403 && (error as { code?: unknown } | undefined)?.code === "pass_required") {
      return { status: "pass-required" };
    }
    if (!response.ok || !data) return { status: "unavailable", httpStatus: response.status };
    return { status: "ok", page: data };
  } catch {
    return { status: "unavailable", httpStatus: 0 };
  }
}

/**
 * `GET /billing/summary` for the signed-in user (cookie forwarded), so the billing page shows prices,
 * balance and passes without a loading flash. Null on any failure: the client query retries.
 */
export async function fetchBillingSummary(): Promise<BillingSummary | null> {
  try {
    const { data } = await serverApi.GET("/api/v1/billing/summary", {
      headers: await sessionHeaders(),
      cache: "no-store",
    });
    return data ?? null;
  } catch {
    return null;
  }
}

/**
 * `GET /deals` for the signed-in user (cookie forwarded), so deal lists render their first page on
 * the server. Null on any failure: the client query retries and shows its own error state.
 */
export async function fetchDealsPage(query: DealListQuery): Promise<DealPage | null> {
  try {
    const { data } = await serverApi.GET("/api/v1/deals", {
      params: { query },
      headers: await sessionHeaders(),
      cache: "no-store",
    });
    return data ?? null;
  } catch {
    return null;
  }
}

/** `GET /deals/counts` (tab badges) for the signed-in user. Null on any failure: the client query retries. */
export async function fetchDealCounts(): Promise<DealCounts | null> {
  try {
    const { data } = await serverApi.GET("/api/v1/deals/counts", { headers: await sessionHeaders(), cache: "no-store" });
    return data ?? null;
  } catch {
    return null;
  }
}

export type DealResult =
  | { status: "ok"; deal: Deal }
  /** Unknown id, or not one of the caller's deals (the API answers 404 to non-participants). */
  | { status: "not-found" }
  | { status: "unavailable"; httpStatus: number };

const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

/** `GET /deals/{id}` with the viewer's cookie, deduped per request (metadata and page share it). */
export const fetchDeal = cache(async (id: string): Promise<DealResult> => {
  if (!UUID.test(id)) return { status: "not-found" };
  try {
    const { data, response } = await serverApi.GET("/api/v1/deals/{id}", {
      params: { path: { id } },
      headers: await sessionHeaders(),
      cache: "no-store",
    });
    if (response.status === 404 || response.status === 422 || response.status === 400) return { status: "not-found" };
    if (!response.ok || !data) return { status: "unavailable", httpStatus: response.status };
    return { status: "ok", deal: data };
  } catch {
    return { status: "unavailable", httpStatus: 0 };
  }
});

/**
 * The deal's chat so far (every page, like the client's first fetch), so the deal room paints its
 * messages with the page instead of a skeleton. Null on any failure: the client then fetches them.
 */
export async function fetchDealMessages(id: string): Promise<Message[] | null> {
  if (!UUID.test(id)) return null;
  try {
    const items: Message[] = [];
    let after: string | undefined;
    for (let round = 0; round < 20; round++) {
      const { data } = await serverApi.GET("/api/v1/deals/{id}/messages", {
        params: { path: { id }, query: after ? { after, limit: 100 } : { limit: 100 } },
        headers: await sessionHeaders(),
        cache: "no-store",
      });
      if (!data) return null;
      items.push(...data.items);
      const last = data.items[data.items.length - 1];
      if (!data.has_more || !last) break;
      after = last.id;
    }
    return items;
  } catch {
    return null;
  }
}

/** `GET /notifications` (first page, everything) for the signed-in user. Null on any failure. */
export async function fetchNotificationsPage(perPage: number): Promise<NotificationPage | null> {
  try {
    const { data } = await serverApi.GET("/api/v1/notifications", {
      params: { query: { page: 1, per_page: perPage } },
      headers: await sessionHeaders(),
      cache: "no-store",
    });
    return data ?? null;
  } catch {
    return null;
  }
}

export type BrandResult =
  | { status: "ok"; brand: PublicBrand }
  /** Unknown id, not a brand, or a suspended or deleted brand. */
  | { status: "not-found" }
  | { status: "unavailable"; httpStatus: number };

/** `GET /brands/{id}` with the viewer's cookie, deduped per request (metadata and page share it). */
export const fetchBrand = cache(async (id: string): Promise<BrandResult> => {
  if (!UUID.test(id)) return { status: "not-found" };
  try {
    const { data, response } = await serverApi.GET("/api/v1/brands/{id}", {
      params: { path: { id } },
      headers: await sessionHeaders(),
      cache: "no-store",
    });
    if (response.status === 404 || response.status === 400 || response.status === 422) return { status: "not-found" };
    if (!response.ok || !data) return { status: "unavailable", httpStatus: response.status };
    return { status: "ok", brand: data };
  } catch {
    return { status: "unavailable", httpStatus: 0 };
  }
});

/**
 * `GET /campaigns` for the signed-in user (creators: open campaigns; brands: their own), so the lists
 * render their first page on the server. Null on any failure: the client query retries.
 */
export async function fetchCampaignsPage(query: CampaignListQuery): Promise<CampaignPage | null> {
  try {
    const { data } = await serverApi.GET("/api/v1/campaigns", {
      params: { query },
      headers: await sessionHeaders(),
      cache: "no-store",
    });
    return data ?? null;
  } catch {
    return null;
  }
}

export type CampaignResult =
  | { status: "ok"; campaign: Campaign }
  /** Unknown id, another brand's campaign, or (creators) one that closed before they applied. */
  | { status: "not-found" }
  | { status: "unavailable"; httpStatus: number };

/** `GET /campaigns/{id}` with the viewer's cookie, deduped per request (metadata and page share it). */
export const fetchCampaign = cache(async (id: string): Promise<CampaignResult> => {
  if (!UUID.test(id)) return { status: "not-found" };
  try {
    const { data, response } = await serverApi.GET("/api/v1/campaigns/{id}", {
      params: { path: { id } },
      headers: await sessionHeaders(),
      cache: "no-store",
    });
    if (response.status === 404 || response.status === 400 || response.status === 422) return { status: "not-found" };
    if (!response.ok || !data) return { status: "unavailable", httpStatus: response.status };
    return { status: "ok", campaign: data };
  } catch {
    return { status: "unavailable", httpStatus: 0 };
  }
});

/** One page of a campaign's applications (its brand), comma-separated `status`. Null on any failure. */
export async function fetchApplicationsPage(
  campaignId: string,
  query: { status?: string; page?: number; per_page?: number },
): Promise<ApplicationPage | null> {
  if (!UUID.test(campaignId)) return null;
  try {
    const { data } = await serverApi.GET("/api/v1/campaigns/{id}/applications", {
      params: { path: { id: campaignId }, query },
      headers: await sessionHeaders(),
      cache: "no-store",
    });
    return data ?? null;
  } catch {
    return null;
  }
}

/**
 * `GET /applications/{id}` for the campaign's brand (cookie forwarded). Null when it is unknown, not
 * theirs, or on any failure; the offer page then shows the way back to the campaign.
 */
export async function fetchApplication(id: string): Promise<Application | null> {
  if (!UUID.test(id)) return null;
  try {
    const { data } = await serverApi.GET("/api/v1/applications/{id}", {
      params: { path: { id } },
      headers: await sessionHeaders(),
      cache: "no-store",
    });
    return data ?? null;
  } catch {
    return null;
  }
}

/** `GET /me/applications` (creators): one page plus this month's quota. Null on any failure. */
export async function fetchMyApplications(query: { page?: number; per_page?: number }): Promise<MyApplications | null> {
  try {
    const { data } = await serverApi.GET("/api/v1/me/applications", {
      params: { query },
      headers: await sessionHeaders(),
      cache: "no-store",
    });
    return data ?? null;
  } catch {
    return null;
  }
}
