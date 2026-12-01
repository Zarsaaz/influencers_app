"use client";

import { Bell } from "lucide-react";
import Link from "next/link";
import { usePathname } from "next/navigation";
import { useCopy } from "@/components/providers";
import { cn } from "@/lib/cn";

/** Notifications entry. `unread` is wired to /notifications/unread-count in C5. */
export function BellLink({ unread = 0 }: { unread?: number }) {
  const t = useCopy().shell;
  const active = usePathname() === "/notifications";
  return (
    <Link
      href="/notifications"
      aria-label={unread > 0 ? `${t.notifications} (${unread})` : t.notifications}
      aria-current={active ? "page" : undefined}
      className={cn(
        "relative grid size-10 place-items-center rounded-full text-fg transition-colors hover:bg-surface-2",
        active && "bg-surface-2",
      )}
    >
      <Bell className="size-[18px]" aria-hidden />
      {unread > 0 && (
        <span
          aria-hidden
          className="absolute -right-0.5 -top-0.5 grid h-5 min-w-5 place-items-center rounded-full border-2 border-ink bg-pink px-1 font-mono text-[10px] font-bold text-ink"
        >
          {unread > 99 ? "99+" : unread}
        </span>
      )}
    </Link>
  );
}
