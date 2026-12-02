"use client";

import { ArrowDownWideNarrow, ArrowRight, BadgeCheck, FileText, MapPin, Megaphone, RefreshCw, Search, SearchX, X } from "lucide-react";
import Link from "next/link";
import { useSearchParams } from "next/navigation";
import { useCallback, useEffect, useMemo, useRef, useState, type FormEvent, type KeyboardEvent } from "react";
import { useMe } from "@/components/app/me-context";
import { EmptyState, PageHeader } from "@/components/app/page-parts";
import { Pager } from "@/components/app/pager";
import { usePrefs } from "@/components/providers";
import { Alert } from "@/components/ui/alert";
import { buttonClasses } from "@/components/ui/button";
import { SelectField, TextField } from "@/components/ui/field";
import { Sticker } from "@/components/ui/sticker";
import { useOptions } from "@/features/creator/api";
import { optionLabel } from "@/features/creator/labels";
import { DealSkeleton } from "@/features/deals/deal-list";
import { brandHref } from "@/features/trust/links";
import { PaysOnTimeShort, RatingInline } from "@/features/trust/rating";
import { fmtNode } from "@/i18n/format-node";
import type { Campaign, CampaignPage, MyApplication, MyApplications, Options } from "@/lib/api/types";
import { cn } from "@/lib/cn";
import { formatKarachiDate } from "@/lib/numbers";
import { useLeaveSafeTimeout } from "@/lib/use-leave-safe-timeout";
import { MY_APPLICATIONS_PER_PAGE, useCampaigns, useMyApplications } from "./api";
import { activeCreatorPass, creatorPassProduct } from "./creator-pass";
import {
  CAMPAIGN_SORTS,
  CAMPAIGNS_PER_PAGE,
  CREATOR_TABS,
  campaignFiltersToParams,
  campaignQuery,
  hasCampaignFilters,
  parseCampaignFilters,
  parseCreatorTab,
  parsePageParam,
  QUERY_MAX,
  type CampaignFilters,
  type CreatorTab,
} from "./filters";
import { ApplicationStatusChip, ApplyBy, CampaignPay, campaignHref, campaignPlace, useDeliverablesLine } from "./labels";
import { QuotaBar } from "./quota-bar";

const SEARCH_DEBOUNCE_MS = 350;
const normalizeQ = (q: string) => q.replace(/\s+/g, " ").trim().slice(0, QUERY_MAX);

export type InitialCampaigns = {
  /** `JSON.stringify` of the query the server fetched for. */
  queryKey: string;
  page: CampaignPage | null;
};

/**
 * /creator/campaigns (SPEC §12): this month's application quota on top (with the Creator Pass on
 * the free plan), then two tabs. "Open campaigns" browses what brands posted (niche, city, search,
 * sort, paging, all in the URL); "My applications" lists what the creator applied to and where it
 * stands, linking to the campaign or the offer it turned into.
 */
export function CreatorCampaignsView({
  initialOptions,
  initialCampaigns,
  initialMine,
}: {
  initialOptions: Options | null;
  initialCampaigns: InitialCampaigns;
  /** First page of `GET /me/applications` (also carries the quota). */
  initialMine: MyApplications | null;
}) {
  const me = useMe();
  const { t: all } = usePrefs();
  const t = all.creatorCampaigns;
  const options = useOptions(initialOptions);
  const params = useSearchParams();
  const tab = parseCreatorTab(params.get("tab"));
  const filters = useMemo(() => parseCampaignFilters((k) => params.get(k)), [params]);
  const minePage = tab === "applications" ? parsePageParam(params.get("page")) : 1;
  // Page 1 also feeds the quota bar, on both tabs.
  const quotaQuery = useMyApplications(1, MY_APPLICATIONS_PER_PAGE, initialMine);
  const quota = quotaQuery.data?.quota;
  const hasPass = Boolean(activeCreatorPass(me));

  const go = useCallback((next: URLSearchParams, history: "push" | "replace") => {
    const qs = next.toString();
    const url = qs ? `/creator/campaigns?${qs}` : "/creator/campaigns";
    if (history === "push") window.history.pushState(null, "", url);
    else window.history.replaceState(null, "", url);
  }, []);

  const onFilters = useCallback(
    (patch: Partial<CampaignFilters>, history: "push" | "replace") => {
      const live = new URLSearchParams(window.location.search);
      const next = { ...parseCampaignFilters((k) => live.get(k)), page: 1, ...patch };
      go(campaignFiltersToParams(next), history);
    },
    [go],
  );

  function selectTab(next: CreatorTab) {
    // Each tab keeps its own URL: browsing filters stay out of "My applications".
    go(next === "applications" ? new URLSearchParams({ tab: "applications" }) : new URLSearchParams(), "push");
  }

  return (
    <>
      <PageHeader title={t.title} sub={t.sub} />

      {quota && (
        <QuotaBar quota={quota} hasPass={hasPass} product={creatorPassProduct(options.data)} className="mb-6" />
      )}

      <CreatorTabs tab={tab} onTab={selectTab} mineTotal={quotaQuery.data?.total ?? 0} />

      <div id="campaigns-panel" role="tabpanel" aria-labelledby={`campaigns-tab-${tab}`} className="mt-4">
        {/* The tab names the panel visually; the outline needs the level too (cards are h3). */}
        <h2 className="sr-only">{t.tabs[tab]}</h2>
        {tab === "browse" ? (
          <Browse filters={filters} onFilters={onFilters} options={options.data} initial={initialCampaigns} />
        ) : (
          <MyApplicationsList
            page={minePage}
            initial={minePage === 1 ? initialMine : null}
            onPage={(page) => {
              const next = new URLSearchParams({ tab: "applications" });
              if (page > 1) next.set("page", String(page));
              go(next, "push");
            }}
            options={options.data}
          />
        )}
      </div>
    </>
  );
}

function CreatorTabs({ tab, onTab, mineTotal }: { tab: CreatorTab; onTab: (tab: CreatorTab) => void; mineTotal: number }) {
  const t = usePrefs().t.creatorCampaigns;
  const refs = useRef<Partial<Record<CreatorTab, HTMLButtonElement | null>>>({});

  function onKeyDown(e: KeyboardEvent<HTMLDivElement>) {
    if (!["ArrowLeft", "ArrowRight", "Home", "End"].includes(e.key)) return;
    e.preventDefault();
    const next: CreatorTab = e.key === "Home" ? "browse" : e.key === "End" ? "applications" : tab === "browse" ? "applications" : "browse";
    onTab(next);
    refs.current[next]?.focus();
  }

  return (
    <div role="tablist" aria-label={t.tabsLabel} onKeyDown={onKeyDown} className="inline-flex rounded-full border-2 border-line bg-surface p-1">
      {CREATOR_TABS.map((id) => (
        <button
          key={id}
          ref={(el) => {
            refs.current[id] = el;
          }}
          id={`campaigns-tab-${id}`}
          type="button"
          role="tab"
          aria-selected={tab === id}
          aria-controls="campaigns-panel"
          tabIndex={tab === id ? 0 : -1}
          onClick={() => onTab(id)}
          className={cn(
            "tap-target relative inline-flex h-9 items-center gap-2 whitespace-nowrap rounded-full border-2 px-3.5 text-sm font-semibold transition-colors duration-150 sm:px-4",
            tab === id ? "border-ink bg-volt text-ink" : "border-transparent text-muted hover:text-fg",
          )}
        >
          {t.tabs[id]}
          {id === "applications" && mineTotal > 0 && (
            <span
              className={cn(
                "grid h-5 min-w-5 place-items-center rounded-full px-1.5 font-mono text-[11px] font-bold",
                tab === id ? "bg-ink text-volt" : "bg-surface-2 text-fg",
              )}
            >
              {mineTotal > 99 ? "99+" : mineTotal}
            </span>
          )}
        </button>
      ))}
    </div>
  );
}

/* ------------------------------------------------------------------ browse */

function Browse({
  filters,
  onFilters,
  options,
  initial,
}: {
  filters: CampaignFilters;
  onFilters: (patch: Partial<CampaignFilters>, history: "push" | "replace") => void;
  options: Options | undefined;
  initial: InitialCampaigns;
}) {
  const { t: all } = usePrefs();
  const t = all.creatorCampaigns;
  const query = campaignQuery(filters);
  const key = JSON.stringify(query);
  const campaigns = useCampaigns(query, initial.queryKey === key ? initial.page : null);
  const listRef = useRef<HTMLDivElement>(null);
  const data = campaigns.data;
  const filtered = hasCampaignFilters(filters);

  function selectPage(page: number) {
    onFilters({ page }, "push");
    const reduce = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    listRef.current?.scrollIntoView({ behavior: reduce ? "auto" : "smooth", block: "start" });
  }

  return (
    <>
      <CampaignFilterBar filters={filters} onChange={onFilters} options={options} />

      <div ref={listRef} className="mt-4 scroll-mt-24">
        {campaigns.isPending ? (
          <div className="box rounded-3xl p-4 md:p-6">
            <DealSkeleton />
          </div>
        ) : campaigns.isError || !data ? (
          <Alert
            title={t.error}
            action={
              <button type="button" onClick={() => campaigns.refetch()} className={buttonClasses("outline", "sm")}>
                <RefreshCw className="size-4" aria-hidden /> {all.common.retry}
              </button>
            }
          />
        ) : data.items.length === 0 ? (
          <div className="box rounded-3xl p-4 md:p-6">
            <EmptyState
              icon={filtered ? <SearchX /> : <Megaphone />}
              title={filtered ? t.emptyFilteredTitle : t.emptyTitle}
              body={filtered ? t.emptyFilteredBody : t.emptyBody}
              action={
                filtered ? (
                  <button
                    type="button"
                    onClick={() => onFilters({ q: "", niche: "", city: "" }, "push")}
                    className={buttonClasses("outline", "sm")}
                  >
                    <X className="size-4" aria-hidden /> {t.clear}
                  </button>
                ) : undefined
              }
            />
          </div>
        ) : (
          <>
            <p className="mb-3 text-sm text-muted" aria-live="polite">
              {data.total === 1 ? t.countOne : fmtNode(t.count, { n: <span className="font-mono">{data.total}</span> })}
            </p>
            <ul
              className={cn(
                "@container grid gap-4 transition-opacity duration-150 md:grid-cols-2 2xl:grid-cols-3",
                campaigns.isPlaceholderData && "opacity-60",
              )}
            >
              {data.items.map((c) => (
                <CampaignCard key={c.id} campaign={c} options={options} />
              ))}
            </ul>
            <Pager
              page={data.page}
              perPage={data.per_page || CAMPAIGNS_PER_PAGE}
              total={data.total}
              onPage={selectPage}
              labels={{ range: all.dealList.range, prev: all.dealList.prev, next: all.dealList.next, pages: t.pages }}
            />
          </>
        )}
      </div>
    </>
  );
}

/** Search, niche, city and sort, synced to the URL by the parent. A real GET form, so Enter works without JS. */
function CampaignFilterBar({
  filters,
  onChange,
  options,
}: {
  filters: CampaignFilters;
  onChange: (patch: Partial<CampaignFilters>, history: "push" | "replace") => void;
  options: Options | undefined;
}) {
  const { t: all, lang } = usePrefs();
  const t = all.creatorCampaigns;

  // Search is typed locally and committed after a pause; a URL change (back button) resets it.
  const [q, setQ] = useState(filters.q);
  const [seenQ, setSeenQ] = useState(filters.q);
  if (filters.q !== seenQ) {
    setSeenQ(filters.q);
    if (normalizeQ(q) !== filters.q) setQ(filters.q);
  }
  // Dropped when the user opens a campaign first (see useLeaveSafeTimeout).
  const later = useLeaveSafeTimeout();
  useEffect(() => {
    const next = normalizeQ(q);
    if (next === filters.q) return;
    return later(() => onChange({ q: next }, "replace"), SEARCH_DEBOUNCE_MS);
  }, [q, filters.q, onChange, later]);

  function onSubmit(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    const next = normalizeQ(q);
    if (next !== filters.q) onChange({ q: next }, "push");
  }

  const keyOptions = (items: Options["niches"] | undefined, current: string, any: string) => {
    const list = (items ?? []).map((o) => ({ value: o.key, label: optionLabel(o, lang) }));
    if (current && !list.some((o) => o.value === current)) list.push({ value: current, label: current });
    return [{ value: "", label: any }, ...list];
  };

  return (
    <form
      role="search"
      aria-label={t.filtersLabel}
      action="/creator/campaigns"
      method="get"
      onSubmit={onSubmit}
      className="box @container rounded-3xl p-4 md:p-5"
    >
      <div className="grid grid-cols-2 gap-3 @5xl:grid-cols-[minmax(0,1fr)_11rem_11rem_13rem] @5xl:items-start">
        <TextField
          className="col-span-2 min-w-0 @5xl:col-span-1"
          label={t.search}
          icon={<Search />}
          type="search"
          name="q"
          value={q}
          onChange={(e) => setQ(e.target.value)}
          placeholder={t.searchPlaceholder}
          maxLength={QUERY_MAX}
          autoComplete="off"
          enterKeyHint="search"
        />
        <SelectField
          className="min-w-0"
          label={t.niche}
          name="niche"
          value={filters.niche}
          onChange={(e) => onChange({ q: normalizeQ(q), niche: e.target.value }, "push")}
          options={keyOptions(options?.niches, filters.niche, t.nicheAny)}
        />
        <SelectField
          className="min-w-0"
          label={t.city}
          name="city"
          value={filters.city}
          onChange={(e) => onChange({ q: normalizeQ(q), city: e.target.value }, "push")}
          options={keyOptions(options?.cities, filters.city, t.cityAny)}
          hint={filters.city ? t.cityHint : undefined}
        />
        <SelectField
          className="col-span-2 @5xl:col-span-1"
          label={t.sort}
          icon={<ArrowDownWideNarrow />}
          name="sort"
          value={filters.sort}
          onChange={(e) => onChange({ q: normalizeQ(q), sort: e.target.value as CampaignFilters["sort"] }, "push")}
          options={CAMPAIGN_SORTS.map((s) => ({ value: s, label: t.sorts[s] }))}
        />
      </div>
      <noscript>
        <div className="mt-4 flex justify-end">
          <button type="submit" className={buttonClasses("volt", "sm")}>
            {t.apply}
          </button>
        </div>
      </noscript>
    </form>
  );
}

/** A brand's name with its verified mark, linking to its track record (above a stretched card link). */
function BrandLine({ brand, className }: { brand: Campaign["brand"] | MyApplication["campaign"]["brand"]; className?: string }) {
  const { t: all } = usePrefs();
  return (
    <span className={cn("flex min-w-0 items-center gap-1", className)}>
      <Link
        href={brandHref(brand.id, "/creator/campaigns")}
        className="relative z-10 truncate font-semibold underline-offset-4 hover:underline"
      >
        {brand.brand_name}
      </Link>
      {brand.verified && (
        <span className="inline-flex shrink-0 text-accent-text" title={all.deal.verified}>
          <BadgeCheck className="size-4" aria-hidden />
          <span className="sr-only">{all.deal.verified}</span>
        </span>
      )}
    </span>
  );
}

/**
 * One open campaign: the brand and its track record, the title (a stretched link), niche and city,
 * pay and deliverables, the apply-by countdown, and where the creator's application stands.
 */
function CampaignCard({ campaign, options }: { campaign: Campaign; options: Options | undefined }) {
  const { t: all, lang } = usePrefs();
  const t = all.creatorCampaigns;
  const place = campaignPlace(campaign, options, lang, all.campaign.anyCity);
  const deliverables = useDeliverablesLine(campaign.deliverables, options);

  return (
    <li
      className={cn(
        "box @container/card relative flex flex-col rounded-3xl p-5",
        "transition-[transform,box-shadow] duration-200 ease-out hover:-translate-y-1 hover:shadow-[6px_6px_0_0_var(--box-hover-shadow)]",
        "has-[a[data-card-link]:focus-visible]:outline has-[a[data-card-link]:focus-visible]:outline-[3px] has-[a[data-card-link]:focus-visible]:outline-offset-4 has-[a[data-card-link]:focus-visible]:outline-[var(--focus)]",
      )}
    >
      <div className="flex items-start justify-between gap-3">
        <div className="min-w-0 text-sm">
          <BrandLine brand={campaign.brand} />
          <p className="mt-0.5 flex flex-wrap items-center gap-x-3 gap-y-0.5 text-muted">
            <RatingInline rating={campaign.brand.rating} size="xs" className="text-fg" />
            <PaysOnTimeShort pot={campaign.brand.pays_on_time} className="text-xs" />
          </p>
        </div>
        {campaign.my_application_status && (
          <ApplicationStatusChip status={campaign.my_application_status} side="creator" className="shrink-0" />
        )}
      </div>

      <h3 className="mt-3 font-display text-xl font-bold leading-snug tracking-tight [overflow-wrap:anywhere]">
        <Link
          href={campaignHref("creator", campaign.id)}
          data-card-link
          className="outline-none after:absolute after:inset-0 after:rounded-3xl after:content-[''] focus-visible:outline-none"
        >
          {campaign.title}
        </Link>
      </h3>

      <div className="mt-3 flex flex-wrap items-center gap-x-2.5 gap-y-2">
        <Sticker color="cream" rotate={-2}>
          {place.niche}
        </Sticker>
        <span className="inline-flex items-center gap-1 text-sm font-medium text-muted">
          <MapPin className="size-3.5" aria-hidden /> {place.city}
        </span>
      </div>

      <dl className="mt-4 grid grid-cols-2 divide-x-2 divide-surface rounded-2xl bg-surface-2">
        <div className="flex min-w-0 flex-col-reverse justify-end gap-1 px-3 py-3">
          <dt className="text-xs font-medium text-muted">{t.payLabel}</dt>
          <dd className="text-[15px] leading-snug">
            <CampaignPay campaign={campaign} perCreator={false} />
          </dd>
        </div>
        <div className="flex min-w-0 flex-col-reverse justify-end gap-1 px-3 py-3">
          <dt className="text-xs font-medium text-muted">{all.campaign.deliverablesTitle}</dt>
          <dd className="line-clamp-2 text-[15px] font-semibold leading-snug">{deliverables}</dd>
        </div>
      </dl>

      <div className="mt-auto pt-4">
        <ApplyBy deadline={campaign.deadline} isOpen={campaign.is_open} status={campaign.status} />
      </div>
    </li>
  );
}

/* ------------------------------------------------------------------ my applications */

function MyApplicationsList({
  page,
  initial,
  onPage,
  options,
}: {
  page: number;
  initial: MyApplications | null;
  onPage: (page: number) => void;
  options: Options | undefined;
}) {
  const { t: all } = usePrefs();
  const t = all.creatorCampaigns;
  const mine = useMyApplications(page, MY_APPLICATIONS_PER_PAGE, initial);
  const data = mine.data;

  return (
    <section aria-label={t.tabs.applications} className="box @container rounded-3xl p-4 md:p-6">
      {mine.isPending ? (
        <DealSkeleton />
      ) : mine.isError || !data ? (
        <Alert
          title={t.mineError}
          action={
            <button type="button" onClick={() => mine.refetch()} className={buttonClasses("outline", "sm")}>
              <RefreshCw className="size-4" aria-hidden /> {all.common.retry}
            </button>
          }
        />
      ) : data.items.length === 0 ? (
        <EmptyState
          icon={<FileText />}
          title={t.mineEmptyTitle}
          body={t.mineEmptyBody}
          action={
            <Link href="/creator/campaigns" className={buttonClasses("volt", "sm")}>
              {t.browseCta} <ArrowRight className="size-4" aria-hidden />
            </Link>
          }
        />
      ) : (
        <>
          <ul className={cn("space-y-3 transition-opacity duration-150", mine.isPlaceholderData && "opacity-60")}>
            {data.items.map((a) => (
              <MyApplicationRow key={a.id} application={a} options={options} />
            ))}
          </ul>
          <Pager
            page={data.page}
            perPage={data.per_page || MY_APPLICATIONS_PER_PAGE}
            total={data.total}
            onPage={onPage}
            labels={{ range: all.dealList.range, prev: all.dealList.prev, next: all.dealList.next, pages: t.pages }}
          />
        </>
      )}
    </section>
  );
}

function MyApplicationRow({ application: a, options }: { application: MyApplication; options: Options | undefined }) {
  const { t: all, lang } = usePrefs();
  const t = all.creatorCampaigns;
  const place = campaignPlace(a.campaign, options, lang, all.campaign.anyCity);
  const converted = a.status === "converted" && a.deal_id;

  return (
    <li
      className={cn(
        "@container/row relative rounded-2xl border-2 border-line bg-bg p-4 transition-colors duration-150 hover:border-fg",
        "has-[a[data-card-link]:focus-visible]:outline has-[a[data-card-link]:focus-visible]:outline-[3px] has-[a[data-card-link]:focus-visible]:outline-offset-2 has-[a[data-card-link]:focus-visible]:outline-[var(--focus)]",
      )}
    >
      <div className="flex flex-col gap-3 @2xl/row:flex-row @2xl/row:items-center @2xl/row:justify-between">
        <div className="min-w-0 flex-1">
          <div className="flex items-start justify-between gap-3">
            <BrandLine brand={a.campaign.brand} className="text-sm text-muted" />
            <ApplicationStatusChip status={a.status} side="creator" className="shrink-0 @2xl/row:hidden" />
          </div>
          <Link
            href={converted ? `/creator/deals/${a.deal_id}` : campaignHref("creator", a.campaign.id)}
            data-card-link
            className="mt-1 block font-semibold leading-snug outline-none [overflow-wrap:anywhere] after:absolute after:inset-0 after:rounded-2xl after:content-[''] focus-visible:outline-none"
          >
            {a.campaign.title}
          </Link>
          <p className="mt-1 flex flex-wrap items-center gap-x-3 gap-y-1 text-sm text-muted">
            <CampaignPay campaign={a.campaign} className="text-fg" />
            <span>
              {place.niche} · {place.city}
            </span>
            <span>{fmtNode(t.appliedOn, { date: <span className="font-mono">{formatKarachiDate(a.created_at)}</span> })}</span>
          </p>
        </div>
        <div className="flex shrink-0 flex-wrap items-center gap-3">
          <ApplicationStatusChip status={a.status} side="creator" className="hidden @2xl/row:inline-flex" />
          {converted ? (
            <span className={buttonClasses("volt", "sm", "pointer-events-none")} aria-hidden>
              {t.openOffer} <ArrowRight className="size-4" aria-hidden />
            </span>
          ) : (
            !a.campaign.is_open && a.status !== "rejected" && <span className="text-xs text-muted">{t.campaignClosed}</span>
          )}
        </div>
      </div>
    </li>
  );
}
