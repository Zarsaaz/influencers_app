"use client";

import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { meQueryKey } from "@/components/app/me-context";
import { api, unwrap } from "@/lib/api/client";
import type { CreatorProfileInput, Me, Options } from "@/lib/api/types";

export const creatorStatsKey = ["creator-stats"] as const;
export const optionsKey = ["options"] as const;
export const earningsKey = ["earnings"] as const;

/** `GET /me/creator-stats`: snapshots for the chart, the Real-ness breakdown and recent media. */
export function useCreatorStats() {
  return useQuery({
    queryKey: creatorStatsKey,
    queryFn: () => unwrap(api.GET("/api/v1/me/creator-stats")),
  });
}

/** `GET /me/earnings` (creators): totals in paisa and the last 6 months, for the dashboard. */
export function useEarnings() {
  return useQuery({
    queryKey: earningsKey,
    queryFn: () => unwrap(api.GET("/api/v1/me/earnings")),
    staleTime: 60_000,
  });
}

/** `GET /options` (public). Seeded from the server render, so it rarely fetches. */
export function useOptions(initial: Options | null) {
  return useQuery({
    queryKey: optionsKey,
    queryFn: () => unwrap(api.GET("/api/v1/options")),
    initialData: initial ?? undefined,
    staleTime: 60 * 60_000,
  });
}

export function useSaveCreatorProfile() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (body: CreatorProfileInput) => unwrap(api.PATCH("/api/v1/me/creator-profile", { body })),
    // The API answers with the fresh `Me` (including `onboarding_complete`).
    onSuccess: (me) => queryClient.setQueryData(meQueryKey, me),
  });
}

/** `POST /me/email`: sets (or changes) the creator's email and sends a confirmation link. */
export function useAddEmail() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (email: string) => unwrap(api.POST("/api/v1/me/email", { body: { email } })),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: meQueryKey }),
  });
}

const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

/**
 * `POST /me/instagram/refresh` (202, rate limited to once per 10 minutes). The sync runs in the
 * background on the API, so we poll `/me` until `last_synced_at` (or `sync_error`) moves, then reload
 * the stats. The mutation stays pending meanwhile, so the button keeps saying "Refreshing…".
 */
export function useRefreshInstagram() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async () => {
      const before = queryClient.getQueryData<Me>(meQueryKey)?.instagram;
      await unwrap(api.POST("/api/v1/me/instagram/refresh"));
      for (let attempt = 0; attempt < 8; attempt++) {
        await wait(attempt === 0 ? 1200 : 1500);
        const me = await queryClient.fetchQuery({
          queryKey: meQueryKey,
          queryFn: () => unwrap(api.GET("/api/v1/me")),
          staleTime: 0,
        });
        const after = me.instagram;
        if (after?.last_synced_at !== before?.last_synced_at || after?.sync_error !== before?.sync_error) break;
      }
      await queryClient.invalidateQueries({ queryKey: creatorStatsKey });
    },
  });
}
