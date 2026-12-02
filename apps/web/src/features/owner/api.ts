"use client";

import { keepPreviousData, useInfiniteQuery, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { api, unwrap } from "@/lib/api/client";
import { hasCode } from "@/lib/api/problem";
import type {
  OwnerSignInRequest,
  PlatformCreateAdminRequest,
  PlatformMessageRequest,
  PlatformPeopleQuery,
} from "@/lib/api/types";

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
  people: (query: PlatformPeopleQuery) => ["owner", "people", query] as const,
  person: (id: string) => ["owner", "person", id] as const,
  personActivity: (id: string) => ["owner", "person", id, "activity"] as const,
  personDeals: (id: string, page: number) => ["owner", "person", id, "deals", page] as const,
  personMessages: (id: string, page: number) => ["owner", "person", id, "messages", page] as const,
  admins: ["owner", "admins"] as const,
};

/** Rows per people table page (the API allows up to 50). */
export const PEOPLE_PER_PAGE = 25;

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

/* ------------------------------------------------------------------ people (C11) */

/** `GET /platform/people`: brands and creators; refreshes like the dashboard (a minute, visible tab only). */
export function usePeople(query: PlatformPeopleQuery) {
  return useQuery({
    queryKey: ownerKeys.people(query),
    queryFn: () => unwrap(api.GET("/api/v1/platform/people", { params: { query: { per_page: PEOPLE_PER_PAGE, ...query } } })),
    ...LIVE,
  });
}

/** `GET /platform/users/{id}`: one person in full. */
export function usePerson(id: string) {
  return useQuery({
    queryKey: ownerKeys.person(id),
    queryFn: () => unwrap(api.GET("/api/v1/platform/users/{id}", { params: { path: { id } } })),
    ...LIVE,
  });
}

/** `GET /platform/users/{id}/activity`: the person's timeline, newest first, "Load more" for older. */
export function usePersonActivity(id: string) {
  return useInfiniteQuery({
    queryKey: ownerKeys.personActivity(id),
    queryFn: ({ pageParam }) =>
      unwrap(api.GET("/api/v1/platform/users/{id}/activity", { params: { path: { id }, query: { before: pageParam } } })),
    getNextPageParam: (last) => last.next_before ?? undefined,
    ...ON_DEMAND,
  });
}

/** `GET /platform/users/{id}/deals?page`: all of the person's deals, most recently changed first. */
export function usePersonDeals(id: string, page: number) {
  return useQuery({
    queryKey: ownerKeys.personDeals(id, page),
    queryFn: () =>
      unwrap(api.GET("/api/v1/platform/users/{id}/deals", { params: { path: { id }, query: { page, per_page: 20 } } })),
    ...LIVE,
  });
}

/** `GET /platform/users/{id}/messages?page`: what the owner sent them, newest first. */
export function usePersonMessages(id: string, page: number) {
  return useQuery({
    queryKey: ownerKeys.personMessages(id, page),
    queryFn: () =>
      unwrap(api.GET("/api/v1/platform/users/{id}/messages", { params: { path: { id }, query: { page, per_page: 20 } } })),
    ...LIVE,
  });
}

/**
 * Owner writes never update the cache by hand: after every attempt (a 409 too) everything under
 * `["owner"]` refetches, so the person, the lists, the timeline and the activity feed agree with
 * the server.
 */
function useOwnerMutation<V, R>(run: (vars: V) => Promise<R>) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: run,
    onSettled: () => queryClient.invalidateQueries({ queryKey: ownerKeys.all }),
  });
}

export function useOwnerSuspend(id: string) {
  return useOwnerMutation((reason: string) =>
    unwrap(api.POST("/api/v1/platform/users/{id}/suspend", { params: { path: { id } }, body: { reason } })),
  );
}

export function useOwnerUnsuspend(id: string) {
  return useOwnerMutation(() => unwrap(api.POST("/api/v1/platform/users/{id}/unsuspend", { params: { path: { id } } })));
}

export function useOwnerBadge(id: string) {
  return useOwnerMutation((verified: boolean) =>
    verified
      ? unwrap(api.POST("/api/v1/platform/brands/{id}/verify", { params: { path: { id } } }))
      : unwrap(api.POST("/api/v1/platform/brands/{id}/unverify", { params: { path: { id } } })),
  );
}

export function useOwnerDelete(id: string) {
  return useOwnerMutation((reason: string) =>
    unwrap(api.DELETE("/api/v1/platform/users/{id}", { params: { path: { id } }, body: { reason } })),
  );
}

export function useSendOwnerMessage(id: string) {
  return useOwnerMutation((body: PlatformMessageRequest) =>
    unwrap(api.POST("/api/v1/platform/users/{id}/messages", { params: { path: { id } }, body })),
  );
}

/* ------------------------------------------------------------------ admins (C11) */

export function useAdmins() {
  return useQuery({
    queryKey: ownerKeys.admins,
    queryFn: () => unwrap(api.GET("/api/v1/platform/admins")),
    ...LIVE,
  });
}

export function useCreateAdmin() {
  return useOwnerMutation((body: PlatformCreateAdminRequest) => unwrap(api.POST("/api/v1/platform/admins", { body })));
}

export function useRemoveAdmin() {
  return useOwnerMutation((id: string) => unwrap(api.DELETE("/api/v1/platform/admins/{id}", { params: { path: { id } } })));
}

export function useResetAdminPassword() {
  return useOwnerMutation(({ id, password }: { id: string; password: string }) =>
    unwrap(api.POST("/api/v1/platform/admins/{id}/password", { params: { path: { id } }, body: { password } })),
  );
}
