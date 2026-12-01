"use client";

import { keepPreviousData, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { api, unwrap } from "@/lib/api/client";
import type { NotificationPage, UnreadCount } from "@/lib/api/types";
import { NOTIFICATIONS_PER_PAGE } from "./constants";

export type NotificationFilter = "all" | "unread";

export { NOTIFICATIONS_PER_PAGE } from "./constants";
/** The bell refreshes its count this often, only while the tab is visible. */
export const UNREAD_POLL_MS = 60_000;

export const notificationKeys = {
  all: ["notifications"] as const,
  lists: ["notifications", "list"] as const,
  list: (filter: NotificationFilter, page: number) => ["notifications", "list", filter, page] as const,
  unread: ["notifications", "unread-count"] as const,
};

/** `GET /notifications/unread-count` for the top-bar bell: every 60s, paused while the tab is hidden. */
export function useUnreadCount() {
  return useQuery({
    queryKey: notificationKeys.unread,
    queryFn: () => unwrap(api.GET("/api/v1/notifications/unread-count")),
    refetchInterval: UNREAD_POLL_MS,
    refetchIntervalInBackground: false,
    staleTime: 15_000,
  });
}

/** One page of notifications. `initial` is the server-rendered first page of "all" only. */
export function useNotifications(filter: NotificationFilter, page: number, initial?: NotificationPage | null) {
  return useQuery({
    queryKey: notificationKeys.list(filter, page),
    initialData: filter === "all" && page === 1 ? (initial ?? undefined) : undefined,
    queryFn: () =>
      unwrap(
        api.GET("/api/v1/notifications", {
          params: {
            query: { unread_only: filter === "unread" ? true : undefined, page, per_page: NOTIFICATIONS_PER_PAGE },
          },
        }),
      ),
    placeholderData: keepPreviousData,
    refetchInterval: UNREAD_POLL_MS,
  });
}

type MarkRead = { ids: string[] } | { all: true };

/**
 * `POST /notifications/read`, optimistic: rows turn read and the bell count drops at once; both roll
 * back if the call fails, and refresh from the API once it settles.
 */
export function useMarkRead() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (input: MarkRead) => unwrap(api.POST("/api/v1/notifications/read", { body: input })),
    onMutate: async (input) => {
      await queryClient.cancelQueries({ queryKey: notificationKeys.all });
      const lists = queryClient.getQueriesData<NotificationPage>({ queryKey: notificationKeys.lists });
      const count = queryClient.getQueryData<UnreadCount>(notificationKeys.unread);
      const now = new Date().toISOString();
      const hit = (id: string) => ("all" in input ? true : input.ids.includes(id));

      // How many of the targeted rows were unread (for the count when we only know some ids).
      const unreadIds = new Set<string>();
      for (const [, page] of lists) for (const n of page?.items ?? []) if (!n.read_at && hit(n.id)) unreadIds.add(n.id);

      queryClient.setQueriesData<NotificationPage>({ queryKey: notificationKeys.lists }, (page) =>
        page ? { ...page, items: page.items.map((n) => (!n.read_at && hit(n.id) ? { ...n, read_at: now } : n)) } : page,
      );
      if (count) {
        const next = "all" in input ? 0 : Math.max(0, count.count - unreadIds.size);
        queryClient.setQueryData<UnreadCount>(notificationKeys.unread, { ...count, count: next });
      }
      return { lists, count };
    },
    onError: (_error, _input, context) => {
      for (const [key, page] of context?.lists ?? []) queryClient.setQueryData(key, page);
      if (context?.count) queryClient.setQueryData(notificationKeys.unread, context.count);
    },
    onSettled: () => {
      void queryClient.invalidateQueries({ queryKey: notificationKeys.all });
    },
  });
}
