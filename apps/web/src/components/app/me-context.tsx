"use client";

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { createContext, useContext, useEffect, type ReactNode } from "react";
import { api, unwrap } from "@/lib/api/client";
import type { Me } from "@/lib/api/types";

export const meQueryKey = ["me"] as const;

const MeContext = createContext<Me | null>(null);

/** Seeds the client with the `/me` the server layout already fetched (no loading flash). */
export function MeProvider({ me, children }: { me: Me; children: ReactNode }) {
  const queryClient = useQueryClient();
  // A server re-render (router.refresh, navigation) brings a fresher /me: keep the cache in step.
  useEffect(() => {
    queryClient.setQueryData(meQueryKey, me);
  }, [queryClient, me]);
  return <MeContext.Provider value={me}>{children}</MeContext.Provider>;
}

/** The signed-in user. Invalidate `meQueryKey` after anything that changes it. */
export function useMe(): Me {
  const initial = useContext(MeContext);
  if (!initial) throw new Error("useMe must be used inside <MeProvider>");
  const { data } = useQuery({
    queryKey: meQueryKey,
    queryFn: () => unwrap(api.GET("/api/v1/me")),
    initialData: initial,
    staleTime: 60_000,
  });
  return data;
}

/** Name to greet the user with, by role. */
export function displayName(me: Me): string {
  return (
    me.brand_profile?.brand_name ??
    me.creator_profile?.display_name ??
    (me.instagram?.username ? `@${me.instagram.username}` : null) ??
    me.user.email ??
    "DealPakki"
  );
}
