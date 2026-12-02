"use client";

import { keepPreviousData, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { ApiError, api, unwrap } from "@/lib/api/client";
import type {
  Application,
  ApplicationPage,
  Campaign,
  CampaignInput,
  CampaignListQuery,
  CampaignPage,
  CampaignUpdate,
  MyApplications,
} from "@/lib/api/types";
import { APPLICATIONS_PER_PAGE, MY_APPLICATIONS_PER_PAGE } from "./filters";
import { campaignKeys } from "./keys";

export { campaignKeys } from "./keys";
export { APPLICATIONS_PER_PAGE, MY_APPLICATIONS_PER_PAGE } from "./filters";

/**
 * One page of `GET /campaigns` (creators: open ones; brands: their own). Keeps the previous page on
 * screen while the next loads. Pass `initial` only when it is the server page for exactly `query`.
 */
export function useCampaigns(query: CampaignListQuery, initial?: CampaignPage | null) {
  return useQuery({
    queryKey: campaignKeys.list(query),
    queryFn: () => unwrap(api.GET("/api/v1/campaigns", { params: { query } })),
    initialData: initial ?? undefined,
    placeholderData: keepPreviousData,
    // Applicant counts and "applied" chips change on the other side.
    refetchInterval: 60_000,
  });
}

/** `GET /campaigns/{id}`, seeded from the server render; refreshes while the tab is visible. */
export function useCampaign(id: string, initial?: Campaign) {
  return useQuery({
    queryKey: campaignKeys.detail(id),
    queryFn: () => unwrap(api.GET("/api/v1/campaigns/{id}", { params: { path: { id } } })),
    initialData: initial,
    refetchInterval: 60_000,
  });
}

/** `POST /campaigns` (verified brand with a Brand Pass). */
export function useCreateCampaign() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (body: CampaignInput) => unwrap(api.POST("/api/v1/campaigns", { body })),
    onSuccess: (campaign) => {
      queryClient.setQueryData(campaignKeys.detail(campaign.id), campaign);
      void queryClient.invalidateQueries({ queryKey: campaignKeys.lists });
    },
  });
}

/** `PATCH /campaigns/{id}`: edit, close (`status: "closed"`) or reopen (`status: "open"`). */
export function useUpdateCampaign(id: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (body: CampaignUpdate) => unwrap(api.PATCH("/api/v1/campaigns/{id}", { params: { path: { id } }, body })),
    onSuccess: (campaign) => {
      queryClient.setQueryData(campaignKeys.detail(id), campaign);
      void queryClient.invalidateQueries({ queryKey: campaignKeys.lists });
    },
    onError: (error) => {
      // Closed meanwhile (another tab): show the campaign as it is now.
      if (error instanceof ApiError && error.code === "invalid_state") {
        void queryClient.invalidateQueries({ queryKey: campaignKeys.detail(id) });
      }
    },
  });
}


/** One page of a campaign's applications in one status (the brand's view), newest first. */
export function useApplications(campaignId: string, status: string, page: number, initial?: ApplicationPage | null) {
  return useQuery({
    queryKey: campaignKeys.applications(campaignId, status, page),
    queryFn: () =>
      unwrap(
        api.GET("/api/v1/campaigns/{id}/applications", {
          params: { path: { id: campaignId }, query: { status, page, per_page: APPLICATIONS_PER_PAGE } },
        }),
      ),
    initialData: initial ?? undefined,
    placeholderData: keepPreviousData,
    refetchInterval: 60_000,
  });
}

export type DecideAction = "shortlist" | "reject";

/**
 * `POST /applications/{id}/shortlist|reject`. The row moves to its new tab, so the campaign's
 * application lists and counts refresh; on 409 (answered meanwhile) they refresh too.
 */
export function useDecideApplication(campaignId: string) {
  const queryClient = useQueryClient();
  const refresh = () => {
    void queryClient.invalidateQueries({ queryKey: campaignKeys.applicationsOf(campaignId) });
    void queryClient.invalidateQueries({ queryKey: campaignKeys.detail(campaignId) });
    void queryClient.invalidateQueries({ queryKey: campaignKeys.lists });
  };
  return useMutation({
    mutationFn: ({ id, action }: { id: string; action: DecideAction }): Promise<Application> =>
      action === "shortlist"
        ? unwrap(api.POST("/api/v1/applications/{id}/shortlist", { params: { path: { id } } }))
        : unwrap(api.POST("/api/v1/applications/{id}/reject", { params: { path: { id } } })),
    onSuccess: refresh,
    onError: (error) => {
      if (error instanceof ApiError && (error.code === "invalid_state" || error.status === 404)) refresh();
    },
  });
}

/** `POST /campaigns/{id}/applications {pitch}` (creators; counts towards the monthly quota). */
export function useApply(campaignId: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (pitch: string) =>
      unwrap(api.POST("/api/v1/campaigns/{id}/applications", { params: { path: { id: campaignId } }, body: { pitch } })),
    onSettled: (_data, error) => {
      // Success, already applied, closed or out of quota: the campaign and the quota both changed.
      if (!error || error instanceof ApiError) {
        void queryClient.invalidateQueries({ queryKey: campaignKeys.detail(campaignId) });
        void queryClient.invalidateQueries({ queryKey: campaignKeys.mine });
        void queryClient.invalidateQueries({ queryKey: campaignKeys.lists });
      }
    },
  });
}


/** `GET /me/applications`: the creator's applications (newest first) and this month's quota. */
export function useMyApplications(page = 1, perPage = MY_APPLICATIONS_PER_PAGE, initial?: MyApplications | null) {
  return useQuery({
    queryKey: campaignKeys.minePage(page, perPage),
    queryFn: () => unwrap(api.GET("/api/v1/me/applications", { params: { query: { page, per_page: perPage } } })),
    initialData: initial ?? undefined,
    placeholderData: keepPreviousData,
    // A brand shortlisting or sending an offer changes the chips here.
    refetchInterval: 60_000,
  });
}
