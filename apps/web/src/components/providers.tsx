"use client";

import { MutationCache, QueryCache, QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { MotionConfig } from "motion/react";
import { createContext, useCallback, useContext, useMemo, useState, type ReactNode } from "react";
import { copy, type Copy } from "@/i18n/copy";
import { ApiError } from "@/lib/api/client";
import { isProtectedPath, signinUrl } from "@/lib/auth/routes";
import type { Lang, Theme } from "@/lib/site";

type Prefs = {
  lang: Lang;
  theme: Theme;
  t: Copy;
  setLang: (lang: Lang) => void;
  setTheme: (theme: Theme) => void;
};

const PrefsContext = createContext<Prefs | null>(null);

const ONE_YEAR = 60 * 60 * 24 * 365;
function writeCookie(name: string, value: string) {
  document.cookie = `${name}=${value}; Path=/; Max-Age=${ONE_YEAR}; SameSite=Lax`;
}

/**
 * A session that expired mid-visit sends the user back to sign in, then right back here. A suspended
 * account (403 `account_suspended`, which also ends that session) goes to sign-in with the suspended
 * message instead.
 */
function onApiError(error: unknown) {
  if (!(error instanceof ApiError)) return;
  const { pathname, search } = window.location;
  if (!isProtectedPath(pathname)) return;
  const target =
    error.code === "account_suspended"
      ? "/signin?error=account_suspended"
      : error.code === "unauthenticated"
        ? signinUrl(`${pathname}${search}`)
        : null;
  if (target) window.location.assign(target);
}

function makeQueryClient() {
  const client: QueryClient = new QueryClient({
    queryCache: new QueryCache({
      onError: (error, query) => {
        onApiError(error);
        // A 403 on a page this account opened can mean the session changed under the tab (another
        // tab signed in as someone else): re-check /me, and the app shell reloads for that account.
        // Not for `account_suspended`: that answer ends the session, and the follow-up /me (401)
        // would replace the "suspended" sign-in redirect with a plain one.
        if (
          error instanceof ApiError &&
          error.status === 403 &&
          error.code !== "account_suspended" &&
          query.queryKey[0] !== "me"
        ) {
          void client.refetchQueries({ queryKey: ["me"], type: "active" });
        }
      },
    }),
    mutationCache: new MutationCache({ onError: onApiError }),
    defaultOptions: {
      queries: {
        staleTime: 30_000,
        refetchOnWindowFocus: false,
        // Don't hammer the API on auth/validation errors; retry once on flaky network or 5xx.
        retry: (count, error) => count < 1 && (!(error instanceof ApiError) || error.status === 0 || error.status >= 500),
      },
      mutations: { retry: false },
    },
  });
  return client;
}

export function Providers({
  initialLang,
  initialTheme,
  children,
}: {
  initialLang: Lang;
  initialTheme: Theme;
  children: ReactNode;
}) {
  const [lang, setLangState] = useState<Lang>(initialLang);
  const [theme, setThemeState] = useState<Theme>(initialTheme);
  const [queryClient] = useState(makeQueryClient);

  const setLang = useCallback((next: Lang) => {
    setLangState(next);
    document.documentElement.lang = next === "ur" ? "ur-Latn" : "en";
    writeCookie("lang", next);
  }, []);

  const setTheme = useCallback((next: Theme) => {
    setThemeState(next);
    document.documentElement.dataset.theme = next;
    writeCookie("theme", next);
  }, []);

  const value = useMemo(
    () => ({ lang, theme, t: copy[lang], setLang, setTheme }),
    [lang, theme, setLang, setTheme],
  );

  return (
    <QueryClientProvider client={queryClient}>
      <PrefsContext.Provider value={value}>
        {/* Respects the OS "reduce motion" setting for every animation */}
        <MotionConfig reducedMotion="user">{children}</MotionConfig>
      </PrefsContext.Provider>
    </QueryClientProvider>
  );
}

export function usePrefs() {
  const ctx = useContext(PrefsContext);
  if (!ctx) throw new Error("usePrefs must be used inside <Providers>");
  return ctx;
}

export function useCopy() {
  return usePrefs().t;
}
