"use client";

import { Ellipsis, type LucideIcon } from "lucide-react";
import Link from "next/link";
import { usePathname } from "next/navigation";
import { useEffect, useId, useRef, useState } from "react";
import { useCopy } from "@/components/providers";
import { fmt } from "@/i18n/format";
import { cn } from "@/lib/cn";
import { isActive, type NavItem } from "./nav";
import type { QueueCounts } from "./sidebar";

/**
 * Phone / tablet tab bar (below lg): a solid dock floating above the bottom edge, like the top bar.
 * Five slots at most. Roles with more areas (admins have eight) keep the `phone` items and put the
 * rest behind "More", a small menu that opens above the dock.
 */
export function BottomNav({ items, queues }: { items: NavItem[]; queues?: QueueCounts }) {
  const t = useCopy();
  const pathname = usePathname();
  const docked = items.filter((i) => i.phone);
  const overflow = items.filter((i) => !i.phone);
  const count = (item: NavItem) => (item.queue ? (queues?.[item.queue] ?? 0) : 0);

  return (
    <nav
      aria-label={t.shell.primaryNav}
      className="fixed inset-x-[var(--gap)] bottom-[calc(var(--gap)+env(safe-area-inset-bottom))] z-40 rounded-[26px] border-[length:var(--box-border)] border-line bg-surface shadow-[var(--box-shadow-rest)] lg:hidden"
    >
      <ul className={cn("mx-auto grid max-w-xl px-1", overflow.length ? "grid-cols-5" : docked.length > 5 ? "grid-cols-6" : "grid-cols-5")}>
        {docked.map((item) => (
          <li key={item.href}>
            <Tab
              href={item.href}
              icon={item.icon}
              label={t.appNav[item.label]}
              active={isActive(item, pathname)}
              count={count(item)}
              urgent={item.queue === "reports" || item.queue === "disputes"}
            />
          </li>
        ))}
        {overflow.length > 0 && (
          <li className="relative">
            <More items={overflow} count={count} />
          </li>
        )}
      </ul>
    </nav>
  );
}

const tabClass = (active: boolean) =>
  cn(
    "group flex h-16 w-full flex-col items-center justify-center gap-1 text-[11px] font-semibold transition-colors",
    active ? "text-fg" : "text-muted hover:text-fg",
  );

function TabIcon({ icon: Icon, active, dot }: { icon: LucideIcon; active: boolean; dot?: "urgent" | "quiet" | null }) {
  return (
    <span
      className={cn(
        "relative grid h-7 w-12 place-items-center rounded-full border-2 transition-colors",
        active ? "border-ink bg-volt text-ink" : "border-transparent group-hover:bg-surface-2",
      )}
      aria-hidden
    >
      <Icon className="size-[18px]" />
      {dot && (
        <span
          className={cn(
            "absolute -top-1 right-1.5 size-2.5 rounded-full border-2 border-surface",
            dot === "urgent" ? "bg-pink" : "bg-muted",
          )}
        />
      )}
    </span>
  );
}

function Tab({
  href,
  icon,
  label,
  active,
  count,
  urgent,
}: {
  href: string;
  icon: LucideIcon;
  label: string;
  active: boolean;
  count: number;
  urgent: boolean;
}) {
  const t = useCopy().shell;
  return (
    <Link href={href} aria-current={active ? "page" : undefined} className={tabClass(active)}>
      <TabIcon icon={icon} active={active} dot={count > 0 ? (urgent ? "urgent" : "quiet") : null} />
      <span className="max-w-full truncate px-0.5">{label}</span>
      {count > 0 && <span className="sr-only">{`, ${fmt(t.queueCount, { n: count })}`}</span>}
    </Link>
  );
}

/** "More": a disclosure menu above the dock with the remaining areas (closes on route change, Escape, outside tap). */
function More({ items, count }: { items: NavItem[]; count: (item: NavItem) => number }) {
  const t = useCopy();
  const pathname = usePathname();
  const [open, setOpen] = useState(false);
  const panelId = useId();
  const wrapRef = useRef<HTMLDivElement>(null);
  const buttonRef = useRef<HTMLButtonElement>(null);
  const active = items.some((i) => isActive(i, pathname));
  const waiting = items.reduce((n, i) => n + count(i), 0);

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

  return (
    <div ref={wrapRef}>
      <button
        ref={buttonRef}
        type="button"
        aria-expanded={open}
        aria-controls={panelId}
        onClick={() => setOpen((v) => !v)}
        className={tabClass(active || open)}
      >
        <TabIcon icon={Ellipsis} active={active} dot={waiting > 0 ? "quiet" : null} />
        <span className="max-w-full truncate px-0.5">{t.shell.more}</span>
      </button>
      {open && (
        <div
          id={panelId}
          role="group"
          aria-label={t.shell.moreMenu}
          className="absolute bottom-[calc(100%+0.75rem)] right-0 z-50 w-[min(16rem,calc(100vw-2rem))] rounded-3xl border-2 border-ink bg-surface p-2 shadow-[4px_4px_0_0_var(--pop-shadow)]"
        >
          <ul className="space-y-0.5">
            {items.map((item) => {
              const on = isActive(item, pathname);
              const n = count(item);
              return (
                <li key={item.href}>
                  <Link
                    href={item.href}
                    aria-current={on ? "page" : undefined}
                    className={cn(
                      "flex h-11 items-center gap-3 rounded-2xl border-2 px-3 text-[15px] font-semibold transition-colors",
                      on ? "border-ink bg-volt text-ink" : "border-transparent hover:bg-surface-2",
                    )}
                  >
                    <item.icon className={cn("size-[18px]", !on && "text-muted")} aria-hidden />
                    <span className="flex-1">{t.appNav[item.label]}</span>
                    {n > 0 && (
                      <span className="rounded-full bg-surface-2 px-1.5 font-mono text-xs font-semibold tabular-nums text-fg">
                        <span aria-hidden>{n}</span>
                        <span className="sr-only">{fmt(t.shell.queueCount, { n })}</span>
                      </span>
                    )}
                  </Link>
                </li>
              );
            })}
          </ul>
        </div>
      )}
    </div>
  );
}
