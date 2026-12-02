/**
 * TanStack Query keys for campaigns and applications (C7). Framework-free, so the deals API (an
 * offer sent from an application) can refresh campaign data without importing the campaign hooks.
 */
export const campaignKeys = {
  all: ["campaigns"] as const,
  lists: ["campaigns", "list"] as const,
  list: (query: object) => ["campaigns", "list", query] as const,
  detail: (id: string) => ["campaigns", "detail", id] as const,
  /** Applications on one campaign (the brand's view). */
  applicationsOf: (campaignId: string) => ["campaigns", "applications", campaignId] as const,
  applications: (campaignId: string, status: string, page: number) =>
    ["campaigns", "applications", campaignId, status, page] as const,
  /** The creator's own applications and quota (`GET /me/applications`). */
  mine: ["campaigns", "mine"] as const,
  minePage: (page: number, perPage: number) => ["campaigns", "mine", page, perPage] as const,
};
