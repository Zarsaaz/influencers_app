import { expect, type APIRequestContext, type APIResponse, type Page } from "@playwright/test";
import { BASE_URL } from "./env";

/** The parts of `GET /api/v1/me` the suite reads. */
export type Me = {
  user: { id: string; role: "brand" | "creator" | "admin"; email: string | null; email_verified_at: string | null; status: string };
  brand_profile: { brand_name: string } | null;
  creator_profile: { display_name: string } | null;
  wallet: { sparks: number };
  passes: { kind: "brand_pass" | "creator_pass"; ends_at: string }[];
  onboarding_complete: boolean;
};

export type LedgerEntry = { delta: number; reason: string; ref_id: string | null; ref_type: string | null };
export type JobReport = { job: string; ran: boolean; processed: number; failed: number; note: string | null };

/**
 * Every state-changing `/api/v1/*` request must carry an `Origin` equal to the API's
 * `APP_BASE_URL` (CSRF check, SPEC §2). The website under test is that origin.
 */
const WRITE_HEADERS = { Origin: BASE_URL };

async function describe(response: APIResponse): Promise<string> {
  return `${response.url()} -> ${response.status()} ${await response.text().catch(() => "")}`;
}

/**
 * A small client for the API, sharing the page's cookies (`page.request` uses the browser context's
 * cookie jar), so calls run as whoever is signed in on that page. Goes through the website's
 * `/api/*` rewrite like the browser does.
 */
export function apiAs(page: Page) {
  return apiWith(page.request);
}

export function apiWith(request: APIRequestContext) {
  return {
    async me(): Promise<Me> {
      const response = await request.get("/api/v1/me");
      expect(response.status(), await describe(response)).toBe(200);
      return (await response.json()) as Me;
    },

    async ledger(): Promise<LedgerEntry[]> {
      const response = await request.get("/api/v1/billing/ledger", { params: { per_page: 10 } });
      expect(response.status(), await describe(response)).toBe(200);
      return ((await response.json()) as { items: LedgerEntry[] }).items;
    },

    /** Dev only: `POST /dev/deals/{id}/force-expire` puts an open offer past its `expires_at`. */
    async forceExpire(dealId: string): Promise<void> {
      const response = await request.post(`/api/v1/dev/deals/${dealId}/force-expire`, { headers: WRITE_HEADERS });
      expect(response.status(), await describe(response)).toBe(204);
    },

    /** Dev only: `POST /dev/jobs/{job}/run` runs a background job now (under its advisory lock). */
    async runJob(job: "expire_offers" | "payment_reminders" | "instagram_sync" | "pass_reminders"): Promise<JobReport> {
      const response = await request.post(`/api/v1/dev/jobs/${job}/run`, { headers: WRITE_HEADERS });
      expect(response.status(), await describe(response)).toBe(200);
      return (await response.json()) as JobReport;
    },
  };
}
