"use client";

import { keepPreviousData, useMutation, useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";
import { meQueryKey } from "@/components/app/me-context";
import { campaignKeys } from "@/features/campaigns/keys";
import { earningsKey } from "@/features/creator/api";
import { ApiError, api, unwrap } from "@/lib/api/client";
import type { Deal, DealAction, DealCounts, DealPage, DealStatus, DealSummary, Message, OfferInput } from "@/lib/api/types";
import { DEAL_ACTIONS, type ActionBody } from "./actions";
import { DEALS_PER_PAGE, groupStatusParam, type DealGroup } from "./groups";

export const dealKeys = {
  all: ["deals"] as const,
  lists: ["deals", "list"] as const,
  list: (group: DealGroup, page: number, perPage: number) => ["deals", "list", group, page, perPage] as const,
  detail: (id: string) => ["deals", "detail", id] as const,
  messages: (id: string) => ["deals", "messages", id] as const,
  counts: ["deals", "counts"] as const,
};

/** `GET /deals/counts`: how many deals each list tab holds (refreshes with the lists). */
export function useDealCounts(initial?: DealCounts | null) {
  return useQuery({
    queryKey: dealKeys.counts,
    initialData: initial ?? undefined,
    queryFn: () => unwrap(api.GET("/api/v1/deals/counts")),
    refetchInterval: 60_000,
    staleTime: 15_000,
  });
}

/**
 * One page of the caller's deals in a status group (newest activity first). Pass `initial` only when
 * it is the server-rendered page for exactly this group and page.
 */
export function useDeals(group: DealGroup, page = 1, perPage = DEALS_PER_PAGE, initial?: DealPage | null) {
  return useQuery({
    queryKey: dealKeys.list(group, page, perPage),
    queryFn: () =>
      unwrap(
        api.GET("/api/v1/deals", {
          params: { query: { status: groupStatusParam(group), page, per_page: perPage } },
        }),
      ),
    initialData: initial ?? undefined,
    placeholderData: keepPreviousData,
    // Countdowns and replies change lists on the other side too: refresh while the tab is visible.
    refetchInterval: 60_000,
  });
}

/** Statuses after which nothing changes any more (no polling needed). */
const TERMINAL: readonly DealStatus[] = ["completed", "declined", "withdrawn", "cancelled", "expired"];

/**
 * `GET /deals/{id}`, seeded from the server render. Open deals refresh every 15s while the tab is
 * visible, so the brand sees the creator's reply without reloading.
 */
export function useDeal(id: string, initial?: Deal) {
  return useQuery({
    queryKey: dealKeys.detail(id),
    queryFn: () => unwrap(api.GET("/api/v1/deals/{id}", { params: { path: { id } } })),
    initialData: initial,
    refetchInterval: (query) => {
      const deal = query.state.data;
      // A completed deal still waits for the other side's review; slower, and only until both are in.
      if (deal?.status === "completed") return deal.reviews.length < 2 ? 60_000 : false;
      return deal && TERMINAL.includes(deal.status) ? false : 15_000;
    },
  });
}

function postAction(id: string, action: DealAction, body: ActionBody): Promise<Deal> {
  const config = DEAL_ACTIONS[action];
  if (!config) {
    return Promise.reject(
      new ApiError(409, { type: "about:blank", title: "Conflict", status: 409, detail: "", code: "invalid_state" }),
    );
  }
  return config.run(id, body);
}

function afterDealChange(queryClient: QueryClient, deal: Deal | undefined, action: DealAction) {
  if (deal) queryClient.setQueryData(dealKeys.detail(deal.id), deal);
  void queryClient.invalidateQueries({ queryKey: dealKeys.lists });
  void queryClient.invalidateQueries({ queryKey: dealKeys.counts });
  // Approving, marking paid and confirming move money between "on the way" and "earned".
  void queryClient.invalidateQueries({ queryKey: earningsKey });
  if (DEAL_ACTIONS[action]?.refunds) void queryClient.invalidateQueries({ queryKey: meQueryKey });
}

/**
 * `POST /deals/{id}/{action}`. On success the room shows the returned deal at once; on 409
 * `invalid_state` (the other side acted first, or the offer lapsed) the deal is refetched.
 */
export function useDealAction(id: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ action, body = {} }: { action: DealAction; body?: ActionBody }) => postAction(id, action, body),
    onSuccess: (deal, { action }) => afterDealChange(queryClient, deal, action),
    onError: (error) => {
      if (error instanceof ApiError && (error.code === "invalid_state" || error.status === 404)) {
        void queryClient.invalidateQueries({ queryKey: dealKeys.detail(id) });
        void queryClient.invalidateQueries({ queryKey: dealKeys.lists });
        void queryClient.invalidateQueries({ queryKey: dealKeys.counts });
      }
    },
  });
}

/** `POST /deals` (1 Spark). Refreshes `/me` so the Sparks pill drops by one. */
export function useCreateOffer() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (body: OfferInput) => unwrap(api.POST("/api/v1/deals", { body })),
    onSuccess: (deal) => {
      queryClient.setQueryData(dealKeys.detail(deal.id), deal);
      void queryClient.invalidateQueries({ queryKey: meQueryKey });
      void queryClient.invalidateQueries({ queryKey: dealKeys.lists });
      void queryClient.invalidateQueries({ queryKey: dealKeys.counts });
    },
  });
}

/**
 * `POST /applications/{id}/offer` (1 Spark, like `POST /deals`): the campaign's brand sends the
 * applicant an offer. The application turns `converted`, so the campaign's lists and counts refresh.
 */
export function useConvertApplication(applicationId: string, campaignId: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (body: OfferInput) =>
      unwrap(api.POST("/api/v1/applications/{id}/offer", { params: { path: { id: applicationId } }, body })),
    onSuccess: (deal) => {
      queryClient.setQueryData(dealKeys.detail(deal.id), deal);
      void queryClient.invalidateQueries({ queryKey: meQueryKey });
      void queryClient.invalidateQueries({ queryKey: dealKeys.lists });
      void queryClient.invalidateQueries({ queryKey: dealKeys.counts });
      void queryClient.invalidateQueries({ queryKey: campaignKeys.detail(campaignId) });
      void queryClient.invalidateQueries({ queryKey: campaignKeys.applicationsOf(campaignId) });
      void queryClient.invalidateQueries({ queryKey: campaignKeys.lists });
    },
    onError: (error) => {
      // Answered meanwhile (another tab): the campaign page should show the new status.
      if (error instanceof ApiError && error.code === "invalid_state") {
        void queryClient.invalidateQueries({ queryKey: campaignKeys.applicationsOf(campaignId) });
      }
    },
  });
}

/** The open offer this brand already has with `username`, if the first page of offers shows it. */
export async function findOpenOffer(username: string): Promise<DealSummary | null> {
  try {
    const page: DealPage = await unwrap(
      api.GET("/api/v1/deals", { params: { query: { status: "offered", per_page: 50 } } }),
    );
    const wanted = username.replace(/^@/, "").toLowerCase();
    return page.items.find((d) => d.creator.username?.toLowerCase() === wanted) ?? null;
  } catch {
    return null;
  }
}

/* ------------------------------------------------------------------ chat */

/** A message in the room; `pending` marks one we sent that the API hasn't confirmed yet. */
export type ChatMessage = Message & { pending?: boolean };

export const CHAT_POLL_MS = 4000;

/** Confirmed messages in id order (UUIDv7 ids sort by time), pending ones after them. */
function mergeMessages(current: ChatMessage[], incoming: Message[]): ChatMessage[] {
  const byId = new Map<string, ChatMessage>();
  for (const m of current) if (!m.pending) byId.set(m.id, m);
  for (const m of incoming) byId.set(m.id, m);
  const confirmed = [...byId.values()].sort((a, b) => (a.id < b.id ? -1 : a.id > b.id ? 1 : 0));
  return [...confirmed, ...current.filter((m) => m.pending)];
}

function lastConfirmedId(messages: ChatMessage[] | undefined): string | undefined {
  if (!messages) return undefined;
  for (let i = messages.length - 1; i >= 0; i--) {
    const m = messages[i];
    if (m && !m.pending) return m.id;
  }
  return undefined;
}

/**
 * The deal's chat. The first fetch reads every message (following `has_more`), unless the server
 * render already did (`initial`); after that it polls
 * every 4s with `after=<last id>` and appends. TanStack pauses the interval while the tab is hidden,
 * `enabled` keeps it off while the chat is closed, and `poll` stops it once the chat is read-only. New messages merge into the cache as it is
 * when they arrive, so an optimistic message sent meanwhile is never dropped.
 */
export function useMessages(dealId: string, enabled: boolean, poll: boolean, initial?: Message[] | null) {
  const queryClient = useQueryClient();
  const key = dealKeys.messages(dealId);
  return useQuery({
    queryKey: key,
    queryFn: async ({ signal }) => {
      let after = lastConfirmedId(queryClient.getQueryData<ChatMessage[]>(key));
      const fetched: Message[] = [];
      for (let round = 0; round < 20; round++) {
        const page = await unwrap(
          api.GET("/api/v1/deals/{id}/messages", {
            params: { path: { id: dealId }, query: after ? { after, limit: 100 } : { limit: 100 } },
            signal,
          }),
        );
        fetched.push(...page.items);
        const last = page.items[page.items.length - 1];
        if (!page.has_more || !last) break;
        after = last.id;
      }
      return mergeMessages(queryClient.getQueryData<ChatMessage[]>(key) ?? [], fetched);
    },
    // Seeded from the server render; the first poll then only asks for anything newer.
    initialData: initial ?? undefined,
    enabled,
    refetchInterval: enabled && poll ? CHAT_POLL_MS : false,
    refetchIntervalInBackground: false,
    staleTime: 0,
  });
}

/**
 * `POST /deals/{id}/messages` with an optimistic bubble: it shows at once, is replaced by the
 * API's message on success, and is rolled back on error (the composer gets the text back).
 */
export function useSendMessage(dealId: string, sender: Pick<Message, "sender_id" | "sender_role">) {
  const queryClient = useQueryClient();
  const key = dealKeys.messages(dealId);
  return useMutation({
    mutationFn: (body: string) =>
      unwrap(api.POST("/api/v1/deals/{id}/messages", { params: { path: { id: dealId } }, body: { body } })),
    onMutate: async (body) => {
      await queryClient.cancelQueries({ queryKey: key });
      const tempId = `pending-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`;
      const temp: ChatMessage = { ...sender, id: tempId, body, created_at: new Date().toISOString(), pending: true };
      queryClient.setQueryData<ChatMessage[]>(key, (old) => [...(old ?? []), temp]);
      return { tempId };
    },
    onError: (error, _body, context) => {
      queryClient.setQueryData<ChatMessage[]>(key, (old) => (old ?? []).filter((m) => m.id !== context?.tempId));
      // Read-only now (the deal closed meanwhile): reload the deal so the room shows why.
      if (error instanceof ApiError && error.code === "invalid_state") {
        void queryClient.invalidateQueries({ queryKey: dealKeys.detail(dealId) });
      }
    },
    onSuccess: (message, _body, context) => {
      queryClient.setQueryData<ChatMessage[]>(key, (old) =>
        mergeMessages((old ?? []).filter((m) => m.id !== context.tempId), [message]),
      );
    },
  });
}
