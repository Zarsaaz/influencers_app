"use client";

import {
  ArrowRight,
  Banknote,
  BookmarkCheck,
  BookmarkPlus,
  CircleX,
  Inbox,
  LoaderCircle,
  RefreshCw,
  Send,
  Users,
} from "lucide-react";
import Link from "next/link";
import { useEffect, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { EmptyState } from "@/components/app/page-parts";
import { Pager } from "@/components/app/pager";
import { usePrefs } from "@/components/providers";
import { Alert } from "@/components/ui/alert";
import { buttonClasses } from "@/components/ui/button";
import { Sticker } from "@/components/ui/sticker";
import { BandChip, creatorHref } from "@/features/brand/creator-card";
import { Avatar } from "@/features/creator/avatar";
import { keyLabel } from "@/features/creator/labels";
import { DealSkeleton } from "@/features/deals/deal-list";
import { RatingInline } from "@/features/trust/rating";
import { fmt } from "@/i18n/format";
import { fmtNode } from "@/i18n/format-node";
import { problemMessage } from "@/lib/api/problem";
import type { Application, ApplicationPage, ApplicationStatus, Campaign, Options } from "@/lib/api/types";
import { cn } from "@/lib/cn";
import { formatPkr } from "@/lib/money";
import { formatCompact, formatKarachiDate, formatPercent, formatRelative } from "@/lib/numbers";
import { useNow } from "@/lib/use-now";
import { APPLICATIONS_PER_PAGE, useApplications, useDecideApplication, type DecideAction } from "./api";
import { APPLICANT_TABS } from "./filters";
import { ApplicationStatusChip } from "./labels";

/** The offer composer for one application, prefilled from its campaign. */
export function convertHref(campaignId: string, applicationId: string): string {
  return `/brand/campaigns/${campaignId}/offer?application=${encodeURIComponent(applicationId)}`;
}

const TAB_ICON: Record<ApplicationStatus, ReactNode> = {
  pending: <Inbox />,
  shortlisted: <BookmarkCheck />,
  converted: <Send />,
  rejected: <CircleX />,
};

/**
 * The campaign's applicants (the brand's view): Pending / Shortlisted / Offer sent / Not picked
 * tabs with counts, each applicant with their card details and pitch, and the next step on the row
 * (Shortlist, Reject, Send offer; a converted one links to its deal). The tab lives in `?tab=`.
 */
export function Applicants({
  campaign,
  initialTab,
  initialData,
  options,
}: {
  campaign: Campaign;
  initialTab: ApplicationStatus;
  initialData: ApplicationPage | null;
  options: Options | undefined;
}) {
  const { t: all } = usePrefs();
  const t = all.applicants;
  const [tab, setTab] = useState<ApplicationStatus>(initialTab);
  const [page, setPage] = useState(1);
  const [seeded] = useState(initialTab);
  const list = useApplications(campaign.id, tab, page, tab === seeded && page === 1 ? initialData : null);
  const decide = useDecideApplication(campaign.id);
  const [done, setDone] = useState<string | null>(null);
  const panelRef = useRef<HTMLDivElement>(null);
  const counts = campaign.applicant_counts;
  const total = counts ? counts.pending + counts.shortlisted + counts.rejected + counts.converted : 0;
  const data = list.data;

  function selectTab(next: ApplicationStatus) {
    setTab(next);
    setPage(1);
    setDone(null);
    decide.reset();
    const params = new URLSearchParams(window.location.search);
    if (next === "pending") params.delete("tab");
    else params.set("tab", next);
    const qs = params.toString();
    window.history.replaceState(null, "", qs ? `${window.location.pathname}?${qs}` : window.location.pathname);
  }

  function selectPage(next: number) {
    setPage(next);
    const reduce = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    panelRef.current?.scrollIntoView({ behavior: reduce ? "auto" : "smooth", block: "start" });
  }

  function onDecide(application: Application, action: DecideAction) {
    setDone(null);
    const name = applicantName(application);
    decide.mutate(
      { id: application.id, action },
      { onSuccess: () => setDone(fmt(action === "shortlist" ? t.shortlistedDone : t.rejectedDone, { name })) },
    );
  }

  // An action can empty the last page: step back to a page with rows.
  if (data && !list.isPlaceholderData && data.items.length === 0 && data.total > 0 && page > 1) {
    setPage(Math.max(1, Math.ceil(data.total / (data.per_page || APPLICATIONS_PER_PAGE))));
  }

  return (
    <section aria-labelledby="applicants-title" className="box @container rounded-3xl p-4 md:p-6">
      <div ref={panelRef} className="scroll-mt-24">
        <h2 id="applicants-title" className="font-display text-xl font-bold tracking-tight">
          {t.title}
          {total > 0 && <span className="ml-2 font-mono text-base font-semibold text-muted">{total}</span>}
        </h2>
        <p className="mt-1 text-sm text-muted">{t.sub}</p>
      </div>

      <Tabs tab={tab} onTab={selectTab} campaign={campaign} />

      <div aria-live="polite" className="mt-4 empty:hidden">
        {done && (
          <Alert tone="success" className="mb-3">
            {done}
          </Alert>
        )}
        {decide.isError && <Alert className="mb-3">{decideError(decide.error, all)}</Alert>}
      </div>

      <div id="applicants-panel" role="tabpanel" aria-labelledby={`applicants-tab-${tab}`} className="mt-4">
        {list.isPending ? (
          <DealSkeleton />
        ) : list.isError || !data ? (
          <Alert
            title={t.error}
            action={
              <button type="button" onClick={() => list.refetch()} className={buttonClasses("outline", "sm")}>
                <RefreshCw className="size-4" aria-hidden /> {all.common.retry}
              </button>
            }
          />
        ) : data.items.length === 0 ? (
          <EmptyState
            icon={total === 0 ? <Users /> : TAB_ICON[tab]}
            title={total === 0 ? t.emptyTitle : (t.emptyTab[tab]?.title ?? t.emptyTitle)}
            body={total === 0 ? (campaign.is_open ? t.emptyBody : t.emptyBodyClosed) : (t.emptyTab[tab]?.body ?? "")}
          />
        ) : (
          <>
            {/* One card per applicant: a single column in narrow panels, two or three side by side on wide screens. */}
            <ul
              className={cn(
                "grid gap-3 transition-opacity duration-150 @min-[50rem]:grid-cols-2 @min-[78rem]:grid-cols-3",
                list.isPlaceholderData && "opacity-60",
              )}
            >
              {data.items.map((a) => (
                <ApplicantRow
                  key={a.id}
                  application={a}
                  campaignId={campaign.id}
                  options={options}
                  busy={decide.isPending && decide.variables?.id === a.id ? decide.variables.action : null}
                  disabled={decide.isPending}
                  onDecide={(action) => onDecide(a, action)}
                />
              ))}
            </ul>
            <Pager
              page={data.page}
              perPage={data.per_page || APPLICATIONS_PER_PAGE}
              total={data.total}
              onPage={selectPage}
              labels={{ range: all.dealList.range, prev: all.dealList.prev, next: all.dealList.next, pages: t.pages }}
            />
          </>
        )}
      </div>
    </section>
  );
}

function decideError(error: unknown, all: ReturnType<typeof usePrefs>["t"]): string {
  const code = (error as { code?: string } | null)?.code;
  if (code === "invalid_state") return all.applicants.changedMeanwhile;
  return problemMessage(error, all);
}

function applicantName(a: Application): string {
  return a.creator.display_name || (a.creator.username ? `@${a.creator.username}` : a.creator.id.slice(0, 8));
}

function Tabs({
  tab,
  onTab,
  campaign,
}: {
  tab: ApplicationStatus;
  onTab: (tab: ApplicationStatus) => void;
  campaign: Campaign;
}) {
  const t = usePrefs().t.applicants;
  const refs = useRef<Partial<Record<ApplicationStatus, HTMLButtonElement | null>>>({});
  const counts = campaign.applicant_counts;

  // Arrow keys move between tabs (WAI-ARIA tabs, automatic activation).
  function onKeyDown(e: KeyboardEvent<HTMLDivElement>) {
    if (!["ArrowLeft", "ArrowRight", "Home", "End"].includes(e.key)) return;
    e.preventDefault();
    const i = APPLICANT_TABS.indexOf(tab as (typeof APPLICANT_TABS)[number]);
    const n = APPLICANT_TABS.length;
    const next = e.key === "Home" ? 0 : e.key === "End" ? n - 1 : (i + (e.key === "ArrowRight" ? 1 : -1) + n) % n;
    const id = APPLICANT_TABS[next] ?? "pending";
    onTab(id);
    refs.current[id]?.focus();
  }

  return (
    // Scrolls sideways on the narrowest phones instead of wrapping into a second row.
    <div className="-mx-1 mt-4 overflow-x-auto px-1 pb-1">
      <div
        role="tablist"
        aria-label={t.tabsLabel}
        onKeyDown={onKeyDown}
        className="inline-flex rounded-full border-2 border-line bg-surface p-1"
      >
        {APPLICANT_TABS.map((id) => {
          const n = counts?.[id] ?? 0;
          return (
            <button
              key={id}
              ref={(el) => {
                refs.current[id] = el;
              }}
              id={`applicants-tab-${id}`}
              type="button"
              role="tab"
              aria-selected={tab === id}
              aria-controls="applicants-panel"
              tabIndex={tab === id ? 0 : -1}
              onClick={() => onTab(id)}
              className={cn(
                "tap-target relative inline-flex h-9 items-center gap-2 whitespace-nowrap rounded-full border-2 px-3.5 text-sm font-semibold transition-colors duration-150",
                tab === id ? "border-ink bg-volt text-ink" : "border-transparent text-muted hover:text-fg",
              )}
            >
              {t.tabs[id]}
              {n > 0 && (
                <span
                  className={cn(
                    "grid h-5 min-w-5 place-items-center rounded-full px-1.5 font-mono text-[11px] font-bold",
                    tab === id ? "bg-ink text-volt" : "bg-surface-2 text-fg",
                  )}
                >
                  {n > 99 ? "99+" : n}
                </span>
              )}
            </button>
          );
        })}
      </div>
    </div>
  );
}

/**
 * One applicant: who they are and the numbers a brand decides on (followers, engagement, Real-ness,
 * rating, rates), their pitch, and the next step. Rejecting is final, so it asks once.
 */
function ApplicantRow({
  application: a,
  campaignId,
  options,
  busy,
  disabled,
  onDecide,
}: {
  application: Application;
  campaignId: string;
  options: Options | undefined;
  busy: DecideAction | null;
  disabled: boolean;
  onDecide: (action: DecideAction) => void;
}) {
  const { t: all, lang } = usePrefs();
  const t = all.applicants;
  const c = a.creator;
  const name = applicantName(a);
  const [confirming, setConfirming] = useState(false);
  const keepRef = useRef<HTMLButtonElement>(null);
  const rejectRef = useRef<HTMLButtonElement>(null);
  const opened = useRef(false);
  const now = useNow(60_000);

  // Focus follows the question: onto "Keep" (the safe answer) when it opens, back to Reject when kept.
  useEffect(() => {
    if (confirming) {
      opened.current = true;
      keepRef.current?.focus();
    } else if (opened.current) {
      rejectRef.current?.focus();
    }
  }, [confirming]);
  const can = (action: string) => (a.allowed_actions as string[]).includes(action);
  const rates = (["reel", "story", "post"] as const)
    .map((kind) => ({ kind, paisa: c.rates[`${kind}_paisa`] }))
    .filter((r): r is { kind: "reel" | "story" | "post"; paisa: number } => typeof r.paisa === "number");
  const city = keyLabel(c.city, options?.cities, lang);

  return (
    <li className="@container/app flex flex-col rounded-2xl border-2 border-line bg-bg p-4">
      <div className="flex items-start gap-3">
        <Avatar src={c.profile_picture_url} name={name} className="size-12 text-xl" />
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-start justify-between gap-x-3 gap-y-1.5">
            <div className="min-w-0">
              <p className="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-0.5">
                {c.username ? (
                  <Link
                    href={creatorHref(c.username)}
                    className="truncate font-semibold underline-offset-4 hover:underline"
                    aria-label={fmt(t.viewProfile, { name })}
                  >
                    {c.display_name || `@${c.username}`}
                  </Link>
                ) : (
                  <span className="truncate font-semibold">{name}</span>
                )}
                <RatingInline rating={c.rating} size="xs" />
              </p>
              <p className="truncate text-sm text-muted">
                {[c.username ? `@${c.username}` : null, city].filter(Boolean).join(" · ")}
              </p>
            </div>
            <ApplicationStatusChip status={a.status} className="shrink-0" />
          </div>

          <dl className="mt-2.5 flex flex-wrap items-center gap-x-4 gap-y-1.5 text-sm">
            <Stat label={t.followers}>{c.followers_count === null ? "-" : formatCompact(c.followers_count)}</Stat>
            <Stat label={t.engagement}>{c.engagement_rate === null ? "-" : formatPercent(c.engagement_rate, 1)}</Stat>
            <div className="flex items-center gap-1.5">
              <dt className="text-muted">{t.realness}</dt>
              <dd className="flex items-center gap-1.5 font-semibold">
                {c.realness === null ? (
                  <span className="text-muted">{t.noScore}</span>
                ) : (
                  <>
                    <span className="font-mono">{c.realness}</span>
                    <BandChip band={c.band} />
                  </>
                )}
              </dd>
            </div>
            {c.paid_only && (
              <Sticker color="volt" icon={<Banknote />} rotate={-2}>
                {all.card.paidOnly}
              </Sticker>
            )}
          </dl>

          {rates.length ? (
            <ul aria-label={t.rates} className="mt-2 flex flex-wrap gap-x-4 gap-y-0.5 text-sm text-muted">
              {rates.map((r) => (
                <li key={r.kind} className="whitespace-nowrap">
                  {keyLabel(r.kind, options?.deliverable_kinds, lang)}{" "}
                  <span className="font-mono font-semibold text-fg">{formatPkr(r.paisa)}</span>
                </li>
              ))}
            </ul>
          ) : (
            <p className="mt-2 text-sm text-muted">{t.noRates}</p>
          )}
        </div>
      </div>

      <blockquote className="mt-3 rounded-2xl bg-surface-2 px-4 py-3">
        <p className="sr-only">{t.pitch}</p>
        <p className="max-w-[65ch] whitespace-pre-line text-[15px] leading-relaxed [overflow-wrap:anywhere]">{a.pitch}</p>
      </blockquote>

      {/* Pinned to the card's foot, so cards of one row line up their actions. */}
      <div
        className={cn(
          "mt-auto flex flex-col gap-3 pt-3",
          !confirming && "@xl/app:flex-row @xl/app:items-center @xl/app:justify-between",
        )}
      >
        <p className="text-xs text-muted" title={formatKarachiDate(a.created_at)}>
          {fmtNode(t.applied, {
            when: now === null ? <span className="font-mono">{formatKarachiDate(a.created_at)}</span> : formatRelative(a.created_at, all.relative, now),
          })}
        </p>

        {confirming ? (
          <div
            role="group"
            aria-label={fmt(t.rejectConfirm, { name })}
            className="flex flex-col gap-3 rounded-2xl border-2 border-line p-3 @lg/app:flex-row @lg/app:items-center @lg/app:justify-between"
          >
            <p className="text-sm font-semibold">{fmt(t.rejectConfirm, { name })}</p>
            <div className="flex shrink-0 gap-2">
              <button
                type="button"
                onClick={() => {
                  setConfirming(false);
                  onDecide("reject");
                }}
                className={buttonClasses("pink", "sm", "whitespace-nowrap")}
              >
                <CircleX className="size-4" aria-hidden /> {t.rejectYes}
              </button>
              <button ref={keepRef} type="button" onClick={() => setConfirming(false)} className={buttonClasses("ghost", "sm")}>
                {t.keep}
              </button>
            </div>
          </div>
        ) : (
          <div className="flex flex-wrap items-center gap-2 @xl/app:justify-end">
            {can("reject") && (
              <button
                ref={rejectRef}
                type="button"
                onClick={() => setConfirming(true)}
                disabled={disabled}
                className={buttonClasses("ghost", "sm")}
              >
                {busy === "reject" ? <LoaderCircle className="size-4 animate-spin" aria-hidden /> : <CircleX className="size-4" aria-hidden />}
                {t.reject}
              </button>
            )}
            {can("shortlist") && (
              <button
                type="button"
                onClick={() => onDecide("shortlist")}
                disabled={disabled}
                className={buttonClasses("outline", "sm")}
              >
                {busy === "shortlist" ? (
                  <LoaderCircle className="size-4 animate-spin" aria-hidden />
                ) : (
                  <BookmarkPlus className="size-4" aria-hidden />
                )}
                {t.shortlist}
              </button>
            )}
            {can("offer") && c.username && (
              <Link
                href={convertHref(campaignId, a.id)}
                aria-label={fmt(t.sendOfferTo, { name })}
                className={buttonClasses("volt", "sm")}
              >
                <Send className="size-4" aria-hidden /> {t.sendOffer}
              </Link>
            )}
            {a.status === "converted" && a.deal_id && (
              <Link href={`/brand/deals/${a.deal_id}`} className={buttonClasses("outline", "sm")}>
                {t.openDeal} <ArrowRight className="size-4" aria-hidden />
              </Link>
            )}
          </div>
        )}
      </div>
    </li>
  );
}

function Stat({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="flex items-baseline gap-1.5">
      <dt className="text-muted">{label}</dt>
      <dd className="font-mono font-semibold">{children}</dd>
    </div>
  );
}
