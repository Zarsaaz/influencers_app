"use client";

import { keepPreviousData, useMutation, useQuery } from "@tanstack/react-query";
import { useEffect, useState } from "react";
import { ApiError, api, unwrap } from "@/lib/api/client";
import type { BillingSummary, CheckoutRequest, Order, Pass, PassKind, Product } from "@/lib/api/types";
import type { BillingRole } from "./links";

export const billingKeys = {
  summary: ["billing", "summary"] as const,
  orders: (page: number) => ["billing", "orders", page] as const,
  ledger: (page: number) => ["billing", "ledger", page] as const,
  order: (id: string) => ["billing", "order", id] as const,
  /** Everything billing shows, for one invalidation after a payment. */
  all: ["billing"] as const,
};

export const HISTORY_PER_PAGE = 10;
/** How often, and for how long, the return page asks whether a payment went through. */
export const POLL_EVERY_MS = 1500;
export const POLL_FOR_MS = 30_000;

export type { BillingRole } from "./links";

/** `GET /billing/summary`, seeded from the server render. */
export function useBillingSummary(initial: BillingSummary | null) {
  return useQuery({
    queryKey: billingKeys.summary,
    queryFn: () => unwrap(api.GET("/api/v1/billing/summary")),
    initialData: initial ?? undefined,
  });
}

/** `POST /billing/checkout`: a pending order plus where to send the buyer. */
export function useCheckout() {
  return useMutation({
    mutationFn: (body: CheckoutRequest) => unwrap(api.POST("/api/v1/billing/checkout", { body })),
  });
}

/**
 * `GET /billing/orders/{id}` after the provider sent the buyer back. Polls every 1.5s while the
 * order is `pending`, for up to 30s; `recheck()` starts another round. The browser redirect alone
 * proves nothing (SPEC §7), so only the API's status counts.
 */
export function useOrderStatus(id: string | null) {
  // Each round of polling lasts POLL_FOR_MS; a timer (not the clock in render) ends it.
  const [round, setRound] = useState(0);
  const [expiredRound, setExpiredRound] = useState(-1);
  const expired = expiredRound === round;
  useEffect(() => {
    if (!id) return;
    const timer = setTimeout(() => setExpiredRound(round), POLL_FOR_MS);
    return () => clearTimeout(timer);
  }, [id, round]);

  const query = useQuery({
    queryKey: billingKeys.order(id ?? ""),
    queryFn: () => unwrap(api.GET("/api/v1/billing/orders/{id}", { params: { path: { id: id ?? "" } } })),
    enabled: id !== null,
    staleTime: 0,
    // A 404 (unknown or someone else's order) won't change; anything else gets two more tries.
    retry: (count, error) => count < 2 && !(error instanceof ApiError && error.status === 404),
    refetchInterval: (q) => (q.state.data?.status === "pending" && !expired ? POLL_EVERY_MS : false),
  });
  const timedOut = query.data?.status === "pending" && expired && !query.isFetching;
  return {
    ...query,
    timedOut,
    recheck: () => {
      setRound((r) => r + 1);
      void query.refetch();
    },
  };
}

export function useOrders(page: number) {
  return useQuery({
    queryKey: billingKeys.orders(page),
    queryFn: () => unwrap(api.GET("/api/v1/billing/orders", { params: { query: { page, per_page: HISTORY_PER_PAGE } } })),
    placeholderData: keepPreviousData,
  });
}

export function useLedger(page: number, enabled = true) {
  return useQuery({
    queryKey: billingKeys.ledger(page),
    queryFn: () => unwrap(api.GET("/api/v1/billing/ledger", { params: { query: { page, per_page: HISTORY_PER_PAGE } } })),
    placeholderData: keepPreviousData,
    enabled,
  });
}

/** The pass a pass product grants (`null` for Spark packs). */
export function passKindOf(product: Pick<Product, "id" | "kind">): PassKind | null {
  if (product.kind !== "pass") return null;
  return product.id === "brand_pass" || product.id === "creator_pass" ? product.id : null;
}

/** The pass each role can hold. */
export function passKindFor(role: BillingRole): PassKind {
  return role === "brand" ? "brand_pass" : "creator_pass";
}

export function activePass(passes: Pass[], kind: PassKind): Pass | undefined {
  return passes.find((p) => p.kind === kind);
}

const DAY_MS = 24 * 60 * 60 * 1000;

/** Buying a pass while one is active extends it by `days` from its current end (SPEC §6). */
export function extendedEnd(endsAt: string, days: number): string {
  return new Date(Date.parse(endsAt) + days * DAY_MS).toISOString();
}

/** Whole days left on a pass (at least 1 while it is still active). */
export function daysLeft(endsAt: string, now: number): number {
  return Math.max(1, Math.ceil((Date.parse(endsAt) - now) / DAY_MS));
}

/**
 * The Spark pack with the lowest price per Spark, when there is more than one pack (compared by
 * cross-multiplying integer paisa, no division).
 */
export function bestValueId(products: Product[]): string | null {
  const packs = products.filter((p) => p.kind === "sparks" && p.sparks > 0);
  if (packs.length < 2) return null;
  const best = packs.reduce((a, b) => (b.price_paisa * a.sparks < a.price_paisa * b.sparks ? b : a));
  return best.id;
}

/** Price per Spark, rounded to whole rupees, as paisa (display only). */
export function perSparkPaisa(product: Product): number | null {
  if (product.kind !== "sparks" || product.sparks <= 0) return null;
  return Math.round(product.price_paisa / product.sparks / 100) * 100;
}

/** Checkout URLs come from our API; still, only ever follow http(s). */
export function safeCheckoutUrl(url: string): string | null {
  try {
    const parsed = new URL(url, window.location.origin);
    return parsed.protocol === "https:" || parsed.protocol === "http:" ? parsed.toString() : null;
  } catch {
    return null;
  }
}

export function isFinal(order: Order | undefined): boolean {
  return order !== undefined && order.status !== "pending";
}
