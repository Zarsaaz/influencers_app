"use client";

import { Settings, type LucideIcon } from "lucide-react";
import Link from "next/link";
import { usePathname } from "next/navigation";
import { LogoMark } from "@/components/layout/logo";
import { useCopy } from "@/components/providers";
import { fmt } from "@/i18n/format";
import { cn } from "@/lib/cn";
import { site } from "@/lib/site";
import { isActive, type AdminQueue, type NavItem } from "./nav";

export const SIDEBAR_ID = "app-sidebar";

/** Queue sizes for the admin items (reports, disputes, unverified brands); null while unknown. */
export type QueueCounts = Partial<Record<AdminQueue, number>> | null;

/**
 * Desktop navigation (lg+), a solid box floating beside the content; phones get <BottomNav>.
 *
 * Expanded: logo + labels. Collapsed: an 80px icon rail with the logo mark, each item named by its
 * (faded, still accessible) label and a tooltip on hover or keyboard focus. Icons sit at the same x
 * in both states, so only the labels fade while the width animates; nothing jumps.
 */
export function Sidebar({
  items,
  home,
  collapsed,
  queues,
}: {
  items: NavItem[];
  home: string;
  collapsed: boolean;
  queues?: QueueCounts;
}) {
  const t = useCopy();
  const pathname = usePathname();

  return (
    <aside
      id={SIDEBAR_ID}
      aria-label={t.shell.sidebar}
      data-collapsed={collapsed || undefined}
      className={cn(
        "group/side fixed bottom-[var(--gap)] left-[var(--gap)] top-[var(--gap)] z-40 hidden w-[var(--sidebar-w)] flex-col rounded-[28px] border-[length:var(--box-border)] border-line bg-surface shadow-[var(--box-shadow-rest)] lg:flex",
        "transition-[width] duration-300 ease-[cubic-bezier(0.16,1,0.3,1)] motion-reduce:transition-none",
      )}
    >
      <div className="flex h-16 shrink-0 items-center overflow-hidden pl-[23px]">
        <Link href={home} aria-label={t.auth.home} className="inline-flex items-center gap-[0.22em] text-2xl leading-none">
          <LogoMark className="size-[1.1em]" />
          <span
            aria-hidden
            className="inline-flex items-baseline whitespace-nowrap transition-opacity duration-200 group-data-[collapsed]/side:opacity-0"
          >
            <span className="font-display font-extrabold tracking-[-0.04em]">{site.wordmark.first}</span>
            <span className="font-serif italic text-accent-text">{site.wordmark.second}</span>
          </span>
        </Link>
      </div>

      <nav
        aria-label={t.shell.primaryNav}
        className={cn("min-h-0 flex-1 px-4 py-3", collapsed ? "overflow-visible" : "overflow-y-auto [scrollbar-width:thin]")}
      >
        <ul className="space-y-1">
          {items.map((item) => (
            <li key={item.href}>
              <RailLink
                href={item.href}
                icon={item.icon}
                label={t.appNav[item.label]}
                active={isActive(item, pathname)}
                collapsed={collapsed}
                count={item.queue ? (queues?.[item.queue] ?? null) : null}
                urgent={item.queue === "reports" || item.queue === "disputes"}
              />
            </li>
          ))}
        </ul>
      </nav>

      <div className="px-4 pb-4 pt-2">
        <RailLink
          href="/settings"
          icon={Settings}
          label={t.shell.settings}
          active={pathname === "/settings"}
          collapsed={collapsed}
        />
      </div>
    </aside>
  );
}

function RailLink({
  href,
  icon: Icon,
  label,
  active,
  collapsed,
  count = null,
  urgent = false,
}: {
  href: string;
  icon: LucideIcon;
  label: string;
  active: boolean;
  collapsed: boolean;
  count?: number | null;
  urgent?: boolean;
}) {
  const t = useCopy().shell;
  const waiting = count !== null && count > 0;
  return (
    <div className="group/item relative">
      <Link
        href={href}
        aria-current={active ? "page" : undefined}
        className={cn(
          // pl-[11px] + the 2px border puts the icon where the 44px collapsed button centres it.
          "relative flex h-11 items-center gap-3 overflow-hidden rounded-full border-2 pl-[11px] pr-3 text-[15px] font-semibold transition-colors duration-150",
          active ? "border-ink bg-volt text-ink" : "border-transparent text-muted hover:bg-surface-2 hover:text-fg",
        )}
      >
        <Icon className="size-[18px] shrink-0" aria-hidden />
        <span className="min-w-0 flex-1 whitespace-nowrap transition-opacity duration-200 group-data-[collapsed]/side:opacity-0">
          {label}
        </span>
        {waiting && (
          <>
            <span className="sr-only">{`, ${fmt(t.queueCount, { n: count })}`}</span>
            <span
              aria-hidden
              className={cn(
                "shrink-0 rounded-full px-1.5 font-mono text-xs font-semibold tabular-nums transition-opacity duration-200 group-data-[collapsed]/side:opacity-0",
                active ? "bg-ink/10" : urgent ? "border border-ink bg-pink text-ink" : "bg-surface-2 text-fg",
              )}
            >
              {count > 99 ? "99+" : count}
            </span>
          </>
        )}
      </Link>
      {collapsed && waiting && (
        <span
          aria-hidden
          className={cn(
            "pointer-events-none absolute right-0.5 top-0.5 size-3 rounded-full border-2 border-surface",
            urgent ? "bg-pink" : "bg-muted",
          )}
        />
      )}
      {collapsed && (
        // Sighted hover / keyboard-focus label for the icon rail; the link's own text is its name.
        <span
          aria-hidden
          className="pointer-events-none absolute left-full top-1/2 z-50 ml-6 -translate-y-1/2 whitespace-nowrap rounded-xl border-2 border-ink bg-fg px-3 py-1.5 text-sm font-semibold text-bg opacity-0 shadow-[3px_3px_0_0_var(--ink)] transition-opacity duration-150 group-hover/item:opacity-100 group-hover/item:delay-150 group-has-[:focus-visible]/item:opacity-100"
        >
          {label}
          {waiting && <span className="ml-2 font-mono tabular-nums">{count}</span>}
        </span>
      )}
    </div>
  );
}
