"use client";

import { ArrowRight, Gavel, RefreshCw, Scale } from "lucide-react";
import Link from "next/link";
import { useState } from "react";
import { EmptyState, PageHeader } from "@/components/app/page-parts";
import { usePrefs } from "@/components/providers";
import { buttonClasses } from "@/components/ui/button";
import { PayAmount } from "@/features/deals/labels";
import { fmtNode } from "@/i18n/format-node";
import type { AdminDeal } from "@/lib/api/types";
import { cn } from "@/lib/cn";
import { formatDay, formatKarachiDate } from "@/lib/numbers";
import { useAdminDeals } from "./api";
import { ResolveDisputeDialog } from "./deal-detail";
import { PagedBody, ShortId, UserCell, When, pageOf, useToast, useUrlParams } from "./parts";

/** The deal page, opened from this queue (its back link returns here). */
export function disputeDealHref(id: string): string {
  return `/admin/deals/${id}?from=disputes`;
}

/**
 * /admin/disputes (`GET /admin/deals?status=disputed`): the deals a side put on hold, each with
 * why it was opened, both parties, the money and the dates, and "Resolve" right there (the same
 * dialog as the deal page). Resolved disputes leave the queue; their record is in the audit log.
 */
export function AdminDisputesView() {
  const { t: all } = usePrefs();
  const t = all.admin.disputes;
  const { get, set } = useUrlParams();
  const page = pageOf(get("page"));
  const deals = useAdminDeals({ status: "disputed", page });
  const toast = useToast();

  return (
    <>
      <PageHeader
        title={t.title}
        sub={t.sub}
        actions={
          <button
            type="button"
            onClick={() => deals.refetch()}
            disabled={deals.isFetching}
            className={buttonClasses("outline", "sm")}
          >
            <RefreshCw className={cn("size-4", deals.isFetching && "motion-safe:animate-spin")} aria-hidden />
            {all.admin.common.refresh}
          </button>
        }
      />
      <section aria-label={t.listLabel} className="box rounded-3xl p-5 md:p-6">
        <PagedBody
          query={deals}
          onPage={(p) => set({ page: p }, "push")}
          empty={<EmptyState icon={<Scale />} title={t.emptyTitle} body={t.emptyBody} />}
        >
          {(data) => (
            <ul className="-my-1 divide-y-2 divide-line">
              {data.items.map((d) => (
                <li key={d.id} className="py-5 first:pt-1 last:pb-1">
                  <DisputeItem deal={d} onDone={toast.show} />
                </li>
              ))}
            </ul>
          )}
        </PagedBody>
        <Link
          href="/admin/audit?action=deal.resolve"
          className="tap-target relative mt-4 inline-flex min-h-10 items-center gap-1 text-sm font-semibold text-accent-text underline-offset-4 hover:underline"
        >
          {t.history} <ArrowRight className="size-3.5" aria-hidden />
        </Link>
      </section>
      {toast.node}
    </>
  );
}

const CLAMP_AT = 220;

function DisputeItem({ deal, onDone }: { deal: AdminDeal; onDone: (message: string) => void }) {
  const { t: all } = usePrefs();
  const t = all.admin.disputes;
  const [resolving, setResolving] = useState(false);
  const [more, setMore] = useState(false);
  const reason = deal.dispute_reason?.trim() ?? "";
  const long = reason.length > CLAMP_AT;
  const titleId = `dispute-${deal.id}`;

  return (
    <article aria-labelledby={titleId} className="@container">
      <div className="grid grid-cols-1 gap-4 @4xl:grid-cols-[minmax(0,1fr)_minmax(14rem,18rem)_auto] @4xl:items-start @4xl:gap-6">
        <div className="min-w-0">
          <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
            <h2 id={titleId} className="min-w-0 font-display text-lg font-bold leading-tight tracking-tight [overflow-wrap:anywhere]">
              <Link href={disputeDealHref(deal.id)} className="underline-offset-4 hover:underline">
                {deal.title}
              </Link>
            </h2>
            <ShortId id={deal.id} />
          </div>
          <p className="mt-1 flex flex-wrap gap-x-4 gap-y-0.5 text-sm text-muted">
            {deal.disputed_at && (
              <span>{fmtNode(t.openedOn, { date: <span className="font-mono">{formatKarachiDate(deal.disputed_at)}</span> })}</span>
            )}
            <span>{fmtNode(t.deadline, { date: <span className="font-mono">{formatDay(deal.deadline, true)}</span> })}</span>
            <PayAmount deal={deal} className="text-fg" />
          </p>
          <div className="mt-3 rounded-2xl border-2 border-ink bg-pink px-4 py-3 text-ink @4xl:max-w-3xl">
            <p className="flex items-center gap-1.5 text-xs font-bold">
              <Gavel className="size-3.5" aria-hidden /> {t.reason}
            </p>
            <p className="mt-1 max-w-[75ch] whitespace-pre-line text-sm font-medium leading-relaxed [overflow-wrap:anywhere]">
              {reason ? (long && !more ? `${reason.slice(0, CLAMP_AT).trimEnd()}…` : reason) : t.noReason}
            </p>
            {long && (
              <button
                type="button"
                aria-expanded={more}
                onClick={() => setMore((v) => !v)}
                className="tap-target relative mt-1 text-sm font-semibold underline underline-offset-4"
              >
                {more ? t.showLess : t.showMore}
              </button>
            )}
          </div>
        </div>

        <dl className="grid min-w-0 grid-cols-2 gap-3 text-sm @4xl:grid-cols-1">
          <div className="min-w-0 rounded-2xl bg-surface-2 px-3 py-2.5">
            <dt className="text-xs font-medium text-muted">{all.admin.deal.brand}</dt>
            <dd className="mt-0.5">
              <UserCell user={deal.brand} />
            </dd>
          </div>
          <div className="min-w-0 rounded-2xl bg-surface-2 px-3 py-2.5">
            <dt className="text-xs font-medium text-muted">{all.admin.deal.creator}</dt>
            <dd className="mt-0.5">
              <UserCell user={deal.creator} />
            </dd>
          </div>
        </dl>

        <div className="flex flex-wrap items-center gap-2 @4xl:flex-col @4xl:items-stretch">
          <button
            type="button"
            onClick={() => setResolving(true)}
            className="inline-flex h-11 items-center justify-center gap-2 rounded-full border-2 border-ink bg-ink px-5 font-display font-bold tracking-tight text-cream transition-transform duration-150 hover:-translate-y-0.5 dark:border-cream dark:bg-cream dark:text-ink"
          >
            <Gavel className="size-[18px]" aria-hidden /> {t.resolve}
          </button>
          <Link href={disputeDealHref(deal.id)} className={buttonClasses("outline", "sm", "h-11 justify-center")}>
            {t.openDeal} <ArrowRight className="size-4" aria-hidden />
          </Link>
          <p className="w-full text-xs text-muted @4xl:text-right">
            {fmtNode(t.updated, { date: <When iso={deal.updated_at} inline /> })}
          </p>
        </div>
      </div>

      {resolving && (
        <ResolveDisputeDialog
          deal={{ id: deal.id, title: deal.title }}
          onClose={() => setResolving(false)}
          onDone={(message) => {
            setResolving(false);
            onDone(message);
          }}
        />
      )}
    </article>
  );
}
