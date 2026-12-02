"use client";

import { Banknote, Image as ImageIcon, MapPin, Rocket, Send } from "lucide-react";
import Link from "next/link";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { usePrefs } from "@/components/providers";
import { buttonClasses } from "@/components/ui/button";
import { Sticker } from "@/components/ui/sticker";
import { Avatar } from "@/features/creator/avatar";
import { keyLabel, reasonText } from "@/features/creator/labels";
import { ToneIcon } from "@/features/creator/realness-card";
import { RatingInline } from "@/features/trust/rating";
import { fmt } from "@/i18n/format";
import { fmtNode } from "@/i18n/format-node";
import type { CreatorCard, Options, RealnessBand } from "@/lib/api/types";
import { cn } from "@/lib/cn";
import { formatPkr } from "@/lib/money";
import { formatCompact, formatPercent } from "@/lib/numbers";
import { offerHref } from "./api";

export function creatorHref(username: string): string {
  return `/brand/creators/${encodeURIComponent(username)}`;
}

/** Lowest asking rate across reel, story and post, or null when the creator lists none. */
export function lowestRate(rates: CreatorCard["rates"] | null | undefined): number | null {
  const values = [rates?.reel_paisa, rates?.story_paisa, rates?.post_paisa].filter(
    (v): v is number => typeof v === "number",
  );
  return values.length ? Math.min(...values) : null;
}

/** Real-ness band of a score, as the API bands it: `high` ≥ 75, `medium` 50 to 74, `low` < 50. */
export function bandFor(score: number | null | undefined): RealnessBand | null {
  if (score === null || score === undefined) return null;
  return score >= 75 ? "high" : score >= 50 ? "medium" : "low";
}

// Ink text on every fill (AA in both themes); the label carries the meaning, not the colour.
const BAND_FILL: Record<RealnessBand, string> = { high: "bg-volt", medium: "bg-lilac", low: "bg-pink" };

/** "High / Medium / Low" Real-ness band as a small solid chip. */
export function BandChip({ band, className }: { band: RealnessBand | null | undefined; className?: string }) {
  const t = usePrefs().t.card;
  if (!band) return null;
  return (
    <span
      className={cn(
        "inline-flex h-5 items-center whitespace-nowrap rounded-full border-2 border-ink px-2 text-[11px] font-bold leading-none text-ink",
        BAND_FILL[band],
        className,
      )}
    >
      {t.bands[band] ?? band}
    </span>
  );
}

/** Creator Pass search boost (SPEC §6), shown on cards that got it. */
export function BoostedMark({ className }: { className?: string }) {
  const t = usePrefs().t.card;
  return (
    <span
      className={cn(
        "inline-flex items-center gap-1 rounded-full bg-ink px-2.5 py-0.5 text-[11px] font-semibold text-cream",
        className,
      )}
    >
      <Rocket className="size-3" aria-hidden /> {t.boosted}
    </span>
  );
}

// Solid fills for missing or broken thumbnails (ink icon on top).
const FILLS = ["bg-lilac", "bg-chai", "bg-pink", "bg-volt", "bg-cream"];

/** A post thumbnail that turns into a solid tile when the URL is missing or fails to load. */
export function Thumb({ src, index, className }: { src: string | null | undefined; index: number; className?: string }) {
  const [failed, setFailed] = useState(false);
  const ref = useRef<HTMLImageElement>(null);
  // A thumbnail that failed before hydration never reaches React's onError: check once on mount.
  useEffect(() => {
    const img = ref.current;
    if (img && img.complete && img.naturalWidth === 0) setFailed(true);
  }, []);
  const showImage = Boolean(src) && !failed;
  return (
    <span
      aria-hidden
      className={cn("relative block overflow-hidden", showImage ? "bg-surface-2" : FILLS[index % FILLS.length], className)}
    >
      {showImage ? (
        // eslint-disable-next-line @next/next/no-img-element
        <img
          ref={ref}
          src={src ?? undefined}
          alt=""
          loading="lazy"
          decoding="async"
          referrerPolicy="no-referrer"
          draggable={false}
          onError={() => setFailed(true)}
          className="size-full object-cover"
        />
      ) : (
        <span className="absolute inset-0 grid place-items-center text-ink">
          <ImageIcon className="size-7" strokeWidth={1.75} />
        </span>
      )}
    </span>
  );
}

/** The 3-up strip of recent posts at the top of a card (solid tiles when there are none). */
export function ThumbStrip({ creator, className }: { creator: CreatorCard; className?: string }) {
  const thumbs = creator.recent_thumbnails.slice(0, 3);
  const cells = [0, 1, 2].map((i) => ({ key: thumbs[i]?.id ?? `empty-${i}`, src: thumbs[i]?.thumbnail_url ?? null }));
  return (
    <div className={cn("grid grid-cols-3 divide-x-2 divide-ink border-b-2 border-ink", className)}>
      {cells.map((cell, i) => (
        <Thumb key={cell.key} src={cell.src} index={i + creator.username.length} className="h-full" />
      ))}
    </div>
  );
}

/**
 * Discovery result: recent posts, who it is, the numbers a brand decides on (followers, engagement,
 * Real-ness with its band), the top reasons and the lowest rate. The name is a stretched link to the
 * in-app profile; "Send offer" sits above it.
 */
export function CreatorGridCard({ creator, options }: { creator: CreatorCard; options: Options | null | undefined }) {
  const { t: all, lang } = usePrefs();
  const t = all.card;
  const niche = keyLabel(creator.niche, options?.niches, lang);
  const city = keyLabel(creator.city, options?.cities, lang);
  const from = lowestRate(creator.rates);
  const reasons = creator.top_reasons.slice(0, 2);

  return (
    <article
      className={cn(
        "box @container relative flex h-full flex-col overflow-hidden rounded-3xl",
        "transition-[transform,box-shadow] duration-200 ease-out hover:-translate-y-1 hover:shadow-[6px_6px_0_0_var(--box-hover-shadow)]",
        "has-[a[data-card-link]:focus-visible]:outline has-[a[data-card-link]:focus-visible]:outline-[3px] has-[a[data-card-link]:focus-visible]:outline-offset-4 has-[a[data-card-link]:focus-visible]:outline-[var(--focus)]",
      )}
    >
      <div className="relative">
        <ThumbStrip creator={creator} className="h-24 @xs:h-28" />
        {creator.boosted && <BoostedMark className="absolute right-3 top-3" />}
      </div>

      <div className="flex flex-1 flex-col px-4 pb-4">
        <div className="-mt-7 flex items-end gap-3">
          <Avatar
            src={creator.profile_picture_url}
            name={creator.display_name || creator.username}
            className="size-14 text-2xl"
          />
        </div>
        <h3 className="mt-2 truncate font-display text-lg font-bold leading-tight tracking-tight">
          <Link
            href={creatorHref(creator.username)}
            data-card-link
            className="outline-none after:absolute after:inset-0 after:content-[''] focus-visible:outline-none"
          >
            {creator.display_name}
          </Link>
        </h3>
        <p className="flex min-w-0 items-center gap-2 text-sm text-muted">
          <span className="truncate">@{creator.username}</span>
          <RatingInline rating={creator.rating} className="shrink-0 text-fg" />
        </p>

        <div className="mt-3 flex flex-wrap items-center gap-x-2.5 gap-y-2">
          {niche && (
            <Sticker color="cream" rotate={-2}>
              {niche}
            </Sticker>
          )}
          {creator.paid_only && (
            <Sticker color="volt" icon={<Banknote />} rotate={2}>
              {t.paidOnly}
            </Sticker>
          )}
          {city && (
            <span className="inline-flex items-center gap-1 text-sm font-medium text-muted">
              <MapPin className="size-3.5" aria-hidden /> {city}
            </span>
          )}
        </div>

        <dl className="mt-4 grid grid-cols-3 divide-x-2 divide-surface rounded-2xl bg-surface-2">
          <CardStat label={t.followers}>{formatCompact(creator.followers_count)}</CardStat>
          <CardStat label={t.engagement}>
            {creator.engagement_rate === null ? "-" : formatPercent(creator.engagement_rate, 1)}
          </CardStat>
          <CardStat label={t.realness}>
            {creator.realness === null ? (
              <span className="font-sans text-sm font-semibold">{t.noScore}</span>
            ) : (
              <span className="flex flex-col items-start gap-1">
                <span>{creator.realness}</span>
                <BandChip band={creator.band} />
              </span>
            )}
          </CardStat>
        </dl>

        {reasons.length > 0 && (
          <ul className="mt-4 space-y-2 text-sm leading-snug">
            {reasons.map((r, i) => (
              <li key={`${r.key}-${i}`} className="flex gap-2">
                <ToneIcon tone={r.tone} />
                <span className="line-clamp-2">{reasonText(r, all.realness)}</span>
              </li>
            ))}
          </ul>
        )}

        <div className="mt-auto flex flex-wrap items-center justify-between gap-3 pt-5">
          <p className="text-sm text-muted">
            {from === null
              ? t.askRate
              : fmtNode(t.from, { amount: <span className="font-mono font-semibold text-fg">{formatPkr(from)}</span> })}
          </p>
          <Link
            href={offerHref(creator.username)}
            aria-label={fmt(t.sendOfferTo, { name: creator.display_name })}
            className={buttonClasses("volt", "sm", "relative z-10 shrink-0")}
          >
            <Send className="size-4" aria-hidden /> {t.sendOffer}
          </Link>
        </div>
      </div>
    </article>
  );
}

function CardStat({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="flex min-w-0 flex-col-reverse justify-end gap-1 px-2.5 py-3 @xs:px-3">
      <dt className="truncate text-xs font-medium text-muted">{label}</dt>
      <dd className="font-mono text-base font-semibold tracking-tight @xs:text-lg">{children}</dd>
    </div>
  );
}

/** One row on the dashboard's "Recommended creators": avatar, name, niche and Real-ness. */
export function CreatorCompactCard({ creator, options }: { creator: CreatorCard; options: Options | null | undefined }) {
  const { t: all, lang } = usePrefs();
  const t = all.card;
  const niche = keyLabel(creator.niche, options?.niches, lang);
  const city = keyLabel(creator.city, options?.cities, lang);
  const band = creator.band ? (t.bands[creator.band] ?? creator.band) : "";

  return (
    <li className="relative flex items-center gap-3 rounded-2xl border-2 border-line bg-bg p-3 transition-[transform,border-color] duration-150 hover:-translate-y-0.5 hover:border-fg has-[a:focus-visible]:outline has-[a:focus-visible]:outline-[3px] has-[a:focus-visible]:outline-offset-2 has-[a:focus-visible]:outline-[var(--focus)]">
      <Avatar
        src={creator.profile_picture_url}
        name={creator.display_name || creator.username}
        className="size-12 text-xl"
      />
      <div className="min-w-0 flex-1">
        <Link
          href={creatorHref(creator.username)}
          className="block truncate font-semibold outline-none after:absolute after:inset-0 after:content-[''] focus-visible:outline-none"
        >
          {creator.display_name}
        </Link>
        <p className="truncate text-sm text-muted">
          {[niche, city].filter(Boolean).join(" · ") || `@${creator.username}`}
        </p>
        <p className="mt-0.5 flex items-center gap-2 text-xs text-muted">
          <span className="font-mono">
            {formatCompact(creator.followers_count)} <span className="font-sans">{t.followers.toLowerCase()}</span>
          </span>
          <RatingInline rating={creator.rating} size="xs" className="text-fg" />
        </p>
      </div>
      <div className="flex shrink-0 flex-col items-end gap-1">
        {creator.realness === null ? (
          <span className="text-sm font-semibold text-muted">{t.noScore}</span>
        ) : (
          <>
            <span className="font-mono text-xl font-semibold leading-none" aria-hidden>
              {creator.realness}
            </span>
            <span className="sr-only">{fmt(t.realnessOf, { score: creator.realness, band })}</span>
            <BandChip band={creator.band} />
          </>
        )}
      </div>
    </li>
  );
}

/** Placeholder with the grid card's proportions, while results load. */
export function CreatorCardSkeleton() {
  return (
    <div className="box overflow-hidden rounded-3xl motion-safe:animate-pulse" aria-hidden>
      <div className="h-28 bg-surface-2" />
      <div className="space-y-3 p-4">
        <div className="-mt-11 size-14 rounded-full border-2 border-line bg-surface-2" />
        <div className="h-5 w-2/3 rounded-full bg-surface-2" />
        <div className="h-4 w-1/3 rounded-full bg-surface-2" />
        <div className="h-16 rounded-2xl bg-surface-2" />
        <div className="h-4 w-5/6 rounded-full bg-surface-2" />
        <div className="flex items-center justify-between pt-3">
          <div className="h-4 w-24 rounded-full bg-surface-2" />
          <div className="h-10 w-28 rounded-full bg-surface-2" />
        </div>
      </div>
    </div>
  );
}
