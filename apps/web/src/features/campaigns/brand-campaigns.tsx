"use client";

import { Megaphone, Plus, RefreshCw } from "lucide-react";
import Link from "next/link";
import { useRef, useState } from "react";
import { useMe } from "@/components/app/me-context";
import { FilterTabs } from "@/components/app/filter-tabs";
import { EmptyState, PageHeader } from "@/components/app/page-parts";
import { Pager } from "@/components/app/pager";
import { usePrefs } from "@/components/providers";
import { Alert } from "@/components/ui/alert";
import { buttonClasses } from "@/components/ui/button";
import { activeBrandPass, brandPassProduct } from "@/features/brand/api";
import { PassUpsell } from "@/features/brand/pass-upsell";
import { useOptions } from "@/features/creator/api";
import { DealSkeleton } from "@/features/deals/deal-list";
import type { ApplicantCounts, Campaign, CampaignPage, Options } from "@/lib/api/types";
import { cn } from "@/lib/cn";
import { useCampaigns } from "./api";
import { BRAND_CAMPAIGN_STATUSES, BRAND_CAMPAIGNS_PER_PAGE, brandCampaignsQuery, type BrandCampaignStatus } from "./filters";
import { ApplyBy, CampaignPay, CampaignStatusChip, campaignHref, campaignPlace, useDeliverablesLine } from "./labels";

/**
 * /brand/campaigns (SPEC §12): the brand's own campaigns, newest first, with applicants per status.
 * Posting needs a Brand Pass; without one the page leads with the upsell instead of the button.
 */
export function BrandCampaignsView({
  initialData,
  initialPage,
  initialStatus = "all",
  initialOptions,
}: {
  initialData: CampaignPage | null;
  initialPage: number;
  initialStatus?: BrandCampaignStatus;
  initialOptions: Options | null;
}) {
  const me = useMe();
  const { t: all } = usePrefs();
  const t = all.brandCampaigns;
  const options = useOptions(initialOptions);
  const hasPass = Boolean(activeBrandPass(me));
  const [page, setPage] = useState(initialPage);
  const [status, setStatus] = useState(initialStatus);
  const [seeded] = useState({ page: initialPage, status: initialStatus });
  const query = brandCampaignsQuery(page, status);
  const campaigns = useCampaigns(query, page === seeded.page && status === seeded.status ? initialData : null);
  const panelRef = useRef<HTMLElement>(null);
  const data = campaigns.data;

  /** Page and status live in the URL (shareable, survives a reload) without a server round trip. */
  function writeUrl(next: { page: number; status: BrandCampaignStatus }) {
    const params = new URLSearchParams(window.location.search);
    if (next.page > 1) params.set("page", String(next.page));
    else params.delete("page");
    if (next.status !== "all") params.set("status", next.status);
    else params.delete("status");
    const qs = params.toString();
    window.history.replaceState(null, "", qs ? `${window.location.pathname}?${qs}` : window.location.pathname);
  }

  function selectPage(next: number) {
    setPage(next);
    writeUrl({ page: next, status });
    const reduce = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    panelRef.current?.scrollIntoView({ behavior: reduce ? "auto" : "smooth", block: "start" });
  }

  function selectStatus(next: BrandCampaignStatus) {
    setStatus(next);
    setPage(1);
    writeUrl({ page: 1, status: next });
  }

  const newCta = (
    <Link href="/brand/campaigns/new" className={buttonClasses("volt", "sm")}>
      <Plus className="size-4" strokeWidth={2.5} aria-hidden /> {t.newCta}
    </Link>
  );

  return (
    <>
      <PageHeader title={t.title} sub={t.sub} actions={hasPass ? newCta : undefined} />

      {!hasPass && (
        <PassUpsell
          variant="required"
          product={brandPassProduct(options.data)}
          title={all.campaignUpsell.title}
          body={all.campaignUpsell.body}
          live={false}
          className="mb-6"
        />
      )}

      <section ref={panelRef} aria-label={t.title} className="box @container scroll-mt-24 rounded-3xl p-4 md:p-6">
        <FilterTabs<BrandCampaignStatus>
          label={t.statusLabel}
          value={status}
          onChange={selectStatus}
          options={BRAND_CAMPAIGN_STATUSES.map((v) => ({ value: v, label: t.statuses[v] }))}
          className="mb-4"
        />
        {campaigns.isPending ? (
          <DealSkeleton />
        ) : campaigns.isError || !data ? (
          <Alert
            title={t.error}
            action={
              <button type="button" onClick={() => campaigns.refetch()} className={buttonClasses("outline", "sm")}>
                <RefreshCw className="size-4" aria-hidden /> {all.common.retry}
              </button>
            }
          />
        ) : data.items.length === 0 && status !== "all" ? (
          <EmptyState
            icon={<Megaphone />}
            title={t.emptyFiltered[status]}
            body={t.emptyFilteredBody}
            action={
              <button type="button" onClick={() => selectStatus("all")} className={buttonClasses("outline", "sm")}>
                {t.showAll}
              </button>
            }
          />
        ) : data.items.length === 0 ? (
          <EmptyState
            icon={<Megaphone />}
            title={t.emptyTitle}
            body={hasPass ? t.emptyBody : t.emptyBodyNoPass}
            action={hasPass ? newCta : undefined}
          />
        ) : (
          <>
            <ul className={cn("grid grid-cols-1 gap-3 transition-opacity duration-150 @min-[96rem]:grid-cols-2", campaigns.isPlaceholderData && "opacity-60")}>
              {data.items.map((c) => (
                <BrandCampaignRow key={c.id} campaign={c} options={options.data} />
              ))}
            </ul>
            <Pager
              page={data.page}
              perPage={data.per_page || BRAND_CAMPAIGNS_PER_PAGE}
              total={data.total}
              onPage={selectPage}
              labels={{ range: all.dealList.range, prev: all.dealList.prev, next: all.dealList.next, pages: all.dealList.pages }}
            />
          </>
        )}
      </section>
    </>
  );
}

/** One of the brand's campaigns: title (stretched link), where and what, pay, deadline and applicants. */
function BrandCampaignRow({ campaign, options }: { campaign: Campaign; options: Options | undefined }) {
  const { t: all, lang } = usePrefs();
  const place = campaignPlace(campaign, options, lang, all.campaign.anyCity);
  const deliverables = useDeliverablesLine(campaign.deliverables, options);

  return (
    <li
      className={cn(
        "@container/row relative rounded-2xl border-2 border-line bg-bg p-4 transition-colors duration-150 hover:border-fg",
        "has-[a[data-card-link]:focus-visible]:outline has-[a[data-card-link]:focus-visible]:outline-[3px] has-[a[data-card-link]:focus-visible]:outline-offset-2 has-[a[data-card-link]:focus-visible]:outline-[var(--focus)]",
      )}
    >
      <div className="flex flex-col gap-4 @3xl/row:flex-row @3xl/row:items-center @3xl/row:justify-between @3xl/row:gap-6">
        <div className="min-w-0 flex-1">
          <div className="flex items-start justify-between gap-3">
            <Link
              href={campaignHref("brand", campaign.id)}
              data-card-link
              className="font-display text-lg font-bold leading-snug tracking-tight outline-none [overflow-wrap:anywhere] after:absolute after:inset-0 after:rounded-2xl after:content-[''] focus-visible:outline-none"
            >
              {campaign.title}
            </Link>
            <CampaignStatusChip campaign={campaign} className="shrink-0" />
          </div>
          <p className="mt-1 text-sm text-muted">
            {place.niche} · {place.city}
            <span className="hidden @md/row:inline"> · {deliverables}</span>
          </p>
          <div className="mt-2 flex flex-wrap items-center gap-x-4 gap-y-1.5">
            <CampaignPay campaign={campaign} className="text-sm" />
            <ApplyBy deadline={campaign.deadline} isOpen={campaign.is_open} status={campaign.status} label="closes" />
          </div>
        </div>
        {campaign.applicant_counts && <CountsStrip counts={campaign.applicant_counts} className="@3xl/row:w-[26rem]" />}
      </div>
    </li>
  );
}

/** Applicants per status, as four small cells (the campaign's brand only). */
export function CountsStrip({ counts, className }: { counts: ApplicantCounts; className?: string }) {
  const t = usePrefs().t.campaign;
  const cells: { key: keyof ApplicantCounts; label: string }[] = [
    { key: "pending", label: t.countLabels.pending },
    { key: "shortlisted", label: t.countLabels.shortlisted },
    { key: "converted", label: t.countLabels.converted },
    { key: "rejected", label: t.countLabels.rejected },
  ];
  return (
    // Two by two on narrow rows, so the labels never truncate; one strip of four when there is room.
    <dl className={cn("grid shrink-0 grid-cols-2 gap-1.5 @md/row:grid-cols-4", className)}>
      {cells.map((c) => (
        <div key={c.key} className="flex min-w-0 flex-col-reverse justify-end gap-0.5 rounded-xl bg-surface-2 px-2.5 py-2">
          <dt className="truncate text-xs font-medium text-muted">{c.label}</dt>
          <dd
            className={cn(
              "font-mono text-lg font-semibold leading-tight",
              c.key === "pending" && counts.pending > 0 ? "text-accent-text" : counts[c.key] === 0 && "text-muted",
            )}
          >
            {counts[c.key]}
          </dd>
        </div>
      ))}
    </dl>
  );
}
