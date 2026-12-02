"use client";

import { Bell } from "lucide-react";
import Link from "next/link";
import { usePathname } from "next/navigation";
import { useCopy } from "@/components/providers";
import { useUnreadCount } from "@/features/notifications/api";
import { cn } from "@/lib/cn";

/**
 * Notifications entry with the unread count (`GET /notifications/unread-count`, every 60s while the
 * tab is visible). Marking read anywhere drops the count optimistically through the shared query.
 */
export function BellLink({ className }: { className?: string }) {
  const t = useCopy().shell;
  const active = usePathname() === "/notifications";
  const unread = useUnreadCount().data?.count ?? 0;
  return (
    <Link
      href="/notifications"
      aria-label={unread > 0 ? `${t.notifications} (${unread})` : t.notifications}
      aria-current={active ? "page" : undefined}
      className={cn(
        "tap-target relative grid size-10 place-items-center rounded-full text-fg transition-colors hover:bg-surface-2",
        className,
        // Inside the top bar's well (surface-2), the current page lifts to the surface colour.
        active && "bg-surface",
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
