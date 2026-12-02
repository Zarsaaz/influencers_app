"use client";

import { ArrowLeft, AtSign, BadgeCheck, Globe, MapPin, MessageSquareQuote, SearchX, Star } from "lucide-react";
import Link from "next/link";
import type { ReactNode } from "react";
import { EmptyState, Panel } from "@/components/app/page-parts";
import { usePrefs } from "@/components/providers";
import { buttonClasses } from "@/components/ui/button";
import { Sticker } from "@/components/ui/sticker";
import { useOptions } from "@/features/creator/api";
import { Avatar } from "@/features/creator/avatar";
import { instagramUrl } from "@/features/creator/instagram-card";
import { keyLabel } from "@/features/creator/labels";
import { ReportButton } from "@/features/reports/report-dialog";
import { fmtNode } from "@/i18n/format-node";
import type { BrandReview, Options, PublicBrand } from "@/lib/api/types";
import { cn } from "@/lib/cn";
import { formatCount, formatKarachiDate } from "@/lib/numbers";
import { safeExternalHref } from "@/lib/safe-url";
import { useBrand } from "./api";
import type { BrandBackKind } from "./links";
import { STAR_ON, StarRow, formatStars, useRatingSummary } from "./rating";

const BACK_LABEL = { offers: "back", deal: "backDeal", campaign: "backCampaign", campaigns: "backCampaigns" } as const;

function BackLink({ back }: { back: { href: string; kind: BrandBackKind } }) {
  const t = usePrefs().t.brandPage;
  return (
    <Link
      href={back.href}
      className="mb-5 inline-flex h-11 items-center gap-2 rounded-full pr-3 text-sm font-semibold text-muted transition-colors hover:text-fg"
    >
      <ArrowLeft className="size-4" aria-hidden /> {t[BACK_LABEL[back.kind]]}
    </Link>
  );
}

/** "chai.pk" from "https://www.chai.pk/" for display. */
function siteLabel(url: string): string {
  return url.replace(/^https?:\/\//, "").replace(/^www\./, "").replace(/\/$/, "");
}

function Stat({ label, value, hint }: { label: string; value: ReactNode; hint: ReactNode }) {
  return (
    <div className="flex min-w-0 flex-col gap-1 px-4 py-4 @lg:px-5">
      <dt className="text-xs font-medium text-muted @lg:text-sm">{label}</dt>
      <dd className="font-display text-2xl font-extrabold leading-none tracking-tight @lg:text-3xl">{value}</dd>
      <dd className="text-xs leading-snug text-muted">{hint}</dd>
    </div>
  );
}

/**
 * /creator/brands/[id]: what a creator weighs before saying yes. Who the brand is, its pays-on-time
 * record (SPEC §4, "New" under 2 paid deals), its rating, completed deals and the newest reviews.
 * Wide screens put the record beside the name, and the about text beside the reviews.
 */
export function BrandPage({
  initialBrand,
  initialOptions,
  back = { href: "/creator/offers", kind: "offers" },
}: {
  initialBrand: PublicBrand;
  initialOptions: Options | null;
  back?: { href: string; kind: BrandBackKind };
}) {
  const { t: all, lang } = usePrefs();
  const t = all.brandPage;
  const query = useBrand(initialBrand.id, initialBrand);
  const b = query.data ?? initialBrand;
  const websiteHref = safeExternalHref(b?.website);
  const options = useOptions(initialOptions);
  const city = keyLabel(b.city, options.data?.cities, lang);
  const industry = keyLabel(b.industry, options.data?.industries, lang);
  const pot = b.pays_on_time;
  const potNew = pot.label === "new" || pot.score === null;
  const ratingSummary = useRatingSummary(b.rating);

  return (
    <>
      <BackLink back={back} />

      <header className="box @container rounded-[32px] p-6 md:p-8">
        {/* Who the brand is on the left, its record on the right once the header is wide enough. */}
        <div className="grid gap-6 @6xl:grid-cols-[minmax(0,1fr)_minmax(0,36rem)] @6xl:items-center @6xl:gap-10">
          <div className="flex flex-col gap-5 @xl:flex-row @xl:items-start">
            <Avatar src={null} name={b.brand_name} className="size-20 bg-chai text-4xl @xl:size-24" />
            <div className="min-w-0 flex-1">
              <h1 className="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-1 font-display text-4xl font-extrabold leading-[1.02] tracking-[-0.04em] [overflow-wrap:anywhere] @xl:text-5xl">
                {b.brand_name}
                {b.verified && (
                  <span className="inline-flex text-accent-text" title={all.deal.verified}>
                    <BadgeCheck className="size-7" aria-hidden />
                    <span className="sr-only">{all.deal.verified}</span>
                  </span>
                )}
              </h1>
              <div className="mt-3 flex flex-wrap items-center gap-x-4 gap-y-2 text-sm font-medium text-muted">
                {industry && (
                  <Sticker color="cream" rotate={-2}>
                    {industry}
                  </Sticker>
                )}
                {city && (
                  <span className="inline-flex items-center gap-1">
                    <MapPin className="size-4" aria-hidden /> {city}
                  </span>
                )}
                {websiteHref && b.website && (
                  <a
                    href={websiteHref}
                    target="_blank"
                    rel="noopener noreferrer"
                    className="tap-target relative inline-flex min-h-10 items-center gap-1 underline-offset-4 hover:text-fg hover:underline"
                  >
                    <Globe className="size-4" aria-hidden /> {siteLabel(b.website)}
                  </a>
                )}
                {b.instagram_handle && (
                  <a
                    href={instagramUrl(b.instagram_handle)}
                    target="_blank"
                    rel="noopener noreferrer"
                    className="tap-target relative inline-flex min-h-10 items-center gap-1 underline-offset-4 hover:text-fg hover:underline"
                  >
                    <AtSign className="size-4" aria-hidden /> {b.instagram_handle}
                  </a>
                )}
              </div>
              <p className="mt-2 text-sm text-muted">
                {fmtNode(t.memberSince, { date: <span className="font-mono">{formatKarachiDate(b.member_since)}</span> })}
              </p>
              <ReportButton target={{ userId: b.id, name: b.brand_name }} className="mt-2 -mb-2" />
            </div>
          </div>

          <dl className="@container grid grid-cols-1 divide-y-2 divide-surface rounded-2xl bg-surface-2 @md:grid-cols-3 @md:divide-x-2 @md:divide-y-0">
            <Stat
              label={t.paysOnTime}
              value={potNew ? t.paysNew : <span className="font-mono">{pot.score}%</span>}
              hint={potNew ? t.paysNewHint : fmtNode(t.paysBasis, { n: <span className="font-mono">{pot.paid_count}</span> })}
            />
            <Stat
              label={t.rating}
              value={
                b.rating.average === null ? (
                  <span className="text-xl text-muted @lg:text-2xl">{t.ratingNone}</span>
                ) : (
                  <span className="inline-flex items-center gap-2">
                    <Star className={cn("size-6", STAR_ON)} strokeWidth={2} aria-hidden />
                    <span className="font-mono" aria-hidden>
                      {formatStars(b.rating.average)}
                    </span>
                    <span className="sr-only">{ratingSummary}</span>
                  </span>
                )
              }
              hint={
                b.rating.count === 0
                  ? " "
                  : b.rating.count === 1
                    ? all.rating.reviewsOne
                    : fmtNode(all.rating.reviews, { n: <span className="font-mono">{b.rating.count}</span> })
              }
            />
            <Stat label={t.completed} value={<span className="font-mono">{formatCount(b.completed_deals)}</span>} hint={t.completedHint} />
          </dl>
        </div>
      </header>

      {/* From xl the story (about) and the proof (reviews) side by side; reviews take the wider side. */}
      <div className={cn("mt-6 grid gap-6 xl:items-start", b.about && "xl:grid-cols-[minmax(0,2fr)_minmax(0,3fr)]")}>
        {b.about && (
          <Panel title={t.aboutTitle} className="xl:sticky xl:top-24">
            <p className="max-w-[65ch] whitespace-pre-line leading-relaxed [overflow-wrap:anywhere]">{b.about}</p>
          </Panel>
        )}

        <Panel title={t.reviewsTitle} className="@container">
          {b.recent_reviews.length === 0 ? (
            <EmptyState icon={<MessageSquareQuote />} title={t.reviewsEmptyTitle} body={t.reviewsEmptyBody} />
          ) : (
            <ul className="grid gap-3 @3xl:grid-cols-2 @6xl:grid-cols-3">
              {b.recent_reviews.map((r, i) => (
                <ReviewRow key={`${r.created_at}-${i}`} review={r} />
              ))}
            </ul>
          )}
        </Panel>
      </div>
    </>
  );
}

function ReviewRow({ review }: { review: BrandReview }) {
  const { t: all } = usePrefs();
  return (
    <li className="rounded-2xl bg-surface-2 px-4 py-3.5">
      <div className="flex flex-wrap items-center justify-between gap-x-3 gap-y-1">
        <StarRow value={review.rating} />
        <p className="text-sm text-muted">
          {all.brandPage.reviewer} ·{" "}
          <time dateTime={review.created_at} className="font-mono text-xs">
            {formatKarachiDate(review.created_at)}
          </time>
        </p>
      </div>
      <p
        className={cn(
          "mt-1.5 max-w-[65ch] whitespace-pre-line leading-relaxed [overflow-wrap:anywhere]",
          !review.comment && "text-sm text-muted",
        )}
      >
        {review.comment ?? all.review.noComment}
      </p>
    </li>
  );
}

/** Unknown, suspended or deleted brand, inside the shell. */
export function BrandNotFound() {
  const t = usePrefs().t.brandPage;
  return (
    <>
      <BackLink back={{ href: "/creator/offers", kind: "offers" }} />
      <Panel>
        <EmptyState
          icon={<SearchX />}
          titleAs="h1"
          title={t.notFoundTitle}
          body={t.notFoundBody}
          action={
            <Link href="/creator/offers" className={buttonClasses("volt", "sm")}>
              {t.back}
            </Link>
          }
        />
      </Panel>
    </>
  );
}
