"use client";

import { ArrowLeft, ArrowRight, BadgeCheck, CalendarDays, Layers, LoaderCircle, Lock, MapPin, Send, Wallet } from "lucide-react";
import { useQueryClient } from "@tanstack/react-query";
import Link from "next/link";
import { useState, type FormEvent, type ReactNode } from "react";
import { useMe } from "@/components/app/me-context";
import { Panel } from "@/components/app/page-parts";
import { usePrefs } from "@/components/providers";
import { Alert } from "@/components/ui/alert";
import { buttonClasses } from "@/components/ui/button";
import { TextAreaField } from "@/components/ui/field";
import { Sticker } from "@/components/ui/sticker";
import { useOptions } from "@/features/creator/api";
import { Avatar } from "@/features/creator/avatar";
import { brandHref } from "@/features/trust/links";
import { PaysOnTimeShort, RatingInline } from "@/features/trust/rating";
import { fmt } from "@/i18n/format";
import { fmtNode } from "@/i18n/format-node";
import { ApiError } from "@/lib/api/client";
import { fieldErrors, problemMessage } from "@/lib/api/problem";
import type { Campaign, MyApplications, Options } from "@/lib/api/types";
import { cn } from "@/lib/cn";
import { formatDay, formatKarachiDate } from "@/lib/numbers";
import { campaignKeys, MY_APPLICATIONS_PER_PAGE, useApply, useCampaign, useMyApplications } from "./api";
import { Brief } from "./brief";
import { activeCreatorPass, creatorPassProduct, CreatorPassUpsell, quotaUsed } from "./creator-pass";
import { ApplicationStatusChip, ApplyBy, CampaignPay, campaignPlace, useDeliverablesLine } from "./labels";

const PITCH_MAX = 500;

/**
 * /creator/campaigns/[id] (SPEC §12): the campaign, the brand's track record (linking to its page)
 * and the Apply panel: a pitch of 1 to 500 characters, counted against this month's quota. Once
 * applied, the panel shows where the application stands (and the offer, when it turned into one).
 */
export function CreatorCampaignView({
  initialCampaign,
  initialMine,
  initialOptions,
}: {
  initialCampaign: Campaign;
  initialMine: MyApplications | null;
  initialOptions: Options | null;
}) {
  const { t: all, lang } = usePrefs();
  const t = all.creatorCampaign;
  const query = useCampaign(initialCampaign.id, initialCampaign);
  const campaign = query.data ?? initialCampaign;
  const options = useOptions(initialOptions);
  const place = campaignPlace(campaign, options.data, lang, all.campaign.anyCity);
  const deliverables = useDeliverablesLine(campaign.deliverables, options.data);

  return (
    <>
      <Link
        href="/creator/campaigns"
        className="tap-target relative mb-5 inline-flex h-10 items-center gap-2 rounded-full pr-3 text-sm font-semibold text-muted transition-colors hover:text-fg"
      >
        <ArrowLeft className="size-4" aria-hidden /> {t.back}
      </Link>

      <header className="box @container rounded-[32px] p-5 md:p-7">
        <p className="flex min-w-0 flex-wrap items-center gap-x-3 gap-y-1 text-sm">
          <span className="flex min-w-0 items-center gap-1">
            <Link
              href={brandHref(campaign.brand.id, `/creator/campaigns/${campaign.id}`)}
              className="truncate font-semibold underline-offset-4 hover:underline"
            >
              {campaign.brand.brand_name}
            </Link>
            {campaign.brand.verified && (
              <span className="inline-flex shrink-0 text-accent-text" title={all.deal.verified}>
                <BadgeCheck className="size-4" aria-hidden />
                <span className="sr-only">{all.deal.verified}</span>
              </span>
            )}
          </span>
          <RatingInline rating={campaign.brand.rating} size="xs" />
          <PaysOnTimeShort pot={campaign.brand.pays_on_time} className="text-xs" />
        </p>
        <h1 className="mt-2 font-display text-3xl font-extrabold leading-[1.05] tracking-[-0.04em] [overflow-wrap:anywhere] md:text-4xl">
          {campaign.title}
        </h1>
        <div className="mt-3 flex flex-wrap items-center gap-x-3 gap-y-2 text-sm text-muted">
          <Sticker color="cream" rotate={-2}>
            {place.niche}
          </Sticker>
          <span className="inline-flex items-center gap-1 font-medium">
            <MapPin className="size-4" aria-hidden /> {place.city}
          </span>
          {campaign.my_application_status && <ApplicationStatusChip status={campaign.my_application_status} side="creator" />}
        </div>

        <dl className="@container mt-6 grid gap-3 @md:grid-cols-3">
          <Fact icon={<Wallet />} label={t.pay}>
            <CampaignPay campaign={campaign} />
            <span className="block text-xs font-normal text-muted">
              {all.deal.compensation[campaign.compensation] ?? campaign.compensation}
            </span>
          </Fact>
          <Fact icon={<Layers />} label={all.campaign.deliverablesTitle}>
            {deliverables}
          </Fact>
          <Fact icon={<CalendarDays />} label={t.deadline}>
            <ApplyBy deadline={campaign.deadline} isOpen={campaign.is_open} status={campaign.status} className="font-normal" />
          </Fact>
        </dl>
      </header>

      {/*
        From xl: the brief and the brand's record down the main column, the Apply panel sticky beside
        them. Phones keep the order brief, apply, brand.
      */}
      <div className="mt-6 grid gap-6 xl:grid-cols-[minmax(0,1fr)_24rem] xl:grid-rows-[auto_1fr] xl:items-start 2xl:grid-cols-[minmax(0,1fr)_26rem]">
        <Brief campaign={campaign} options={options.data} className="xl:col-start-1 xl:row-start-1" />
        <div className="flex min-w-0 flex-col gap-6 xl:sticky xl:top-24 xl:col-start-2 xl:row-span-2 xl:row-start-1">
          <ApplyPanel campaign={campaign} initialMine={initialMine} options={options.data} />
        </div>
        <BrandPanel campaign={campaign} className="xl:col-start-1 xl:row-start-2" />
      </div>
    </>
  );
}

function Fact({ icon, label, children }: { icon: ReactNode; label: string; children: ReactNode }) {
  return (
    <div className="flex min-w-0 items-start gap-3 rounded-2xl bg-surface-2 px-4 py-3">
      <span className="mt-0.5 text-muted [&>svg]:size-[18px]" aria-hidden>
        {icon}
      </span>
      <div className="min-w-0">
        <dt className="text-xs font-medium text-muted">{label}</dt>
        <dd className="mt-0.5 font-semibold">{children}</dd>
      </div>
    </div>
  );
}

/**
 * Apply, or where the application stands. Out of quota → the Creator Pass upsell with the reset
 * date; closed → a short note. 409 `already_applied` and `invalid_state` refresh the campaign.
 */
function ApplyPanel({
  campaign,
  initialMine,
  options,
}: {
  campaign: Campaign;
  initialMine: MyApplications | null;
  options: Options | undefined;
}) {
  const me = useMe();
  const { t: all } = usePrefs();
  const t = all.creatorCampaign;
  const queryClient = useQueryClient();
  const mine = useMyApplications(1, MY_APPLICATIONS_PER_PAGE, initialMine);
  const quota = mine.data?.quota;
  const apply = useApply(campaign.id);
  const [pitch, setPitch] = useState("");
  const [error, setError] = useState<string | null>(null);
  const hasPass = Boolean(activeCreatorPass(me));
  const code = apply.error instanceof ApiError ? apply.error.code : null;
  const mineApp = campaign.my_application;

  if (mineApp) return <AppliedState campaign={campaign} />;

  if (!campaign.is_open || code === "invalid_state") {
    return (
      <Panel>
        <h2 className="flex items-center gap-2 font-display text-lg font-bold tracking-tight">
          <Lock className="size-5 shrink-0 text-muted" aria-hidden /> {t.closedTitle}
        </h2>
        <p className="mt-2 text-sm leading-relaxed text-muted">{t.closedBody}</p>
        <Link href="/creator/campaigns" className={buttonClasses("outline", "sm", "mt-4")}>
          {t.browseMore} <ArrowRight className="size-4" aria-hidden />
        </Link>
      </Panel>
    );
  }

  if (quotaUsed(quota) || code === "quota_exceeded") {
    return hasPass ? (
      <Panel title={t.quotaTitle}>
        <p className="-mt-2 text-sm leading-relaxed text-muted">
          {fmtNode(t.quotaPassBody, {
            limit: <span className="font-mono">{quota?.limit ?? 30}</span>,
            date: <span className="font-mono">{quota ? formatDay(quota.resets_on, true) : ""}</span>,
          })}
        </p>
      </Panel>
    ) : (
      <CreatorPassUpsell variant="exceeded" product={creatorPassProduct(options)} quota={quota} />
    );
  }

  const length = pitch.trim().length;
  const remaining = quota ? Math.max(0, quota.limit - quota.used) : null;
  const pitchError = error ?? fieldErrors(apply.error).pitch;

  function onSubmit(e: FormEvent) {
    e.preventDefault();
    if (apply.isPending) return;
    apply.reset();
    const clean = pitch.trim();
    if (!clean) return setError(t.pitchRequired);
    if (clean.length > PITCH_MAX) return setError(fmt(t.pitchLong, { max: PITCH_MAX }));
    setError(null);
    apply.mutate(clean, {
      onSuccess: (application) => {
        // Show the applied state at once; the refetch fills in anything else.
        queryClient.setQueryData<Campaign>(campaignKeys.detail(campaign.id), (old) =>
          old
            ? {
                ...old,
                has_applied: true,
                my_application_status: application.status,
                my_application: {
                  id: application.id,
                  status: application.status,
                  pitch: application.pitch,
                  deal_id: application.deal_id,
                  created_at: application.created_at,
                },
              }
            : old,
        );
      },
    });
  }

  const formAlert =
    apply.isError && !["validation_failed", "quota_exceeded", "invalid_state"].includes(code ?? "")
      ? code === "already_applied"
        ? t.alreadyApplied
        : code === "rate_limited"
          ? t.rateLimited
          : problemMessage(apply.error, all)
      : null;

  return (
    <section aria-labelledby="apply-title" className="box rounded-3xl p-5 md:p-6">
      <h2 id="apply-title" className="font-display text-lg font-bold tracking-tight">
        {t.applyTitle}
      </h2>
      <p className="mt-1 text-sm leading-relaxed text-muted">{t.applySub}</p>
      <form onSubmit={onSubmit} noValidate className="mt-4 space-y-4">
        <TextAreaField
          label={t.pitchLabel}
          placeholder={t.pitchPlaceholder}
          value={pitch}
          rows={6}
          maxLength={PITCH_MAX + 50}
          onChange={(e) => {
            setPitch(e.target.value);
            if (error) setError(null);
          }}
          error={pitchError}
          hint={t.pitchHint}
          counter={fmt(all.offer.count, { n: length, max: PITCH_MAX })}
        />
        {formAlert && <Alert>{formAlert}</Alert>}
        <button
          type="submit"
          disabled={apply.isPending || length > PITCH_MAX}
          className={buttonClasses("volt", "md", "w-full")}
        >
          {apply.isPending ? <LoaderCircle className="size-[18px] animate-spin" aria-hidden /> : <Send className="size-[18px]" aria-hidden />}
          {apply.isPending ? t.applying : t.apply}
        </button>
        {remaining !== null && quota && (
          <div>
            <div
              role="meter"
              aria-label={all.quota.title}
              aria-valuemin={0}
              aria-valuemax={quota.limit}
              aria-valuenow={Math.min(quota.used, quota.limit)}
              aria-valuetext={fmt(all.quota.label, { used: quota.used, limit: quota.limit })}
              className="h-3 overflow-hidden rounded-full border-2 border-line bg-surface-2"
            >
              <div
                className="h-full rounded-full bg-volt transition-[width] duration-500 ease-out"
                style={{ width: `${quota.limit > 0 ? Math.min(100, Math.round((quota.used / quota.limit) * 100)) : 100}%` }}
              />
            </div>
            <p className="mt-2 text-sm text-muted">
              {remaining === 1
                ? t.quotaOne
                : fmtNode(t.quotaLeft, {
                    n: <span className="font-mono">{remaining}</span>,
                    limit: <span className="font-mono">{quota.limit}</span>,
                  })}
            </p>
          </div>
        )}
      </form>
    </section>
  );
}

/** The creator's application: status, when, their pitch, and the offer once it turned into one. */
function AppliedState({ campaign }: { campaign: Campaign }) {
  const t = usePrefs().t.creatorCampaign;
  const app = campaign.my_application;
  if (!app) return null;
  const copy = t.statusCopy[app.status];

  return (
    <section aria-labelledby="applied-title" className="box rounded-3xl p-5 md:p-6" role="status">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 id="applied-title" className="font-display text-lg font-bold tracking-tight">
          {copy?.title ?? t.appliedTitle}
        </h2>
        <ApplicationStatusChip status={app.status} side="creator" />
      </div>
      <p className="mt-1 text-sm leading-relaxed text-muted">{copy?.body}</p>
      <p className="mt-4 text-xs font-semibold text-muted">
        {fmtNode(t.appliedOn, { date: <span className="font-mono">{formatKarachiDate(app.created_at)}</span> })}
      </p>
      <blockquote className="mt-1.5 rounded-2xl bg-surface-2 px-4 py-3">
        <p className="sr-only">{t.yourPitch}</p>
        <p className="whitespace-pre-line text-[15px] leading-relaxed [overflow-wrap:anywhere]">{app.pitch}</p>
      </blockquote>
      {app.status === "converted" && app.deal_id && (
        <Link href={`/creator/deals/${app.deal_id}`} className={buttonClasses("volt", "md", "mt-4 w-full")}>
          {t.openOffer} <ArrowRight className="size-[18px]" aria-hidden />
        </Link>
      )}
    </section>
  );
}

/** Who is behind the campaign: pays on time, rating and the way to their full track record. */
function BrandPanel({ campaign, className }: { campaign: Campaign; className?: string }) {
  const { t: all } = usePrefs();
  const t = all.creatorCampaign;
  const b = campaign.brand;
  return (
    <Panel title={t.brandTitle} className={cn("@container", className)}>
      {/* One row in a wide column: who, how they pay, and the way to their full record. */}
      <div className="flex flex-col @3xl:flex-row @3xl:items-center @3xl:justify-between @3xl:gap-8">
        <div className="flex items-center gap-3">
          <Avatar src={null} name={b.brand_name} className="size-12 bg-chai text-xl" />
          <div className="min-w-0">
            <p className="flex min-w-0 items-center gap-1 font-semibold">
              <span className="truncate">{b.brand_name}</span>
              {b.verified && (
                <span className="inline-flex shrink-0 text-accent-text" title={all.deal.verified}>
                  <BadgeCheck className="size-4" aria-hidden />
                  <span className="sr-only">{all.deal.verified}</span>
                </span>
              )}
            </p>
            <RatingInline rating={b.rating} size="sm" showNone long />
          </div>
        </div>
        <PaysOnTimeShort pot={b.pays_on_time} className="mt-3 @3xl:mt-0" />
        <Link
          href={brandHref(b.id, `/creator/campaigns/${campaign.id}`)}
          className="mt-4 inline-flex h-11 shrink-0 items-center gap-1.5 self-start rounded-full text-sm font-semibold text-accent-text underline-offset-4 hover:underline @3xl:mt-0 @3xl:self-auto"
        >
          {fmt(t.brandLink, { name: b.brand_name })} <ArrowRight className="size-4" aria-hidden />
        </Link>
      </div>
    </Panel>
  );
}
