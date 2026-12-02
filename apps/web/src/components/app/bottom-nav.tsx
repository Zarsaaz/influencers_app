"use client";

import Link from "next/link";
import { usePathname } from "next/navigation";
import { useCopy } from "@/components/providers";
import { cn } from "@/lib/cn";
import { isActive, type NavItem } from "./nav";

/** Phone / tablet tab bar (below lg). */
export function BottomNav({ items }: { items: NavItem[] }) {
  const t = useCopy();
  const pathname = usePathname();

  return (
    <nav
      aria-label={t.shell.primaryNav}
      className="fixed inset-x-0 bottom-0 z-40 border-t-[length:var(--box-border)] border-line bg-surface pb-[env(safe-area-inset-bottom)] lg:hidden"
    >
      <ul
        className={cn(
          "mx-auto grid max-w-xl",
          items.length > 6 ? "grid-cols-7" : items.length > 5 ? "grid-cols-6" : "grid-cols-5",
        )}
      >
        {items.map((item) => {
          const active = isActive(item, pathname);
          return (
            <li key={item.href}>
              <Link
                href={item.href}
                aria-current={active ? "page" : undefined}
                className={cn(
                  "flex h-16 flex-col items-center justify-center gap-1 text-[11px] font-semibold transition-colors",
                  active ? "text-fg" : "text-muted hover:text-fg",
                )}
              >
                <span
                  className={cn(
                    "grid h-7 w-12 place-items-center rounded-full border-2",
                    active ? "border-ink bg-volt text-ink" : "border-transparent",
                  )}
                  aria-hidden
                >
                  <item.icon className="size-[18px]" />
                </span>
                <span className="max-w-full truncate px-0.5">{t.appNav[item.label]}</span>
              </Link>
            </li>
          );
        })}
      </ul>
    </nav>
  );
}
