"use client";

import { keepPreviousData, useInfiniteQuery, useQuery } from "@tanstack/react-query";
import { api, unwrap } from "@/lib/api/client";
import { hasCode } from "@/lib/api/problem";
import type { OwnerSignInRequest } from "@/lib/api/types";

export type MoneyRange = "7d" | "30d" | "90d" | "365d";
export type TrafficRange = "24h" | "7d" | "30d";
export type Granularity = "hour" | "day";

export const ownerKeys = {
  all: ["owner"] as const,
  overview: ["owner", "overview"] as const,
  money: (range: MoneyRange) => ["owner", "money", range] as const,
  users: (range: MoneyRange) => ["owner", "users", range] as const,
  traffic: (range: TrafficRange, granularity: Granularity) => ["owner", "traffic", range, granularity] as const,
  activity: (kind: string) => ["owner", "activity", kind] as const,
  logs: (level: string, q: string) => ["owner", "logs", level, q] as const,
  system: ["owner", "system"] as const,
};

/**
 * Dashboard sections refresh at most once a minute, and only while the tab is visible: TanStack
 * skips interval ticks while `document.visibilityState` is hidden, and every fetch re-arms the
 * interval, so a focus refetch (only once the data is a minute old) never doubles up with a tick.
 * The API caches each answer for 60 s too.
 */
const LIVE = {
  staleTime: 60_000,
  refetchInterval: 60_000,
  refetchIntervalInBackground: false,
  refetchOnWindowFocus: true,
  placeholderData: keepPreviousData,
} as const;

/** Feeds (activity, logs) load only on demand: first page on open, then "Load more" and Refresh. */
const ON_DEMAND = {
  staleTime: Infinity,
  refetchOnWindowFocus: false,
  refetchInterval: false,
  initialPageParam: undefined as string | undefined,
} as const;

export function signInOwner(body: OwnerSignInRequest) {
  return unwrap(api.POST("/api/v1/platform/signin", { body }));
}

export async function signOutOwner() {
  try {
    await unwrap(api.POST("/api/v1/platform/signout"));
  } catch (err) {
    // Already signed out (expired session) is still a successful sign-out.
    if (!hasCode(err, "unauthenticated")) throw err;
  }
}

export function useOverview() {
  return useQuery({
    queryKey: ownerKeys.overview,
    queryFn: () => unwrap(api.GET("/api/v1/platform/overview")),
    ...LIVE,
  });
}

export function useMoney(range: MoneyRange) {
  return useQuery({
    queryKey: ownerKeys.money(range),
    queryFn: () => unwrap(api.GET("/api/v1/platform/money", { params: { query: { range } } })),
    ...LIVE,
  });
}

export function useUsers(range: MoneyRange) {
  return useQuery({
    queryKey: ownerKeys.users(range),
    queryFn: () => unwrap(api.GET("/api/v1/platform/users", { params: { query: { range } } })),
    ...LIVE,
  });
}

export function useTraffic(range: TrafficRange, granularity: Granularity) {
  return useQuery({
    queryKey: ownerKeys.traffic(range, granularity),
    queryFn: () => unwrap(api.GET("/api/v1/platform/traffic", { params: { query: { range, granularity } } })),
    ...LIVE,
  });
}

export function useSystem() {
  return useQuery({
    queryKey: ownerKeys.system,
    queryFn: () => unwrap(api.GET("/api/v1/platform/system")),
    ...LIVE,
  });
}

export function useActivity(kind: string) {
  return useInfiniteQuery({
    queryKey: ownerKeys.activity(kind),
    queryFn: ({ pageParam }) =>
      unwrap(
        api.GET("/api/v1/platform/activity", {
          params: { query: { kind: kind === "all" ? undefined : kind, before: pageParam } },
        }),
      ),
    getNextPageParam: (last) => last.next_before ?? undefined,
    ...ON_DEMAND,
  });
}

export function useLogs(level: string, q: string) {
  return useInfiniteQuery({
    queryKey: ownerKeys.logs(level, q),
    queryFn: ({ pageParam }) =>
      unwrap(
        api.GET("/api/v1/platform/logs", {
          params: { query: { level: level === "all" ? undefined : level, q: q || undefined, before: pageParam } },
        }),
      ),
    getNextPageParam: (last) => last.next_before ?? undefined,
    ...ON_DEMAND,
  });
}
