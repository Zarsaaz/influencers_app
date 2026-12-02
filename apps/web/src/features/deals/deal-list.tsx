"use client";

import { ArrowRight, BadgeCheck, ChevronRight, Compass, Handshake, Inbox, RefreshCw, Send, UserRound } from "lucide-react";
import Link from "next/link";
import { useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { EmptyState, PageHeader } from "@/components/app/page-parts";
import { Pager } from "@/components/app/pager";
import { usePrefs } from "@/components/providers";
import { Alert } from "@/components/ui/alert";
import { buttonClasses } from "@/components/ui/button";
import { useOptions } from "@/features/creator/api";
import { Avatar } from "@/features/creator/avatar";
import { fmt } from "@/i18n/format";
import { fmtNode } from "@/i18n/format-node";
import { brandHref } from "@/features/trust/links";
import { PaysOnTimeShort, RatingInline } from "@/features/trust/rating";
import type { DealCounts, DealPage, DealSide, DealSummary, Options } from "@/lib/api/types";
import { cn } from "@/lib/cn";
import { formatDay } from "@/lib/numbers";
import { useDealCounts, useDeals } from "./api";
import { DEAL_GROUP_IDS, DEALS_PER_PAGE, groupOf, type DealGroup } from "./groups";
import { Countdown } from "./countdown";
import { QuickReply } from "./deal-actions";
import { DealStatusChip, deliverablesText, PayAmount } from "./labels";

/** The deal room for the viewer's side. */
export function dealHref(deal: { id: string; viewer_role: DealSide }): string {
  return `/${deal.viewer_role}/deals/${deal.id}`;
}

/** The other side of a summary, as the viewer sees it. A brand links to its track record for creators. */
function otherParty(deal: DealSummary) {
  return deal.viewer_role === "brand"
    ? {
        name: deal.creator.display_name,
        handle: deal.creator.username ? `@${deal.creator.username}` : null,
        src: deal.creator.profile_picture_url,
        verified: false,
        rating: deal.creator.rating,
        href: null,
      }
    : {
        name: deal.brand.brand_name,
        handle: null,
        src: null,
        verified: deal.brand.verified,
        rating: deal.brand.rating,
        href: brandHref(deal.brand.id, `/creator/offers?tab=${groupOf(deal.status)}`),
      };
}

/** The other party's name: a link to the brand's page on the creator's side (above a stretched card link). */
function PartyName({ deal, className }: { deal: DealSummary; className?: string }) {
  const t = usePrefs().t.dealList;
  const p = otherParty(deal);
  if (!p.href) return <span className={cn("truncate", className)}>{p.name}</span>;
  return (
    <Link
      href={p.href}
      aria-label={fmt(t.aboutBrand, { name: p.name })}
      className={cn("relative z-10 truncate underline-offset-4 hover:text-fg hover:underline", className)}
    >
      {p.name}
    </Link>
  );
}

/** A creator's open offer that can still be answered from a list. */
function canQuickReply(deal: DealSummary): boolean {
  return deal.status === "offered" && deal.viewer_role === "creator" && deal.allowed_actions.includes("accept");
}

/** "30 Nov", with the year when it isn't this year's. */
function shortDate(iso: string): string {
  return formatDay(iso, iso.slice(0, 4) !== String(new Date().getFullYear()));
}

function VerifiedMark() {
  const t = usePrefs().t.deal;
  return (
    <span className="inline-flex shrink-0 text-accent-text" title={t.verified}>
      <BadgeCheck className="size-4" aria-hidden />
      <span className="sr-only">{t.verified}</span>
    </span>
  );
}

function Party({ deal, size = "md" }: { deal: DealSummary; size?: "sm" | "md" }) {
  const p = otherParty(deal);
  return (
    <div className="flex min-w-0 items-center gap-2.5">
      <Avatar src={p.src} name={p.name} className={size === "sm" ? "size-9 text-sm" : "size-11 text-lg"} />
      <div className="min-w-0">
        <p className="flex min-w-0 items-center gap-1 text-sm font-semibold">
          <PartyName deal={deal} />
          {p.verified && <VerifiedMark />}
        </p>
        {p.handle && <p className="truncate text-xs text-muted">{p.handle}</p>}
        <RatingInline rating={p.rating} size="xs" />
        {deal.viewer_role === "creator" && deal.status === "offered" && (
          <PaysOnTimeShort pot={deal.brand.pays_on_time} className="text-xs" />
        )}
      </div>
    </div>
  );
}

/**
 * One deal as a stacked card (phone lists and dashboards): who, what, pay, post-by date, status, and
 * a live countdown while it is an open offer. The title is a stretched link to the deal room; a
 * creator's open offer carries inline Accept / Decline above it.
 */
export function DealCard({ deal, options }: { deal: DealSummary; options: Options | null | undefined }) {
  const { t: all, lang } = usePrefs();
  const t = all.dealList;
  const offered = deal.status === "offered";
  const canReply = canQuickReply(deal);
  const p = otherParty(deal);

  return (
    <li
      className={cn(
        "relative rounded-2xl border-2 border-line bg-bg p-4 transition-colors duration-150 hover:border-fg",
        "has-[a[data-card-link]:focus-visible]:outline has-[a[data-card-link]:focus-visible]:outline-[3px] has-[a[data-card-link]:focus-visible]:outline-offset-2 has-[a[data-card-link]:focus-visible]:outline-[var(--focus)]",
      )}
    >
      <div className="flex items-start gap-3">
        <Avatar src={p.src} name={p.name} className="size-11 text-lg" />
        <div className="min-w-0 flex-1">
          <div className="flex items-center justify-between gap-2">
            <p className="flex min-w-0 items-center gap-1 text-sm text-muted">
              <PartyName deal={deal} />
              {p.verified && <VerifiedMark />}
              <RatingInline rating={p.rating} size="xs" className="ml-1 text-fg" />
            </p>
            <DealStatusChip status={deal.status} revision={deal.revision_requested} className="shrink-0" />
          </div>
          <Link
            href={dealHref(deal)}
            data-card-link
            className="mt-1 block font-semibold leading-snug outline-none [overflow-wrap:anywhere] after:absolute after:inset-0 after:rounded-2xl after:content-[''] focus-visible:outline-none"
          >
            {deal.title}
          </Link>
          <p className="mt-0.5 text-sm text-muted">
            {deliverablesText(deal.deliverables, options, lang, all.deal.deliverable)}
          </p>
        </div>
      </div>

      <div className="mt-3 flex flex-wrap items-center gap-x-4 gap-y-1.5 pl-14">
        <PayAmount deal={deal} className="text-sm" />
        <span className="text-sm text-muted">
          {fmtNode(t.postBy, { date: <span className="font-mono">{shortDate(deal.deadline)}</span> })}
        </span>
        {offered && <Countdown expiresAt={deal.expires_at} />}
        {offered && deal.viewer_role === "creator" && <PaysOnTimeShort pot={deal.brand.pays_on_time} />}
      </div>

      {canReply && (
        <QuickReply dealId={deal.id} brandName={deal.brand.brand_name} className="mt-3 border-t-2 border-line pt-3" />
      )}
    </li>
  );
}

const th = "px-3 pb-2.5 pt-1 text-xs font-semibold text-muted first:pl-0 last:pr-0";
const td = "px-3 py-3.5 align-middle first:pl-0 last:pr-0";

/** Wide lists: one row per deal. */
function DealTable({ items, options, side }: { items: DealSummary[]; options: Options | null | undefined; side: DealSide }) {
  const { t: all, lang } = usePrefs();
  const t = all.dealList;
  return (
    <table className="w-full table-fixed text-left text-sm">
      <caption className="sr-only">{side === "brand" ? t.brandTitle : t.creatorTitle}</caption>
      <colgroup>
        <col className="w-[22%]" />
        <col />
        <col className="w-40" />
        <col className="w-28" />
        <col className="w-36" />
        <col className={side === "creator" && items.some(canQuickReply) ? "w-60" : "w-14"} />
      </colgroup>
      <thead className="border-b-2 border-line">
        <tr>
          <th scope="col" className={th}>
            {side === "brand" ? t.colCreator : t.colBrand}
          </th>
          <th scope="col" className={th}>
            {t.colDeal}
          </th>
          <th scope="col" className={cn(th, "text-right")}>
            {t.colPay}
          </th>
          <th scope="col" className={cn(th, "pl-6")}>
            {t.colDeadline}
          </th>
          <th scope="col" className={th}>
            {t.colStatus}
          </th>
          <th scope="col" className={th}>
            <span className="sr-only">{t.open}</span>
          </th>
        </tr>
      </thead>
      <tbody className="divide-y divide-line">
        {items.map((deal) => {
          const offered = deal.status === "offered";
          const canReply = canQuickReply(deal);
          return (
            <tr key={deal.id} className="transition-colors hover:bg-surface-2">
              <td className={td}>
                <Party deal={deal} size="sm" />
              </td>
              <td className={td}>
                <Link href={dealHref(deal)} className="line-clamp-2 font-semibold leading-snug underline-offset-4 hover:underline">
                  {deal.title}
                </Link>
                <p className="mt-0.5 truncate text-xs text-muted">
                  {deliverablesText(deal.deliverables, options, lang, all.deal.deliverable)}
                </p>
              </td>
              <td className={cn(td, "text-right")}>
                <PayAmount deal={deal} />
              </td>
              <td className={cn(td, "whitespace-nowrap pl-6 font-mono")}>{shortDate(deal.deadline)}</td>
              <td className={td}>
                <div className="flex flex-col items-start gap-1">
                  <DealStatusChip status={deal.status} revision={deal.revision_requested} />
                  {offered && <Countdown expiresAt={deal.expires_at} className="text-xs" />}
                </div>
              </td>
              <td className={cn(td, "whitespace-nowrap text-right")}>
                {canReply ? (
                  <QuickReply dealId={deal.id} brandName={deal.brand.brand_name} className="flex justify-end" />
                ) : (
                  <Link
                    href={dealHref(deal)}
                    aria-label={fmt(t.openDeal, { title: deal.title })}
                    className="inline-grid size-10 place-items-center rounded-full text-muted transition-colors hover:bg-surface-2 hover:text-fg"
                  >
                    <ChevronRight className="size-5" aria-hidden />
                  </Link>
                )}
              </td>
            </tr>
          );
        })}
      </tbody>
    </table>
  );
}

export function DealSkeleton({ rows = 3 }: { rows?: number }) {
  return (
    <ul className="space-y-3" aria-hidden>
      {Array.from({ length: rows }, (_, i) => (
        <li key={i} className="flex items-center gap-3 rounded-2xl border-2 border-line p-4 motion-safe:animate-pulse">
          <span className="size-11 shrink-0 rounded-full bg-surface-2" />
          <span className="flex-1 space-y-2">
            <span className="block h-3 w-1/4 rounded-full bg-surface-2" />
            <span className="block h-4 w-2/3 rounded-full bg-surface-2" />
            <span className="block h-3 w-1/3 rounded-full bg-surface-2" />
          </span>
          <span className="h-7 w-20 rounded-full bg-surface-2" />
        </li>
      ))}
    </ul>
  );
}

const GROUP_ICON: Record<DealGroup, ReactNode> = { offers: <Send />, active: <Handshake />, closed: <Inbox /> };

/** What fills an empty tab, and the one thing to do next. */
function EmptyGroup({ side, group }: { side: DealSide; group: DealGroup }) {
  const t = usePrefs().t.dealList;
  const copy = t.empty[side][group];
  const action =
    group === "offers" ? (
      side === "brand" ? (
        <Link href="/brand/discover" className={buttonClasses("volt", "sm")}>
          <Compass className="size-4" aria-hidden /> {t.discoverCta}
        </Link>
      ) : (
        <Link href="/creator/profile" className={buttonClasses("outline", "sm")}>
          <UserRound className="size-4" aria-hidden /> {t.profileCta}
        </Link>
      )
    ) : undefined;
  return <EmptyState icon={GROUP_ICON[group]} title={copy.title} body={copy.body} action={action} />;
}

function Tabs({
  group,
  onGroup,
  counts,
}: {
  group: DealGroup;
  onGroup: (group: DealGroup) => void;
  counts: DealCounts | undefined;
}) {
  const t = usePrefs().t.dealList;
  const refs = useRef<Partial<Record<DealGroup, HTMLButtonElement | null>>>({});

  // Arrow keys move between tabs (WAI-ARIA tabs, automatic activation).
  function onKeyDown(e: KeyboardEvent<HTMLDivElement>) {
    if (!["ArrowLeft", "ArrowRight", "Home", "End"].includes(e.key)) return;
    e.preventDefault();
    const i = DEAL_GROUP_IDS.indexOf(group);
    const n = DEAL_GROUP_IDS.length;
    const next = e.key === "Home" ? 0 : e.key === "End" ? n - 1 : (i + (e.key === "ArrowRight" ? 1 : -1) + n) % n;
    const id = DEAL_GROUP_IDS[next] ?? "offers";
    onGroup(id);
    refs.current[id]?.focus();
  }

  return (
    <div
      role="tablist"
      aria-label={t.tabsLabel}
      onKeyDown={onKeyDown}
      className="inline-flex rounded-full border-2 border-line bg-surface p-1"
    >
      {DEAL_GROUP_IDS.map((id) => (
        <button
          key={id}
          ref={(el) => {
            refs.current[id] = el;
          }}
          id={`deals-tab-${id}`}
          type="button"
          role="tab"
          aria-selected={group === id}
          aria-controls="deals-panel"
          tabIndex={group === id ? 0 : -1}
          onClick={() => onGroup(id)}
          className={cn(
            "tap-target relative inline-flex h-9 items-center gap-2 rounded-full border-2 px-3.5 text-sm font-semibold transition-colors duration-150 sm:px-4",
            group === id ? "border-ink bg-volt text-ink" : "border-transparent text-muted hover:text-fg",
          )}
        >
          {t.tabs[id]}
          {counts && counts[id] > 0 && (
            <span
              className={cn(
                "grid h-5 min-w-5 place-items-center rounded-full px-1.5 font-mono text-[11px] font-bold",
                group === id ? "bg-ink text-volt" : "bg-surface-2 text-fg",
              )}
            >
              {counts[id] > 99 ? "99+" : counts[id]}
            </span>
          )}
        </button>
      ))}
    </div>
  );
}

/**
 * /brand/deals and /creator/offers (SPEC §12): Offers / Active / Closed tabs over `GET /deals`,
 * 20 per page. The tab and page live in the URL (`?tab=&page=`), so dashboards can link straight to
 * a tab and the back button works. Wide panels get a table, narrow ones stacked cards.
 */
export function DealList({
  side,
  initialGroup,
  initialPage,
  initialData,
  initialOptions,
  initialCounts,
}: {
  side: DealSide;
  initialGroup: DealGroup;
  initialPage: number;
  initialData: DealPage | null;
  initialOptions: Options | null;
  initialCounts?: DealCounts | null;
}) {
  const { t: all } = usePrefs();
  const t = all.dealList;
  const [group, setGroup] = useState(initialGroup);
  const [page, setPage] = useState(initialPage);
  const [seeded] = useState({ group: initialGroup, page: initialPage });
  const deals = useDeals(group, page, DEALS_PER_PAGE, group === seeded.group && page === seeded.page ? initialData : null);
  const options = useOptions(initialOptions);
  const counts = useDealCounts(initialCounts);
  const panelRef = useRef<HTMLDivElement>(null);

  function syncUrl(nextGroup: DealGroup, nextPage: number) {
    const params = new URLSearchParams(window.location.search);
    params.set("tab", nextGroup);
    if (nextPage > 1) params.set("page", String(nextPage));
    else params.delete("page");
    window.history.replaceState(null, "", `${window.location.pathname}?${params.toString()}`);
  }

  function selectGroup(next: DealGroup) {
    setGroup(next);
    setPage(1);
    syncUrl(next, 1);
  }

  function selectPage(next: number) {
    setPage(next);
    syncUrl(group, next);
    const reduce = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    panelRef.current?.scrollIntoView({ behavior: reduce ? "auto" : "smooth", block: "start" });
  }

  const hasReplies = Boolean(deals.data?.items.some(canQuickReply));

  // An action can empty the last page (an accepted offer moves tabs): step back to a page with rows.
  const data = deals.data;
  if (data && !deals.isPlaceholderData && data.items.length === 0 && data.total > 0 && page > 1) {
    const last = Math.max(1, Math.ceil(data.total / (data.per_page || DEALS_PER_PAGE)));
    setPage(Math.min(page - 1, last));
  }

  return (
    <>
      <PageHeader
        title={side === "brand" ? t.brandTitle : t.creatorTitle}
        sub={side === "brand" ? t.brandSub : t.creatorSub}
        actions={
          side === "brand" ? (
            <Link href="/brand/discover" className={buttonClasses("volt", "sm")}>
              <Compass className="size-4" aria-hidden /> {t.discoverCta}
            </Link>
          ) : undefined
        }
      />

      <div ref={panelRef} className="scroll-mt-24">
        <Tabs group={group} onGroup={selectGroup} counts={counts.data} />
      </div>

      <section
        id="deals-panel"
        role="tabpanel"
        aria-labelledby={`deals-tab-${group}`}
        className="box @container mt-4 rounded-3xl p-4 md:p-6"
      >
        {deals.isPending ? (
          <DealSkeleton />
        ) : deals.isError || !data ? (
          <Alert
            title={t.error}
            action={
              <button type="button" onClick={() => deals.refetch()} className={buttonClasses("outline", "sm")}>
                <RefreshCw className="size-4" aria-hidden /> {all.common.retry}
              </button>
            }
          />
        ) : data.items.length === 0 ? (
          <EmptyGroup side={side} group={group} />
        ) : (
          <>
            <div className={cn("transition-opacity duration-150", deals.isPlaceholderData && "opacity-60")}>
              {/* Inline Accept / Decline need a wider row before the table pays off. */}
              <div className={cn("hidden", hasReplies ? "@5xl:block" : "@3xl:block")}>
                <DealTable items={data.items} options={options.data} side={side} />
              </div>
              <ul className={cn("space-y-3", hasReplies ? "@5xl:hidden" : "@3xl:hidden")}>
                {data.items.map((deal) => (
                  <DealCard key={deal.id} deal={deal} options={options.data} />
                ))}
              </ul>
            </div>
            <Pager
              page={data.page}
              perPage={data.per_page || DEALS_PER_PAGE}
              total={data.total}
              onPage={selectPage}
              labels={{ range: t.range, prev: t.prev, next: t.next, pages: t.pages }}
            />
          </>
        )}
      </section>
    </>
  );
}

/** "See all" link for dashboard panels. */
export function SeeAllLink({ href }: { href: string }) {
  const t = usePrefs().t.dealList;
  return (
    <Link
      href={href}
      className="tap-target relative inline-flex h-10 items-center gap-1.5 rounded-full px-1 text-sm font-semibold text-accent-text underline-offset-4 hover:underline"
    >
      {t.seeAll} <ArrowRight className="size-4" aria-hidden />
    </Link>
  );
}
