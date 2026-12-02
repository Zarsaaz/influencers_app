"use client";

import { ArrowRight, Banknote, ExternalLink, LockKeyhole, MapPin, PencilLine, Send } from "lucide-react";
import Link from "next/link";
import type { ReactNode } from "react";
import { usePrefs } from "@/components/providers";
import { buttonClasses } from "@/components/ui/button";
import { Sticker } from "@/components/ui/sticker";
import { Avatar } from "@/features/creator/avatar";
import { instagramUrl } from "@/features/creator/instagram-card";
import { keyLabel } from "@/features/creator/labels";
import { RealnessCard } from "@/features/creator/realness-card";
import { ReportButton } from "@/features/reports/report-dialog";
import { RatingInline } from "@/features/trust/rating";
import type { Options, PublicCreator } from "@/lib/api/types";
import { cn } from "@/lib/cn";
import { signinUrl } from "@/lib/auth/routes";
import { formatPkr } from "@/lib/money";
import { formatCount, formatPercent } from "@/lib/numbers";
import { MediaGrid } from "./media-grid";

/** Who is looking: rates are for brands (the API only sends them to brands), CTAs differ per viewer. */
export type Viewer = "guest" | "brand" | "creator" | "own" | "admin";

/**
 * Public media kit (`/c/[username]`): the page a creator shares and a brand decides from.
 * Header, live stats, Real-ness with reasons, rates (brands only) and recent posts.
 * `layout="app"` renders it inside the signed-in shell (`/brand/creators/[username]`): no page
 * padding, and the shell page adds its own sticky "Send offer" bar. Columns follow the space the
 * kit gets (a container query), so it never squeezes next to the sidebar.
 */
export function MediaKitView({
  creator,
  viewer,
  options,
  layout = "public",
}: {
  creator: PublicCreator;
  viewer: Viewer;
  options: Options | null;
  layout?: "public" | "app";
}) {
  const { t: all, lang } = usePrefs();
  const t = all.mediaKit;
  const niche = keyLabel(creator.niche, options?.niches, lang);
  const city = keyLabel(creator.city, options?.cities, lang);
  const offerHref = `/brand/offers/new?creator=${encodeURIComponent(creator.username)}`;
  const showRates = viewer === "brand" || viewer === "guest";

  return (
    <div className={cn("@container/kit", layout === "public" && "mx-auto max-w-6xl px-4 pb-24 pt-24 md:px-8 md:pt-32")}>
      {viewer === "own" && (
        <div className="mb-6 flex flex-col gap-3 rounded-3xl border-2 border-ink bg-lilac p-5 text-ink sm:flex-row sm:items-center sm:justify-between">
          <div>
            <p className="font-display text-lg font-bold tracking-tight">{t.ownTitle}</p>
            <p className="mt-1 text-sm">{t.ownBody}</p>
          </div>
          <Link
            href="/creator/profile"
            className="tap-target relative inline-flex h-10 shrink-0 items-center justify-center gap-2 self-start rounded-full border-2 border-ink bg-ink px-4 text-sm font-semibold text-cream transition-transform duration-150 hover:-translate-y-0.5 sm:self-center"
          >
            <PencilLine className="size-4" aria-hidden /> {t.ownEdit}
          </Link>
        </div>
      )}

      <header className="box @container rounded-[32px] p-6 md:p-8">
        <div className="flex flex-col gap-6 @2xl:flex-row @2xl:items-start">
          <Avatar
            src={creator.profile_picture_url}
            name={creator.display_name || creator.username}
            className="size-24 text-4xl @2xl:size-32 @2xl:text-5xl"
          />
          <div className="min-w-0 flex-1">
            <h1 className="font-display text-4xl font-extrabold leading-[1.02] tracking-[-0.04em] @2xl:text-6xl">
              {creator.display_name}
            </h1>
            <a
              href={instagramUrl(creator.username)}
              target="_blank"
              rel="noopener noreferrer"
              className="mt-2 inline-flex items-center gap-1.5 font-semibold text-muted underline-offset-4 hover:text-fg hover:underline"
            >
              @{creator.username} <ExternalLink className="size-3.5" aria-hidden />
            </a>
            {(creator.rating.count > 0 || viewer === "brand" || viewer === "own") && (
              <div className="mt-2">
                <RatingInline rating={creator.rating} showNone long size="md" />
              </div>
            )}
            <div className="mt-4 flex flex-wrap items-center gap-x-3 gap-y-2">
              {niche && (
                <Sticker color="cream" rotate={-3}>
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
                  <MapPin className="size-4" aria-hidden /> {city}
                </span>
              )}
            </div>
            {creator.bio && (
              <p className="mt-5 max-w-[60ch] whitespace-pre-line leading-relaxed text-muted">{creator.bio}</p>
            )}
            {viewer === "brand" && (
              <ReportButton
                target={{ userId: creator.id, name: creator.display_name || `@${creator.username}` }}
                className="mt-3 -mb-2"
              />
            )}
          </div>
          {viewer === "brand" && layout === "public" && (
            <Link href={offerHref} className={buttonClasses("volt", "md", "shrink-0 self-start")}>
              <Send className="size-[18px]" aria-hidden /> {t.sendOffer}
            </Link>
          )}
        </div>
      </header>

      <div className="mt-6 flex flex-col gap-6 @4xl/kit:grid @4xl/kit:grid-cols-[minmax(0,1fr)_22rem] @4xl/kit:items-start">
        <div className="contents @4xl/kit:flex @4xl/kit:flex-col @4xl/kit:gap-6">
          <section className="box order-1 rounded-3xl p-5 md:p-6 @4xl/kit:order-none" aria-labelledby="kit-stats">
            <div className="flex flex-wrap items-baseline justify-between gap-2">
              <h2 id="kit-stats" className="font-display text-lg font-bold tracking-tight">
                {t.statsTitle}
              </h2>
              <p className="text-sm text-muted">{t.statsNote}</p>
            </div>
            <dl className="@container mt-4 grid grid-cols-3 divide-x-2 divide-surface rounded-2xl bg-surface-2">
              <Stat label={t.followers}>{formatCount(creator.followers_count)}</Stat>
              <Stat label={t.engagement}>
                {creator.engagement_rate === null ? "-" : formatPercent(creator.engagement_rate)}
              </Stat>
              <Stat label={t.posts}>{formatCount(creator.media_count)}</Stat>
            </dl>
          </section>

          <section className="box @container order-4 rounded-3xl p-5 md:p-6 @4xl/kit:order-none" aria-labelledby="kit-media">
            <h2 id="kit-media" className="mb-4 font-display text-lg font-bold tracking-tight">
              {t.mediaTitle}
            </h2>
            <MediaGrid media={creator.recent_media} />
          </section>
        </div>

        <div className="contents @4xl/kit:flex @4xl/kit:flex-col @4xl/kit:gap-6">
          {showRates && (
            <div className="order-2 @4xl/kit:order-none">
              {viewer === "brand" ? (
                <Rates creator={creator} offerHref={offerHref} />
              ) : (
                <RatesLocked username={creator.username} />
              )}
            </div>
          )}
          <RealnessCard
            audience="public"
            className="order-3 @4xl/kit:order-none"
            score={creator.realness}
            breakdown={creator.realness_breakdown}
          />
        </div>
      </div>
    </div>
  );
}

function Stat({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="flex min-w-0 flex-col-reverse justify-end gap-1 px-3 py-4 @lg:px-5">
      <dt className="text-xs font-medium leading-tight text-muted @lg:text-sm">{label}</dt>
      <dd className="truncate font-mono text-lg font-semibold tracking-tight @sm:text-xl @lg:text-3xl">{children}</dd>
    </div>
  );
}

function Rates({ creator, offerHref }: { creator: PublicCreator; offerHref: string }) {
  const t = usePrefs().t.mediaKit;
  const rates = creator.rates;
  const rows = [
    { label: t.rateReel, paisa: rates?.reel_paisa ?? null },
    { label: t.rateStory, paisa: rates?.story_paisa ?? null },
    { label: t.ratePost, paisa: rates?.post_paisa ?? null },
  ];
  return (
    <section className="box rounded-3xl p-5 md:p-6" aria-labelledby="kit-rates">
      <h2 id="kit-rates" className="font-display text-lg font-bold tracking-tight">
        {t.ratesTitle}
      </h2>
      <dl className="mt-4 divide-y-[length:var(--box-border)] divide-line">
        {rows.map((r) => (
          <div key={r.label} className="flex items-baseline justify-between gap-3 py-3 first:pt-0">
            <dt className="font-semibold">{r.label}</dt>
            <dd className={r.paisa === null ? "text-sm text-muted" : "font-mono text-lg font-semibold tabular-nums"}>
              {r.paisa === null ? t.rateNone : formatPkr(r.paisa)}
            </dd>
          </div>
        ))}
      </dl>
      <p className="mt-2 flex items-center gap-2 text-sm text-muted">
        <Banknote className="size-4 shrink-0" aria-hidden />
        {creator.paid_only ? t.ratesPaidOnly : t.ratesBarterOk}
      </p>
      <Link href={offerHref} className={buttonClasses("volt", "md", "mt-5 w-full")}>
        <Send className="size-[18px]" aria-hidden /> {t.sendOffer}
      </Link>
    </section>
  );
}

function RatesLocked({ username }: { username: string }) {
  const t = usePrefs().t.mediaKit;
  return (
    <section className="rounded-3xl border-2 border-ink bg-volt p-5 text-ink shadow-[4px_4px_0_0_var(--pop-shadow)] md:p-6">
      <h2 className="flex items-center gap-2 font-display text-lg font-bold tracking-tight">
        <LockKeyhole className="size-5" aria-hidden /> {t.ratesLockedTitle}
      </h2>
      <p className="mt-3 text-sm leading-relaxed">{t.ratesLockedBody}</p>
      <Link
        href="/signup?role=brand"
        className="mt-5 inline-flex h-11 w-full items-center justify-center gap-2 rounded-full border-2 border-ink bg-ink px-5 font-display font-bold tracking-tight text-cream transition-transform duration-150 hover:-translate-y-0.5"
      >
        {t.ratesLockedCta} <ArrowRight className="size-4" strokeWidth={2.5} aria-hidden />
      </Link>
      <Link
        href={signinUrl(`/c/${username}`)}
        className="mt-3 block text-center text-sm font-semibold underline decoration-2 underline-offset-4"
      >
        {t.ratesLockedSignin}
      </Link>
    </section>
  );
}
