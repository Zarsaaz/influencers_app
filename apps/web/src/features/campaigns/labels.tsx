"use client";

import { BookmarkCheck, CircleCheck, CircleX, Hourglass, Lock, Send, Timer, type LucideIcon } from "lucide-react";
import { usePrefs } from "@/components/providers";
import { keyLabel } from "@/features/creator/labels";
import { fmt } from "@/i18n/format";
import { fmtNode } from "@/i18n/format-node";
import type { ApplicationStatus, Campaign, Compensation, Options } from "@/lib/api/types";
import { cn } from "@/lib/cn";
import { addDays, karachiToday } from "@/lib/dates";
import { formatPkr } from "@/lib/money";
import { formatDay } from "@/lib/numbers";
import type { Lang } from "@/lib/site";
import { useNow } from "@/lib/use-now";

/** A campaign's page for the viewer's role. */
export function campaignHref(role: "brand" | "creator", id: string): string {
  return `/${role}/campaigns/${id}`;
}

const chip = "inline-flex h-7 items-center gap-1.5 whitespace-nowrap rounded-full border-2 px-2.5 text-xs font-semibold";

/**
 * Open / Ended / Closed. "Ended" is an open campaign past its deadline (it no longer takes
 * applications, but the brand never closed it).
 */
export function CampaignStatusChip({
  campaign,
  className,
}: {
  campaign: Pick<Campaign, "status" | "is_open">;
  className?: string;
}) {
  const t = usePrefs().t.campaign;
  if (campaign.status === "open" && campaign.is_open) {
    return (
      <span className={cn(chip, "border-ink bg-volt text-ink", className)}>
        <CircleCheck className="size-3.5 shrink-0" aria-hidden /> {t.statuses.open}
      </span>
    );
  }
  return (
    <span className={cn(chip, "border-line bg-transparent text-muted", className)}>
      <Lock className="size-3.5 shrink-0" aria-hidden /> {campaign.status === "open" ? t.ended : t.statuses.closed}
    </span>
  );
}

// Bright fills carry ink text; the icon and the word carry the meaning, not the colour.
const APP_STATUS: Record<ApplicationStatus, { icon: LucideIcon; className: string }> = {
  pending: { icon: Hourglass, className: "border-ink bg-lilac text-ink" },
  shortlisted: { icon: BookmarkCheck, className: "border-ink bg-chai text-ink" },
  converted: { icon: Send, className: "border-ink bg-volt text-ink" },
  rejected: { icon: CircleX, className: "border-line bg-transparent text-muted" },
};

export function applicationStatusIcon(status: ApplicationStatus): LucideIcon {
  return APP_STATUS[status]?.icon ?? Hourglass;
}

/** Application status as a small solid chip. `side` picks the wording ("Applied" reads better to creators). */
export function ApplicationStatusChip({
  status,
  side = "brand",
  className,
}: {
  status: ApplicationStatus;
  side?: "brand" | "creator";
  className?: string;
}) {
  const t = usePrefs().t.campaign;
  const { icon: Icon, className: tone } = APP_STATUS[status] ?? APP_STATUS.pending;
  const label = side === "creator" ? t.myStatuses[status] : t.appStatuses[status];
  return (
    <span className={cn(chip, tone, className)}>
      <Icon className="size-3.5 shrink-0" aria-hidden /> {label ?? status}
    </span>
  );
}

/** "Fashion · Lahore" or "Fashion · Any city". */
export function campaignPlace(
  campaign: { niche: string; city: string | null },
  options: Options | null | undefined,
  lang: Lang,
  anyCity: string,
): { niche: string; city: string } {
  return {
    niche: keyLabel(campaign.niche, options?.niches, lang) ?? campaign.niche,
    city: campaign.city ? (keyLabel(campaign.city, options?.cities, lang) ?? campaign.city) : anyCity,
  };
}

/** What a creator gets: "Rs 20,000 per creator", "Rs 20,000 + product" or "Product" (only digits in mono). */
export function CampaignPay({
  campaign,
  perCreator = true,
  className,
}: {
  campaign: { compensation: Compensation; budget_per_creator_paisa: number | null };
  perCreator?: boolean;
  className?: string;
}) {
  const { t: all } = usePrefs();
  const t = all.campaign;
  const amount = campaign.budget_per_creator_paisa;
  if (campaign.compensation === "barter" || amount === null) {
    return <span className={cn("font-semibold", className)}>{t.productOnly}</span>;
  }
  const money = <span className="font-mono">{formatPkr(amount)}</span>;
  return (
    <span className={cn("font-semibold", className)}>
      {campaign.compensation === "paid_plus_product"
        ? fmtNode(t.payPlusProduct, { amount: money })
        : perCreator
          ? fmtNode(t.perCreator, { amount: money })
          : money}
    </span>
  );
}

/** Whole days from `today` to `deadline` (both `YYYY-MM-DD`): 0 on the last day, negative after it. */
export function daysUntil(deadline: string, today: string): number {
  const a = Date.parse(`${today}T00:00:00Z`);
  const b = Date.parse(`${deadline}T00:00:00Z`);
  if (Number.isNaN(a) || Number.isNaN(b)) return 0;
  return Math.round((b - a) / 86_400_000);
}

/**
 * "Apply by 20 Dec · 18 days left" (the deadline is the last day to apply, Asia/Karachi). The days
 * left appear after mount, so the server and first client render agree; under 3 days it turns urgent.
 * A campaign that no longer takes applications shows "Closed on …" instead.
 */
export function ApplyBy({
  deadline,
  isOpen,
  status = "open",
  label = "applyBy",
  className,
}: {
  deadline: string;
  isOpen: boolean;
  /** A `closed` campaign was closed by its brand (maybe before the deadline): no date then. */
  status?: Campaign["status"];
  label?: "applyBy" | "closes";
  className?: string;
}) {
  const t = usePrefs().t.campaign;
  const now = useNow(60_000);
  const date = <span className="font-mono">{formatDay(deadline, deadline.slice(0, 4) !== String(new Date().getFullYear()))}</span>;
  if (!isOpen) {
    return (
      <span className={cn("inline-flex items-center gap-1.5 text-sm text-muted", className)}>
        <Timer className="size-3.5 shrink-0" aria-hidden />
        {status === "closed" ? t.closedNow : fmtNode(t.endedOn, { date })}
      </span>
    );
  }
  const left = now === null ? null : daysUntil(deadline, karachiToday(now));
  const urgent = left !== null && left <= 2;
  return (
    <span
      className={cn(
        "inline-flex flex-wrap items-center gap-x-1.5 text-sm",
        urgent ? "font-semibold text-danger" : "text-muted",
        className,
      )}
    >
      <Timer className="size-3.5 shrink-0" aria-hidden />
      <span>{fmtNode(label === "closes" ? t.closes : t.applyBy, { date })}</span>
      {left !== null && left >= 0 && (
        <span className="whitespace-nowrap">
          {" · "}
          {left === 0
            ? t.lastDay
            : left === 1
              ? t.oneDayLeft
              : fmtNode(t.daysLeft, { n: <span className="font-mono">{left}</span> })}
        </span>
      )}
    </span>
  );
}

/** Default post-by date for an offer made from a campaign: its deadline when still ahead, else two weeks out. */
export function offerDeadlineFrom(campaignDeadline: string, today: string): string {
  const min = addDays(today, 1);
  const max = addDays(today, 180);
  return campaignDeadline >= min && campaignDeadline <= max ? campaignDeadline : addDays(today, 14);
}

/** "{count} × {kind}" list for a campaign's deliverables. */
export function useDeliverablesLine(
  deliverables: { kind: string; count: number }[],
  options: Options | null | undefined,
): string {
  const { t: all, lang } = usePrefs();
  return deliverables
    .map((d) => fmt(all.deal.deliverable, { count: d.count, kind: keyLabel(d.kind, options?.deliverable_kinds, lang) ?? d.kind }))
    .join(", ");
}
