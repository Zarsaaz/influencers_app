"use client";

import {
  Ban,
  BadgeCheck,
  CircleCheck,
  CircleDashed,
  CircleX,
  Clock,
  Flag,
  Hourglass,
  Banknote,
  PencilLine,
  Send,
  Undo2,
  type LucideIcon,
} from "lucide-react";
import { usePrefs } from "@/components/providers";
import { keyLabel } from "@/features/creator/labels";
import { fmt } from "@/i18n/format";
import type { Compensation, Deliverable, DealStatus, Options } from "@/lib/api/types";
import { cn } from "@/lib/cn";
import { formatPkr } from "@/lib/money";
import type { Lang } from "@/lib/site";

// Bright fills always carry ink text; the icon and the word carry the meaning, not the colour.
const STATUS: Record<DealStatus, { icon: LucideIcon; className: string }> = {
  offered: { icon: Send, className: "border-ink bg-lilac text-ink" },
  accepted: { icon: CircleCheck, className: "border-ink bg-volt text-ink" },
  submitted: { icon: Hourglass, className: "border-ink bg-chai text-ink" },
  approved: { icon: BadgeCheck, className: "border-ink bg-volt text-ink" },
  paid: { icon: Banknote, className: "border-ink bg-volt text-ink" },
  completed: { icon: CircleCheck, className: "border-ink bg-cream text-ink" },
  declined: { icon: CircleX, className: "border-line bg-transparent text-muted" },
  withdrawn: { icon: Undo2, className: "border-line bg-transparent text-muted" },
  cancelled: { icon: Ban, className: "border-line bg-transparent text-muted" },
  expired: { icon: Clock, className: "border-line bg-transparent text-muted" },
  disputed: { icon: Flag, className: "border-ink bg-pink text-ink" },
};

/** Deal status as a small solid chip. `revision` (accepted + a revision note) reads "Revision requested". */
export function DealStatusChip({
  status,
  revision = false,
  className,
}: {
  status: DealStatus;
  revision?: boolean;
  className?: string;
}) {
  const t = usePrefs().t.deal;
  const { icon: Icon, className: tone } = revision
    ? { icon: PencilLine, className: "border-ink bg-chai text-ink" }
    : (STATUS[status] ?? { icon: CircleDashed, className: "border-line text-fg" });
  return (
    <span
      className={cn(
        "inline-flex h-7 items-center gap-1.5 whitespace-nowrap rounded-full border-2 px-2.5 text-xs font-semibold",
        tone,
        className,
      )}
    >
      <Icon className="size-3.5 shrink-0" aria-hidden /> {revision ? t.revision : (t.statuses[status] ?? status)}
    </span>
  );
}

/** The timeline icon for a status. */
export function statusIcon(status: DealStatus): LucideIcon {
  return STATUS[status]?.icon ?? CircleDashed;
}

/** "1 × Reel, 2 × Story": deliverable kinds use the `/options` labels in the reader's language. */
export function deliverablesText(
  deliverables: Pick<Deliverable, "kind" | "count">[],
  options: Options | null | undefined,
  lang: Lang,
  template: string,
): string {
  return deliverables
    .map((d) => fmt(template, { count: d.count, kind: keyLabel(d.kind, options?.deliverable_kinds, lang) ?? d.kind }))
    .join(", ");
}

/** What the creator gets, in short: "Rs 15,000", "Rs 15,000 + product" or "Product" (only digits in mono). */
export function PayAmount({
  deal,
  className,
}: {
  deal: { compensation: Compensation; amount_paisa: number | null };
  className?: string;
}) {
  const t = usePrefs().t.deal;
  if (deal.compensation === "barter" || deal.amount_paisa === null) {
    return <span className={cn("font-semibold", className)}>{t.product}</span>;
  }
  return (
    <span className={cn("whitespace-nowrap font-semibold", className)}>
      <span className="font-mono">{formatPkr(deal.amount_paisa)}</span>
      {deal.compensation === "paid_plus_product" && <span className="font-normal text-muted"> {t.plusProduct}</span>}
    </span>
  );
}
