"use client";

import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { dealKeys } from "@/features/deals/api";
import { ApiError, api, unwrap } from "@/lib/api/client";
import type { Deal, PublicBrand, ReviewInput } from "@/lib/api/types";

export const brandKeys = {
  detail: (id: string) => ["brands", id] as const,
};

/** `GET /brands/{id}` (signed-in users), seeded from the server render. */
export function useBrand(id: string, initial: PublicBrand) {
  return useQuery({
    queryKey: brandKeys.detail(id),
    queryFn: () => unwrap(api.GET("/api/v1/brands/{id}", { params: { path: { id } } })),
    initialData: initial,
    staleTime: 60_000,
  });
}

/**
 * `POST /deals/{id}/review`. On success the review joins the cached deal at once (and `can_review`
 * turns off), then the deal and the other side's profile refetch. A 409 (`already_reviewed`, or the
 * deal is no longer `completed`) refetches the deal so the room shows the truth.
 */
export function useCreateReview(deal: Pick<Deal, "id" | "brand">) {
  const queryClient = useQueryClient();
  const key = dealKeys.detail(deal.id);
  return useMutation({
    mutationFn: (body: ReviewInput) => unwrap(api.POST("/api/v1/deals/{id}/review", { params: { path: { id: deal.id } }, body })),
    onSuccess: (review) => {
      queryClient.setQueryData<Deal>(key, (old) =>
        old ? { ...old, can_review: false, reviews: [...old.reviews.filter((r) => r.id !== review.id), review] } : old,
      );
      void queryClient.invalidateQueries({ queryKey: key });
      void queryClient.invalidateQueries({ queryKey: dealKeys.lists });
      void queryClient.invalidateQueries({ queryKey: brandKeys.detail(deal.brand.id) });
    },
    onError: (error) => {
      if (error instanceof ApiError && (error.status === 409 || error.status === 404)) {
        void queryClient.invalidateQueries({ queryKey: key });
      }
    },
  });
}
