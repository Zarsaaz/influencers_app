"use client";

import { CalendarCheck2, Star } from "lucide-react";
import { usePrefs } from "@/components/providers";
import { fmt } from "@/i18n/format";
import { fmtNode } from "@/i18n/format-node";
import type { PaysOnTime, Rating } from "@/lib/api/types";
import { cn } from "@/lib/cn";

/** Filled star: chai fill, ink outline on cream (light), chai all over on dark. */
export const STAR_ON = "fill-chai text-ink dark:text-chai";
export const STAR_OFF = "fill-transparent text-muted";

/** "4.7": the API already rounds to one decimal; this only pins the trailing digit. */
export function formatStars(average: number): string {
  return average.toFixed(1);
}

/** Screen-reader sentence for a rating: "4.7 out of 5 from 3 reviews". */
export function useRatingSummary(rating: Rating): string {
  const t = usePrefs().t.rating;
  if (!rating.count || rating.average === null) return t.none;
  const avg = formatStars(rating.average);
  return rating.count === 1 ? fmt(t.summaryOne, { avg }) : fmt(t.summary, { avg, n: rating.count });
}

/**
 * A party's stars, inline: one filled star, the average (mono) and the review count. With no
 * reviews it renders nothing, unless `showNone` (profiles and party headers say "No reviews yet").
 */
export function RatingInline({
  rating,
  showNone = false,
  size = "sm",
  long = false,
  className,
}: {
  rating: Rating;
  showNone?: boolean;
  size?: "xs" | "sm" | "md";
  /** "3 reviews" instead of "(3)". */
  long?: boolean;
  className?: string;
}) {
  const t = usePrefs().t.rating;
  const summary = useRatingSummary(rating);
  const text = size === "xs" ? "text-xs" : size === "md" ? "text-base" : "text-sm";
  const icon = size === "md" ? "size-[18px]" : size === "xs" ? "size-3" : "size-3.5";

  if (!rating.count || rating.average === null) {
    if (!showNone) return null;
    return (
      <span className={cn("inline-flex items-center gap-1 text-muted", text, className)}>
        <Star className={cn(icon, STAR_OFF)} strokeWidth={2} aria-hidden />
        {t.none}
      </span>
    );
  }

  return (
    <span className={cn("inline-flex items-center gap-1 whitespace-nowrap", text, className)}>
      <Star className={cn(icon, STAR_ON)} strokeWidth={2} aria-hidden />
      <span aria-hidden className="font-mono font-semibold">
        {formatStars(rating.average)}
      </span>
      <span aria-hidden className="text-muted">
        {long
          ? rating.count === 1
            ? t.reviewsOne
            : fmtNode(t.reviews, { n: <span className="font-mono">{rating.count}</span> })
          : fmtNode(t.count, { n: <span className="font-mono">{rating.count}</span> })}
      </span>
      <span className="sr-only">{summary}</span>
    </span>
  );
}

/** Five stars for one review (read-only), with the score for screen readers. */
export function StarRow({ value, className }: { value: number; className?: string }) {
  const t = usePrefs().t.rating;
  return (
    <span className={cn("inline-flex items-center gap-0.5", className)}>
      {[1, 2, 3, 4, 5].map((n) => (
        <Star key={n} className={cn("size-4", n <= value ? STAR_ON : STAR_OFF)} strokeWidth={2} aria-hidden />
      ))}
      <span className="sr-only">{fmt(t.outOf, { n: value })}</span>
    </span>
  );
}

/**
 * A brand's pays-on-time record in one short line for cards: "92% paid on time", or "New brand"
 * under 2 paid deals (SPEC §4).
 */
export function PaysOnTimeShort({ pot, className }: { pot: PaysOnTime; className?: string }) {
  const t = usePrefs().t.dealList;
  const isNew = pot.label === "new" || pot.score === null;
  return (
    <span className={cn("inline-flex items-center gap-1 whitespace-nowrap text-sm", isNew && "text-muted", className)}>
      <CalendarCheck2 className="size-3.5 shrink-0" aria-hidden />
      {isNew ? t.paysNew : fmtNode(t.paysScore, { score: <span className="font-mono font-semibold">{pot.score}</span> })}
    </span>
  );
}
