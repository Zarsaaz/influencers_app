"use client";

import { Timer } from "lucide-react";
import { usePrefs } from "@/components/providers";
import { fmtNode } from "@/i18n/format-node";
import { cn } from "@/lib/cn";
import { formatKarachiDate, formatKarachiTime } from "@/lib/numbers";
import { useNow } from "@/lib/use-now";

type Units = { d: string; h: string; m: string; s: string };

/** 2d 5h · 5h 12m · 12m 30s: two units, the biggest first. */
export function formatRemaining(ms: number, u: Units): string {
  const total = Math.max(0, Math.floor(ms / 1000));
  const d = Math.floor(total / 86_400);
  const h = Math.floor((total % 86_400) / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  if (d > 0) return `${d}${u.d} ${h}${u.h}`;
  if (h > 0) return `${h}${u.h} ${m}${u.m}`;
  return `${m}${u.m} ${String(s).padStart(2, "0")}${u.s}`;
}

/**
 * Live time left until an offer's `expires_at` (72h after it was sent). Ticks every second; renders
 * the static reply-by time until mounted, so the server and first client render agree.
 */
export function Countdown({ expiresAt, className }: { expiresAt: string; className?: string }) {
  const t = usePrefs().t.deal;
  const now = useNow(1000);
  const at = Date.parse(expiresAt);
  const remaining = now === null ? null : at - now;
  const urgent = remaining !== null && remaining < 6 * 3600_000;
  const mono = (text: string) => <span className="font-mono tabular-nums">{text}</span>;
  const label =
    remaining === null
      ? mono(`${formatKarachiDate(expiresAt)}, ${formatKarachiTime(expiresAt)}`)
      : remaining <= 0
        ? t.expiring
        : fmtNode(t.left, { time: mono(formatRemaining(remaining, t.units)) });

  return (
    <span
      className={cn(
        "inline-flex items-center gap-1.5 whitespace-nowrap text-sm",
        urgent ? "font-semibold text-danger" : "text-muted",
        className,
      )}
    >
      <Timer className="size-3.5 shrink-0" aria-hidden />
      {/* Announce the value once, not every tick. */}
      <span aria-live="off">{label}</span>
    </span>
  );
}
