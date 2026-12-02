"use client";

import { useMutation, useQueryClient } from "@tanstack/react-query";
import {
  Activity,
  Banknote,
  LayoutDashboard,
  LoaderCircle,
  LogOut,
  ScrollText,
  Server,
  ShieldCheck,
  ShieldUser,
  TrendingUp,
  UserSearch,
  UsersRound,
  type LucideIcon,
} from "lucide-react";
import Link from "next/link";
import { usePathname, useRouter } from "next/navigation";
import { useEffect, useRef, type ReactNode } from "react";
import { Logo } from "@/components/layout/logo";
import { LangSwitch, ThemeToggle } from "@/components/layout/prefs-controls";
import { useCopy } from "@/components/providers";
import { ApiError } from "@/lib/api/client";
import { OWNER_SIGNIN } from "@/lib/auth/routes";
import { cn } from "@/lib/cn";
import { ownerKeys, signOutOwner } from "./api";

type Section = "overview" | "money" | "users" | "people" | "admins" | "traffic" | "activity" | "logs" | "system";

const SECTIONS: { id: Section; href: string; icon: LucideIcon }[] = [
  { id: "overview", href: "/owner", icon: LayoutDashboard },
  { id: "money", href: "/owner/money", icon: Banknote },
  { id: "users", href: "/owner/users", icon: UsersRound },
  { id: "people", href: "/owner/people", icon: UserSearch },
  { id: "admins", href: "/owner/admins", icon: ShieldUser },
  { id: "traffic", href: "/owner/traffic", icon: TrendingUp },
  { id: "activity", href: "/owner/activity", icon: Activity },
  { id: "logs", href: "/owner/logs", icon: ScrollText },
  { id: "system", href: "/owner/system", icon: Server },
];

function isCurrent(href: string, pathname: string) {
  return href === "/owner" ? pathname === "/owner" : pathname === href || pathname.startsWith(`${href}/`);
}

/**
 * The owner console frame (SPEC §17): its own minimal layout, outside the user app shell. A solid top
 * bar (logo, owner badge, language, theme, sign out) over a section tab row. Each section is its own
 * URL, so a view can be shared or bookmarked. Bar, tabs and page run the full window width with the
 * app shell's side gutters (0.75rem, 1rem from xl), so wide screens get more columns, not margins.
 */
export function OwnerShell({ children }: { children: ReactNode }) {
  const all = useCopy();
  const t = all.owner.shell;
  const pathname = usePathname();
  const navRef = useRef<HTMLUListElement>(null);
  useSessionWatch();

  // Phones scroll the tab row sideways: keep the current section in view.
  useEffect(() => {
    navRef.current?.querySelector('[aria-current="page"]')?.scrollIntoView({ block: "nearest", inline: "nearest" });
  }, [pathname]);

  return (
    <div className="min-h-dvh">
      <header className="sticky top-0 z-30 border-b-[length:var(--box-border)] border-line bg-surface">
        <div className="flex h-16 items-center gap-2 px-3 xl:px-4">
          <Link href="/owner" aria-label={t.home} className="shrink-0 text-xl md:text-2xl">
            <Logo />
          </Link>
          <span
            className="ml-1 inline-flex h-8 items-center gap-1.5 rounded-full border-2 border-ink bg-lilac px-2 text-xs font-bold text-ink sm:px-3"
            title={t.badge}
          >
            <ShieldCheck className="size-4 shrink-0" aria-hidden />
            <span className="sr-only sm:not-sr-only">{t.badge}</span>
          </span>
          <div className="ml-auto flex items-center gap-1 sm:gap-2">
            <LangSwitch pillId="lang-pill-owner" className="hidden sm:flex" />
            <ThemeToggle />
            <SignOutButton />
          </div>
        </div>
        <nav aria-label={t.nav} className="px-1 xl:px-2">
          <ul ref={navRef} className="-mb-[var(--box-border)] flex gap-1 overflow-x-auto [scrollbar-width:none]">
            {SECTIONS.map((s) => {
              const current = isCurrent(s.href, pathname);
              return (
                <li key={s.id} className="shrink-0">
                  <Link
                    href={s.href}
                    aria-current={current ? "page" : undefined}
                    className={cn(
                      "flex h-11 items-center gap-2 border-b-[3px] px-3 text-sm font-semibold transition-colors duration-150",
                      current ? "border-fg text-fg" : "border-transparent text-muted hover:text-fg",
                    )}
                  >
                    <s.icon className="size-4 shrink-0" aria-hidden />
                    {t.sections[s.id]}
                  </Link>
                </li>
              );
            })}
          </ul>
        </nav>
      </header>

      <main id="main" tabIndex={-1} className="px-3 pb-16 pt-6 outline-none md:pt-8 xl:px-4">
        {children}
        <div className="mt-10 flex justify-center sm:hidden">
          <LangSwitch pillId="lang-pill-owner-foot" />
        </div>
      </main>
    </div>
  );
}

function SignOutButton() {
  const t = useCopy().owner.shell;
  const router = useRouter();
  const queryClient = useQueryClient();
  const signout = useMutation({
    mutationFn: signOutOwner,
    // Drop every console query, then back to the sign-in page.
    onSettled: () => {
      queryClient.removeQueries({ queryKey: ownerKeys.all });
      router.replace(OWNER_SIGNIN);
    },
  });
  const pending = signout.isPending || signout.isSuccess;
  return (
    <button
      type="button"
      onClick={() => signout.mutate()}
      disabled={pending}
      aria-label={t.signOut}
      className="tap-target relative inline-flex h-10 items-center gap-2 rounded-full border-2 border-line px-3 text-sm font-semibold transition-colors hover:border-fg disabled:opacity-60"
    >
      {pending ? (
        <LoaderCircle className="size-4 animate-spin" aria-hidden />
      ) : (
        <LogOut className="size-4" aria-hidden />
      )}
      <span className="hidden md:inline">{pending ? t.signingOut : t.signOut}</span>
    </button>
  );
}

/**
 * A console query answered 401 (the owner session idled out or hit its 12-hour cap): back to
 * sign-in with a note. Watches the query cache instead of each query.
 */
function useSessionWatch() {
  const queryClient = useQueryClient();
  const router = useRouter();
  const sent = useRef(false);
  useEffect(() => {
    return queryClient.getQueryCache().subscribe((event) => {
      if (sent.current || event.type !== "updated" || event.query.queryKey[0] !== ownerKeys.all[0]) return;
      const error = event.query.state.error;
      if (error instanceof ApiError && error.status === 401) {
        sent.current = true;
        queryClient.removeQueries({ queryKey: ownerKeys.all });
        router.replace(`${OWNER_SIGNIN}?expired=1`);
      }
    });
  }, [queryClient, router]);
}
