"use client";

import { Settings } from "lucide-react";
import Link from "next/link";
import { usePathname } from "next/navigation";
import { Logo } from "@/components/layout/logo";
import { useCopy } from "@/components/providers";
import { cn } from "@/lib/cn";
import { isActive, type NavItem } from "./nav";

const itemClass = (active: boolean) =>
  cn(
    "flex h-11 items-center gap-3 rounded-full border-2 px-4 text-[15px] font-semibold transition-colors duration-150",
    active ? "border-ink bg-volt text-ink" : "border-transparent text-muted hover:bg-surface-2 hover:text-fg",
  );

/** Desktop rail (lg+). Phones get <BottomNav>. */
export function Sidebar({ items, home }: { items: NavItem[]; home: string }) {
  const t = useCopy();
  const pathname = usePathname();
  const settingsActive = pathname === "/settings";

  return (
    <aside className="hidden border-r-[length:var(--box-border)] border-line bg-surface lg:fixed lg:inset-y-0 lg:left-0 lg:z-40 lg:flex lg:w-64 lg:flex-col">
      <div className="flex h-16 shrink-0 items-center px-6">
        <Link href={home} aria-label={t.auth.home} className="text-2xl">
          <Logo />
        </Link>
      </div>
      <nav aria-label={t.shell.primaryNav} className="flex-1 overflow-y-auto px-3 py-4">
        <ul className="space-y-1">
          {items.map((item) => {
            const active = isActive(item, pathname);
            return (
              <li key={item.href}>
                <Link href={item.href} aria-current={active ? "page" : undefined} className={itemClass(active)}>
                  <item.icon className="size-[18px] shrink-0" aria-hidden />
                  {t.appNav[item.label]}
                </Link>
              </li>
            );
          })}
        </ul>
      </nav>
      <div className="border-t-[length:var(--box-border)] border-line px-3 py-4">
        <Link href="/settings" aria-current={settingsActive ? "page" : undefined} className={itemClass(settingsActive)}>
          <Settings className="size-[18px] shrink-0" aria-hidden />
          {t.shell.settings}
        </Link>
      </div>
    </aside>
  );
}
