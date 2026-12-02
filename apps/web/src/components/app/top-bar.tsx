"use client";

import { ChevronRight, PanelLeftClose, PanelLeftOpen, ShieldCheck, Store, UserRound, type LucideIcon } from "lucide-react";
import Link from "next/link";
import { usePathname } from "next/navigation";
import { LogoMark } from "@/components/layout/logo";
import { LangSwitch, ThemeToggle } from "@/components/layout/prefs-controls";
import { useCopy } from "@/components/providers";
import type { Me } from "@/lib/api/types";
import { cn } from "@/lib/cn";
import { AccountMenu } from "./account-menu";
import { BellLink } from "./bell-link";
import { trailFor, type NavItem } from "./nav";
import { SIDEBAR_ID } from "./sidebar";
import { SparksPill } from "./sparks-pill";

type RoleChip = { icon: LucideIcon; tone: string };
const CREATOR_CHIP: RoleChip = { icon: UserRound, tone: "bg-lilac" };
const ROLE_CHIP: Record<string, RoleChip> = {
  brand: { icon: Store, tone: "bg-chai" },
  creator: CREATOR_CHIP,
  admin: { icon: ShieldCheck, tone: "bg-cream" },
};

/**
 * The app's top bar.
 *
 * Design decision (owner feedback: "a plain bar with drawn lines"): the bar is one solid pill that
 * floats on the page like the landing nav and the sidebar box, instead of a full-bleed strip with a
 * hairline under it. References: the landing `SiteNav` pill (same surface, border and hard shadow),
 * and the "where am I + what can I do" split of Linear / Vercel dashboards: on the left the sidebar
 * toggle, the section's icon on a volt sticker tile, a breadcrumb ("Deals › Deal room") and a role
 * sticker (which account is this, at a glance); on the right Sparks, one solid well holding the
 * bell, language and theme, then the account. Phones show the logo mark and the current page name.
 */
export function TopBar({
  me,
  items,
  home,
  sparks,
  collapsed,
  onToggle,
}: {
  me: Me;
  items: NavItem[];
  home: string;
  sparks: number | null;
  collapsed: boolean;
  onToggle: () => void;
}) {
  const all = useCopy();
  const t = all.shell;
  const pathname = usePathname();
  const trail = trailFor(pathname, items, all);
  const role = ROLE_CHIP[me.user.role] ?? CREATOR_CHIP;

  return (
    <div className="sticky top-0 z-30 bg-bg pb-[var(--gap)] pt-[var(--gap)]">
      <header className="flex h-14 items-center gap-2 rounded-full border-[length:var(--box-border)] border-line bg-surface pl-2 pr-2 shadow-[var(--box-shadow-rest)] lg:h-16 lg:gap-3">
        <button
          type="button"
          onClick={onToggle}
          aria-expanded={!collapsed}
          aria-controls={SIDEBAR_ID}
          aria-label={collapsed ? t.expand : t.collapse}
          title={collapsed ? t.expand : t.collapse}
          className="hidden size-11 shrink-0 place-items-center rounded-full text-muted transition-colors duration-150 hover:bg-surface-2 hover:text-fg lg:grid"
        >
          {collapsed ? <PanelLeftOpen className="size-5" aria-hidden /> : <PanelLeftClose className="size-5" aria-hidden />}
        </button>

        <Link href={home} aria-label={all.auth.home} className="grid size-10 shrink-0 place-items-center lg:hidden">
          <LogoMark className="size-8" />
        </Link>

        {trail && (
          <div className="flex min-w-0 items-center gap-3">
            <span
              aria-hidden
              className="hidden size-10 shrink-0 -rotate-3 place-items-center rounded-xl border-2 border-ink bg-volt text-ink shadow-[2px_2px_0_0_var(--ink)] lg:grid"
            >
              <trail.icon className="size-5" />
            </span>
            <nav aria-label={t.breadcrumb} className="min-w-0">
              <ol className="flex min-w-0 items-center gap-1.5">
                {trail.crumbs.map((c, i) => {
                  const isLast = i === trail.crumbs.length - 1;
                  return (
                    <li
                      key={`${c.label}-${i}`}
                      // Phones show only the page itself; the section is in the tab bar already.
                      className={cn("flex min-w-0 items-center gap-1.5", !isLast && "hidden md:flex")}
                    >
                      {c.href && !isLast ? (
                        <Link
                          href={c.href}
                          className="truncate rounded-full font-display text-base font-bold tracking-tight text-muted underline-offset-4 transition-colors hover:text-fg hover:underline lg:text-lg"
                        >
                          {c.label}
                        </Link>
                      ) : (
                        <span aria-current={isLast ? "page" : undefined} className="truncate font-display text-base font-bold tracking-tight lg:text-lg">
                          {c.label}
                        </span>
                      )}
                      {!isLast && <ChevronRight className="size-4 shrink-0 text-muted" aria-hidden />}
                    </li>
                  );
                })}
              </ol>
            </nav>
          </div>
        )}

        <span
          className={cn(
            "hidden h-7 shrink-0 rotate-2 items-center gap-1.5 rounded-full border-2 border-ink px-2.5 text-xs font-bold text-ink shadow-[2px_2px_0_0_var(--ink)] md:inline-flex",
            role.tone,
          )}
        >
          <role.icon className="size-3.5" aria-hidden />
          {t.roles[me.user.role] ?? me.user.role}
        </span>

        <div className="ml-auto flex shrink-0 items-center gap-1.5 sm:gap-2">
          {sparks !== null && <SparksPill sparks={sparks} />}
          <div className="flex items-center gap-0.5 rounded-full bg-surface-2 p-1">
            <BellLink className="size-9 hover:bg-surface" />
            <LangSwitch pillId="lang-pill-top" className="hidden bg-transparent p-0 lg:flex" />
            <ThemeToggle className="hidden size-9 hover:bg-surface lg:grid" />
          </div>
          <AccountMenu me={me} />
        </div>
      </header>
    </div>
  );
}
