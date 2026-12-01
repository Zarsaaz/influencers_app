/**
 * Deal list tabs and paging. No "use client": server pages (first page render) and client lists
 * share these.
 */
import type { DealStatus } from "@/lib/api/types";

/**
 * Status groups behind the list tabs (SPEC §4). `disputed` waits on an admin, so it stays active.
 * Sent to `GET /deals?status=` comma-separated.
 */
export const DEAL_GROUPS = {
  offers: ["offered"],
  active: ["accepted", "submitted", "approved", "paid", "disputed"],
  closed: ["completed", "declined", "withdrawn", "cancelled", "expired"],
} as const satisfies Record<string, readonly DealStatus[]>;

export type DealGroup = keyof typeof DEAL_GROUPS;
export const DEAL_GROUP_IDS = Object.keys(DEAL_GROUPS) as DealGroup[];

export function groupOf(status: DealStatus): DealGroup {
  return DEAL_GROUP_IDS.find((g) => (DEAL_GROUPS[g] as readonly string[]).includes(status)) ?? "closed";
}

/** `?tab=` → a group (Offers when missing or unknown). */
export function parseGroup(value: string | undefined): DealGroup {
  return DEAL_GROUP_IDS.includes(value as DealGroup) ? (value as DealGroup) : "offers";
}

export function groupStatusParam(group: DealGroup): string {
  return DEAL_GROUPS[group].join(",");
}

export const DEALS_PER_PAGE = 20;

/** Deals per dashboard panel. */
export const PREVIEW_LIMIT = 4;
