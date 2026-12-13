"use client";

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { createContext, useContext, useEffect, type ReactNode } from "react";
import { api, unwrap } from "@/lib/api/client";
import type { Me } from "@/lib/api/types";

export const meQueryKey = ["me"] as const;

const MeContext = createContext<Me | null>(null);

const fetchMe = () => unwrap(api.GET("/api/v1/me"));

/**
 * Seeds the client with the `/me` the server layout already fetched (no loading flash), and keeps
 * the shell on the account that is actually signed in.
 *
 * Why the account check exists: the `(app)` layout renders this provider once and Next.js keeps a
 * shared layout across client navigations. When the session changes under an open tab (another
 * tab signs out and in as someone else), the layout's `me` stays the old account: the sidebar
 * kept the old role's links, and every one of them redirected to the new role's home. So the
 * current `/me` is re-checked whenever the tab comes back into view, and role layouts report the
 * account they rendered for (`<SessionCheck>`); a different user id reloads the page once, which
 * re-renders every layout for the real session and drops the old account's cached data.
 */
export function MeProvider({ me, children }: { me: Me; children: ReactNode }) {
  const queryClient = useQueryClient();
  // A server re-render (router.refresh, navigation) brings a fresher /me: keep the cache in step.
  useEffect(() => {
    queryClient.setQueryData(meQueryKey, me);
  }, [queryClient, me]);

  // Re-ask the API whenever the tab becomes visible again (cheap: one GET, only on a tab switch).
  const { data, isFetchedAfterMount } = useQuery({
    queryKey: meQueryKey,
    queryFn: fetchMe,
    initialData: me,
    staleTime: 60_000,
    refetchOnWindowFocus: "always",
  });
  const liveId = isFetchedAfterMount ? data.user.id : null;
  useEffect(() => {
    if (liveId && liveId !== me.user.id) reloadForAccountSwitch(me.user.id, liveId);
  }, [liveId, me.user.id]);

  return <MeContext.Provider value={me}>{children}</MeContext.Provider>;
}

/**
 * The account the shell was rendered for (the server's `/me`). Use it for anything role-dependent
 * (navigation, which areas exist): it can't be overwritten by a cached `/me` of another account.
 */
export function useShellMe(): Me {
  const me = useContext(MeContext);
  if (!me) throw new Error("useShellMe must be used inside <MeProvider>");
  return me;
}

/**
 * The signed-in user, kept fresh by TanStack Query (Sparks balance, profile edits). Invalidate
 * `meQueryKey` after anything that changes it.
 *
 * `initialData` is ignored when the cache already holds a `/me`, and that entry can belong to the
 * account that used this tab before (signed out and in as someone else within a minute). Data for
 * another user id is never returned: the server's `/me` wins until the cache is back in step.
 */
export function useMe(): Me {
  const server = useShellMe();
  const { data } = useQuery({
    queryKey: meQueryKey,
    queryFn: fetchMe,
    initialData: server,
    staleTime: 60_000,
  });
  return data.user.id === server.user.id ? data : server;
}

/**
 * Rendered by the role layouts (`/brand`, `/creator`, `/admin`), which re-run on the server when a
 * navigation enters their section: if the session they saw is not the shell's account, the shell
 * is stale (see MeProvider) and the page reloads for the real one.
 */
export function SessionCheck({ userId }: { userId: string }) {
  const shell = useShellMe();
  useEffect(() => {
    if (userId !== shell.user.id) reloadForAccountSwitch(shell.user.id, userId);
  }, [userId, shell.user.id]);
  return null;
}

const SWITCH_KEY = "dp-account-switch";

/** One full reload per account switch (a guard against a reload loop if the two ever disagree). */
function reloadForAccountSwitch(from: string, to: string) {
  const mark = `${from}>${to}`;
  try {
    const last = window.sessionStorage.getItem(SWITCH_KEY);
    if (last) {
      const [at, seen] = [Number(last.slice(0, last.indexOf("|"))), last.slice(last.indexOf("|") + 1)];
      if (seen === mark && Date.now() - at < 10_000) return;
    }
    window.sessionStorage.setItem(SWITCH_KEY, `${Date.now()}|${mark}`);
  } catch {
    // Storage blocked (private mode): reload anyway; the next render has the real session.
  }
  window.location.reload();
}

/** Name to greet the user with, by role. */
export function displayName(me: Me): string {
  return (
    me.brand_profile?.brand_name ??
    me.creator_profile?.display_name ??
    (me.instagram?.username ? `@${me.instagram.username}` : null) ??
    me.user.email ??
    "CollabSeal"
  );
}
