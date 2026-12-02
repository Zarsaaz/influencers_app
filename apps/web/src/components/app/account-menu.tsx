"use client";

import { useMutation, useQueryClient } from "@tanstack/react-query";
import { ChevronDown, LoaderCircle, LogOut, Settings, Store } from "lucide-react";
import Link from "next/link";
import { usePathname, useRouter } from "next/navigation";
import { useEffect, useId, useRef, useState } from "react";
import { LangSwitch, ThemeToggle } from "@/components/layout/prefs-controls";
import { useCopy } from "@/components/providers";
import { api, unwrap } from "@/lib/api/client";
import { hasCode } from "@/lib/api/problem";
import type { Me } from "@/lib/api/types";
import { cn } from "@/lib/cn";
import { displayName } from "./me-context";

const rowClass =
  "flex h-11 w-full items-center gap-3 rounded-2xl px-3 text-left text-[15px] font-semibold transition-colors hover:bg-surface-2";

/**
 * Avatar button + disclosure panel: who you are, Settings, Sign out. On phones it also holds
 * the theme and language controls (the top bar shows them inline on desktop).
 */
export function AccountMenu({ me }: { me: Me }) {
  const t = useCopy().shell;
  const [open, setOpen] = useState(false);
  const panelId = useId();
  const wrapRef = useRef<HTMLDivElement>(null);
  const buttonRef = useRef<HTMLButtonElement>(null);
  const pathname = usePathname();
  const router = useRouter();
  const queryClient = useQueryClient();
  const name = displayName(me);

  // Close on route change, outside click and Escape (focus goes back to the avatar).
  const [lastPath, setLastPath] = useState(pathname);
  if (pathname !== lastPath) {
    setLastPath(pathname);
    setOpen(false);
  }
  useEffect(() => {
    if (!open) return;
    const onPointer = (e: PointerEvent) => {
      if (!wrapRef.current?.contains(e.target as Node)) setOpen(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        setOpen(false);
        buttonRef.current?.focus();
      }
    };
    document.addEventListener("pointerdown", onPointer);
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("pointerdown", onPointer);
      document.removeEventListener("keydown", onKey);
    };
  }, [open]);

  const signout = useMutation({
    mutationFn: async () => {
      try {
        await unwrap(api.POST("/api/v1/auth/signout"));
      } catch (err) {
        // Already signed out (expired session) is still a successful sign-out.
        if (!hasCode(err, "unauthenticated")) throw err;
      }
    },
    // Drop every cached query, then land on the homepage (its nav re-renders as signed out).
    onSettled: () => {
      queryClient.clear();
      router.replace("/");
    },
  });

  return (
    <div ref={wrapRef} className="relative">
      <button
        ref={buttonRef}
        type="button"
        aria-label={t.account}
        aria-expanded={open}
        aria-controls={panelId}
        onClick={() => setOpen((v) => !v)}
        className="group tap-target relative flex h-11 items-center gap-2 rounded-full transition-colors duration-150 xl:border-2 xl:border-line xl:py-0.5 xl:pl-0.5 xl:pr-3 xl:hover:border-fg xl:aria-expanded:border-fg"
      >
        <span
          aria-hidden
          className="grid size-10 shrink-0 place-items-center rounded-full border-2 border-ink bg-pink font-display text-base font-bold uppercase text-ink transition-transform duration-150 group-hover:-translate-y-0.5 xl:size-9"
        >
          {initial(name)}
        </span>
        <span aria-hidden className="hidden max-w-[11rem] truncate text-sm font-semibold xl:block">
          {name}
        </span>
        <ChevronDown
          className="hidden size-4 shrink-0 text-muted transition-transform duration-150 group-aria-expanded:rotate-180 xl:block"
          aria-hidden
        />
      </button>

      {open && (
        <div
          id={panelId}
          className="box absolute right-0 top-[calc(100%+8px)] z-50 w-[min(18rem,calc(100vw-2rem))] rounded-3xl p-2"
        >
          <div className="px-3 pb-3 pt-2">
            <p className="truncate font-semibold">{name}</p>
            {me.user.email && <p className="truncate text-sm text-muted">{me.user.email}</p>}
            <span className="mt-2 inline-flex rounded-full bg-surface-2 px-2.5 py-0.5 text-xs font-semibold">
              {t.roles[me.user.role] ?? me.user.role}
            </span>
          </div>

          <div className="border-t-[length:var(--box-border)] border-line pt-2 lg:hidden">
            <div className="flex h-11 items-center justify-between px-3">
              <span className="text-[15px] font-semibold">{t.language}</span>
              <LangSwitch pillId="lang-pill-menu" />
            </div>
            <div className="flex h-11 items-center justify-between px-3">
              <span className="text-[15px] font-semibold">{t.theme}</span>
              <ThemeToggle className="-mr-1" />
            </div>
          </div>

          <ul className="mt-2 space-y-0.5 border-t-[length:var(--box-border)] border-line pt-2">
            {me.user.role === "brand" && (
              <li>
                <Link href="/brand/profile" className={rowClass}>
                  <Store className="size-[18px] text-muted" aria-hidden />
                  {t.brandProfile}
                </Link>
              </li>
            )}
            <li>
              <Link href="/settings" className={rowClass}>
                <Settings className="size-[18px] text-muted" aria-hidden />
                {t.settings}
              </Link>
            </li>
            <li>
              <button
                type="button"
                onClick={() => signout.mutate()}
                disabled={signout.isPending || signout.isSuccess}
                className={cn(rowClass, "disabled:opacity-60")}
              >
                {signout.isPending ? (
                  <LoaderCircle className="size-[18px] animate-spin text-muted" aria-hidden />
                ) : (
                  <LogOut className="size-[18px] text-muted" aria-hidden />
                )}
                {signout.isPending ? t.signingOut : t.signOut}
              </button>
            </li>
          </ul>
        </div>
      )}
    </div>
  );
}

function initial(name: string): string {
  const ch = name.replace(/^@/, "").trim().charAt(0);
  return ch || "D";
}
