"use client";

import { keepPreviousData, useInfiniteQuery, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { meQueryKey } from "@/components/app/me-context";
import { api, unwrap } from "@/lib/api/client";
import type { BrandProfileInput, CreatorPage, DiscoverQuery, Me, Options, Pass, Product } from "@/lib/api/types";

export const creatorsKey = (query: DiscoverQuery) => ["creators", query] as const;

function getCreators(query: DiscoverQuery) {
  return unwrap(api.GET("/api/v1/creators", { params: { query } }));
}

/**
 * One page of `GET /creators`. Keeps the previous page on screen while the next one loads, so
 * paging and filtering never flash an empty grid. Pass `initial` only when it is the server-rendered
 * page for exactly this `query`: TanStack would seed every new key with it otherwise.
 */
export function useCreators(query: DiscoverQuery, initial?: CreatorPage) {
  return useQuery({
    queryKey: creatorsKey(query),
    queryFn: () => getCreators(query),
    initialData: initial,
    placeholderData: keepPreviousData,
  });
}

/** Swipe mode: the same search, fetched page after page as the deck runs low. */
export function useCreatorDeck(query: Omit<DiscoverQuery, "page">) {
  return useInfiniteQuery({
    queryKey: ["creators-deck", query] as const,
    queryFn: ({ pageParam }) => getCreators({ ...query, page: pageParam }),
    initialPageParam: 1,
    getNextPageParam: (last) => (last.page * last.per_page < last.total ? last.page + 1 : undefined),
  });
}

export function useSaveBrandProfile() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (body: BrandProfileInput) => unwrap(api.PATCH("/api/v1/me/brand-profile", { body })),
    // The API answers with the fresh `Me`, so the shell greeting updates at once.
    onSuccess: (me) => queryClient.setQueryData(meQueryKey, me),
  });
}

/** The brand's active Brand Pass, if any (`Me.passes` lists only passes active right now). */
export function activeBrandPass(me: Me): Pass | undefined {
  return me.passes.find((p) => p.kind === "brand_pass");
}

export function brandPassProduct(options: Options | null | undefined): Product | undefined {
  return options?.products.find((p) => p.id === "brand_pass");
}

/** Billing page that preselects the Brand Pass (C4). */
export const BRAND_PASS_HREF = "/brand/billing?product=brand_pass";

/** The offer composer for one creator (C5). */
export function offerHref(username: string): string {
  return `/brand/offers/new?creator=${encodeURIComponent(username)}`;
}
