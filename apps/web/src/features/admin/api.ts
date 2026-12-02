"use client";

import { keepPreviousData, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { api, unwrap } from "@/lib/api/client";
import type {
  AdminDealQuery,
  AdminUserQuery,
  AuditQuery,
  DisputeResolution,
  OrderStatus,
  ReportResolution,
  ReportStatus,
  SparksAdjustment,
} from "@/lib/api/types";

/** Rows per admin table page (the API allows up to 50). */
export const ADMIN_PER_PAGE = 20;

export const adminKeys = {
  all: ["admin"] as const,
  stats: ["admin", "stats"] as const,
  users: (query: AdminUserQuery) => ["admin", "users", query] as const,
  user: (id: string) => ["admin", "user", id] as const,
  reports: (status: ReportStatus, page: number) => ["admin", "reports", status, page] as const,
  orders: (status: OrderStatus | "", page: number, userId: string) => ["admin", "orders", status, page, userId] as const,
  deals: (query: AdminDealQuery) => ["admin", "deals", query] as const,
  deal: (id: string) => ["admin", "deal", id] as const,
  audit: (query: AuditQuery) => ["admin", "audit", query] as const,
};

/**
 * `GET /admin/stats`: platform totals, refreshed every minute while a page uses them (the overview,
 * and the admin sidebar's queue counts). `enabled` is false for everyone but admins.
 */
export function useAdminStats(enabled = true) {
  return useQuery({
    queryKey: adminKeys.stats,
    queryFn: () => unwrap(api.GET("/api/v1/admin/stats")),
    refetchInterval: 60_000,
    enabled,
  });
}

/** `GET /admin/users?q&role&status&verified&page`, newest first. */
export function useAdminUsers(query: AdminUserQuery) {
  return useQuery({
    queryKey: adminKeys.users(query),
    queryFn: () => unwrap(api.GET("/api/v1/admin/users", { params: { query: { per_page: ADMIN_PER_PAGE, ...query } } })),
    placeholderData: keepPreviousData,
  });
}

/** `GET /admin/users/{id}`: one account in full. */
export function useAdminUser(id: string, enabled = true) {
  return useQuery({
    queryKey: adminKeys.user(id),
    queryFn: () => unwrap(api.GET("/api/v1/admin/users/{id}", { params: { path: { id } } })),
    enabled,
  });
}

/** `GET /admin/reports?status&page`. */
export function useAdminReports(status: ReportStatus, page: number) {
  return useQuery({
    queryKey: adminKeys.reports(status, page),
    queryFn: () =>
      unwrap(
        api.GET("/api/v1/admin/reports", {
          params: { query: { status, page, per_page: ADMIN_PER_PAGE } },
        }),
      ),
    placeholderData: keepPreviousData,
  });
}

/** `GET /admin/orders?status&user_id&page`, newest first; an empty status lists every order, an empty user everyone's. */
export function useAdminOrders(status: OrderStatus | "", page: number, userId = "") {
  return useQuery({
    queryKey: adminKeys.orders(status, page, userId),
    queryFn: () =>
      unwrap(
        api.GET("/api/v1/admin/orders", {
          params: {
            query: { ...(status ? { status } : {}), ...(userId ? { user_id: userId } : {}), page, per_page: ADMIN_PER_PAGE },
          },
        }),
      ),
    placeholderData: keepPreviousData,
  });
}

/** `GET /admin/deals?status&q&page`. */
export function useAdminDeals(query: AdminDealQuery) {
  return useQuery({
    queryKey: adminKeys.deals(query),
    queryFn: () => unwrap(api.GET("/api/v1/admin/deals", { params: { query: { per_page: ADMIN_PER_PAGE, ...query } } })),
    placeholderData: keepPreviousData,
  });
}

/** `GET /admin/deals/{id}`: the deal (as its brand sees it, without actions), its reports and chat size. */
export function useAdminDeal(id: string, enabled = true) {
  return useQuery({
    queryKey: adminKeys.deal(id),
    queryFn: () => unwrap(api.GET("/api/v1/admin/deals/{id}", { params: { path: { id } } })),
    enabled,
  });
}

/** `GET /admin/audit?actor&action&page`, newest first. */
export function useAdminAudit(query: AuditQuery) {
  return useQuery({
    queryKey: adminKeys.audit(query),
    queryFn: () => unwrap(api.GET("/api/v1/admin/audit", { params: { query: { per_page: ADMIN_PER_PAGE, ...query } } })),
    placeholderData: keepPreviousData,
  });
}

/**
 * Admin writes never update the cache optimistically: after every attempt (also a 409, when another
 * admin got there first) everything under `["admin"]` refetches, so lists, details, the overview
 * and the audit log all show what the server now says.
 */
function useAdminMutation<V, R>(run: (vars: V) => Promise<R>) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: run,
    onSettled: () => queryClient.invalidateQueries({ queryKey: adminKeys.all }),
  });
}

/** `POST /admin/users/{id}/suspend {reason}`: revokes every session at once. */
export function useSuspendUser(id: string) {
  return useAdminMutation((reason: string) =>
    unwrap(api.POST("/api/v1/admin/users/{id}/suspend", { params: { path: { id } }, body: { reason } })),
  );
}

/** `POST /admin/users/{id}/unsuspend`. */
export function useUnsuspendUser(id: string) {
  return useAdminMutation(() => unwrap(api.POST("/api/v1/admin/users/{id}/unsuspend", { params: { path: { id } } })));
}

/** `POST /admin/brands/{id}/verify` or `/unverify` (idempotent). */
export function useBrandBadge() {
  return useAdminMutation(({ id, verified }: { id: string; verified: boolean }) =>
    verified
      ? unwrap(api.POST("/api/v1/admin/brands/{id}/verify", { params: { path: { id } } }))
      : unwrap(api.POST("/api/v1/admin/brands/{id}/unverify", { params: { path: { id } } })),
  );
}

/** `POST /admin/users/{id}/sparks {delta, note}` → the new balance (409 `insufficient_sparks` below zero). */
export function useAdjustSparks(id: string) {
  return useAdminMutation((body: SparksAdjustment) =>
    unwrap(api.POST("/api/v1/admin/users/{id}/sparks", { params: { path: { id } }, body })),
  );
}

/** `POST /admin/reports/{id}/resolve {status: resolved|dismissed, note}`. */
export function useResolveReport() {
  return useAdminMutation(({ id, body }: { id: string; body: ReportResolution }) =>
    unwrap(api.POST("/api/v1/admin/reports/{id}/resolve", { params: { path: { id } }, body })),
  );
}

/** `POST /admin/deals/{id}/resolve {status: completed|cancelled, note}`: closes a disputed deal. */
export function useResolveDispute(id: string) {
  return useAdminMutation((body: DisputeResolution) =>
    unwrap(api.POST("/api/v1/admin/deals/{id}/resolve", { params: { path: { id } }, body })),
  );
}
