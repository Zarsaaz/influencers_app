"use client";

import {
  ArrowRight,
  BadgeCheck,
  ChevronRight,
  CircleCheck,
  Flag,
  Gavel,
  Hourglass,
  RefreshCw,
  type LucideIcon,
} from "lucide-react";
import Link from "next/link";
import type { ReactNode } from "react";
import { PageHeader } from "@/components/app/page-parts";
import { usePrefs } from "@/components/providers";
import { buttonClasses } from "@/components/ui/button";
import { DealStatusChip } from "@/features/deals/labels";
import { fmtNode } from "@/i18n/format-node";
import type { AdminStats, DealStatus } from "@/lib/api/types";
import { cn } from "@/lib/cn";
import { formatPkr } from "@/lib/money";
import { formatCount, formatKarachiTime } from "@/lib/numbers";
import { useHydrated } from "@/lib/use-hydrated";
import { useAdminStats } from "./api";
import { LoadError } from "./parts";

const DEAL_ORDER: DealStatus[] = [
  "disputed",
  "offered",
  "accepted",
  "submitted",
  "approved",
  "paid",
  "completed",
  "declined",
  "withdrawn",
  "cancelled",
  "expired",
];

/**
 * /admin (SPEC §9 `GET /admin/stats`): the work waiting for an admin first (a short to-do list),
 * then deals by status, users and money. Every number links to the table it summarizes.
 */
export function AdminOverview() {
  const { t: all } = usePrefs();
  const t = all.admin.overview;
  const query = useAdminStats();
  // The sidebar's queue counts share this query and may land before this page hydrates.
  const hydrated = useHydrated();
  const stats = hydrated ? query.data : undefined;

  return (
    <>
      <PageHeader
        title={t.title}
        sub={t.sub}
        actions={
          <div className="flex items-center gap-3">
            {stats && (
              <p className="text-sm text-muted">
                {fmtNode(all.admin.common.updated, {
                  time: <span className="font-mono">{formatKarachiTime(stats.generated_at)}</span>,
                })}
              </p>
            )}
            <button
              type="button"
              onClick={() => query.refetch()}
              // Server render has no fetch state; read it only after hydration so markup matches.
              disabled={hydrated && query.isFetching}
              className={buttonClasses("outline", "sm")}
            >
              <RefreshCw className={cn("size-4", hydrated && query.isFetching && "motion-safe:animate-spin")} aria-hidden />
              {all.admin.common.refresh}
            </button>
          </div>
        }
      />

      {!hydrated || query.isPending ? (
        <OverviewSkeleton />
      ) : query.isError || !stats ? (
        <LoadError title={t.error} onRetry={() => query.refetch()} />
      ) : (
        // Wide screens (2xl): three columns, the to-do list with badges and reports under it, the
        // deal bars, then the totals. Below that, two: work on the left, totals on the right. The
        // badges panel moves column with the layout (only one of the two copies is ever shown).
        <div className="grid grid-cols-1 gap-6 lg:grid-cols-[minmax(0,1fr)_22rem] lg:items-start 2xl:grid-cols-[minmax(0,1fr)_minmax(0,1fr)_24rem]">
          <div className="flex min-w-0 flex-col gap-6">
            <Queue stats={stats} />
            <Moderation stats={stats} id="mod-wide" className="hidden 2xl:block" />
            <DealsByStatus stats={stats} className="2xl:hidden" />
          </div>
          <div className="hidden min-w-0 flex-col gap-6 2xl:flex">
            <DealsByStatus stats={stats} id="deals-wide" />
          </div>
          <div className="flex min-w-0 flex-col gap-6">
            <Users stats={stats} />
            <Money stats={stats} />
            <Moderation stats={stats} className="2xl:hidden" />
          </div>
        </div>
      )}
    </>
  );
}

function PanelHead({ title, href, id }: { title: string; href?: string; id: string }) {
  const t = usePrefs().t.admin.common;
  return (
    <div className="flex items-center justify-between gap-3">
      <h2 id={id} className="min-w-0 font-display text-lg font-bold tracking-tight">
        {title}
      </h2>
      {href && (
        <Link
          href={href}
          className="tap-target relative inline-flex min-h-10 shrink-0 items-center gap-1 whitespace-nowrap text-sm font-semibold text-accent-text underline-offset-4 hover:underline"
        >
          {t.viewAll} <ArrowRight className="size-3.5" aria-hidden />
        </Link>
      )}
    </div>
  );
}

/** The to-do list: each line is a queue, loud while it holds something, "Clear" when empty. */
function Queue({ stats }: { stats: AdminStats }) {
  const t = usePrefs().t.admin.overview;
  const rows: { label: string; n: number; href: string; icon: LucideIcon; tone: string }[] = [
    { label: t.queue.reports, n: stats.reports.open, href: "/admin/reports", icon: Flag, tone: "bg-pink" },
    { label: t.queue.disputes, n: stats.deals.disputed, href: "/admin/disputes", icon: Gavel, tone: "bg-pink" },
    { label: t.queue.unverified, n: stats.brands.unverified, href: "/admin/verification", icon: BadgeCheck, tone: "bg-chai" },
    { label: t.queue.pending, n: stats.orders.pending, href: "/admin/orders?status=pending", icon: Hourglass, tone: "bg-chai" },
  ];
  return (
    <section aria-labelledby="queue-title" className="box rounded-3xl p-5 md:p-6">
      <PanelHead id="queue-title" title={t.queueTitle} />
      <ul className="mt-3 divide-y-2 divide-line">
        {rows.map((r) => {
          const busy = r.n > 0;
          return (
            <li key={r.href}>
              <Link
                href={r.href}
                className="group flex min-h-14 items-center gap-3 py-2.5 transition-colors"
              >
                <span
                  className={cn(
                    "grid size-10 shrink-0 place-items-center rounded-full border-2",
                    busy ? cn("border-ink text-ink", r.tone) : "border-line text-muted",
                  )}
                  aria-hidden
                >
                  <r.icon className="size-[18px]" />
                </span>
                <span className={cn("min-w-0 flex-1 font-semibold", !busy && "text-muted")}>{r.label}</span>
                {busy ? (
                  <span className="font-mono text-2xl font-semibold tabular-nums">{formatCount(r.n)}</span>
                ) : (
                  <span className="inline-flex items-center gap-1.5 text-sm text-muted">
                    <CircleCheck className="size-4" aria-hidden /> {t.queueClear}
                  </span>
                )}
                <ChevronRight
                  className="size-5 shrink-0 text-muted transition-transform duration-150 group-hover:translate-x-0.5 group-hover:text-fg"
                  aria-hidden
                />
              </Link>
            </li>
          );
        })}
      </ul>
    </section>
  );
}

/** Deals per status as a bar list (solid bars on a shared scale); disputed first and pink. */
function DealsByStatus({ stats, id = "deals", className }: { stats: AdminStats; id?: string; className?: string }) {
  const t = usePrefs().t.admin.overview;
  const counts = stats.deals.by_status;
  const max = Math.max(1, ...DEAL_ORDER.map((s) => counts[s] ?? 0));
  return (
    <section aria-labelledby={`${id}-title`} className={cn("box rounded-3xl p-5 md:p-6", className)}>
      <PanelHead id={`${id}-title`} title={t.dealsTitle} href="/admin/deals" />
      <p className="mt-1 text-sm text-muted">
        {fmtNode(t.dealsTotal, { n: <span className="font-mono">{formatCount(stats.deals.total)}</span> })}
      </p>
      <ul className="mt-4 space-y-1">
        {DEAL_ORDER.map((status) => {
          const n = counts[status] ?? 0;
          return (
            <li key={status}>
              <Link
                href={status === "disputed" ? "/admin/disputes" : `/admin/deals?status=${status}`}
                className="grid min-h-10 grid-cols-[8.5rem_minmax(0,1fr)_3.5rem] items-center gap-3 rounded-xl px-1 transition-colors hover:bg-surface-2 sm:grid-cols-[9.5rem_minmax(0,1fr)_4rem]"
              >
                <DealStatusChip status={status} className="justify-self-start" />
                <span className="h-3 overflow-hidden rounded-full bg-surface-2" aria-hidden>
                  <span
                    className={cn("block h-full rounded-full", status === "disputed" ? "bg-pink" : "bg-fg")}
                    style={{ width: n ? `${Math.max(2, (n / max) * 100)}%` : 0 }}
                  />
                </span>
                <span className="text-right font-mono font-semibold tabular-nums">{formatCount(n)}</span>
              </Link>
            </li>
          );
        })}
      </ul>
    </section>
  );
}

function Row({ label, value, href, strong = false }: { label: string; value: ReactNode; href?: string; strong?: boolean }) {
  const inner = (
    <>
      <dt className={cn("min-w-0", strong ? "font-semibold" : "text-muted")}>{label}</dt>
      <dd className={cn("text-right font-mono tabular-nums", strong ? "text-lg font-semibold" : "font-semibold")}>{value}</dd>
    </>
  );
  const cls = "flex min-h-10 items-center justify-between gap-3 py-1.5";
  return href ? (
    <Link href={href} className={cn(cls, "-mx-2 rounded-xl px-2 transition-colors hover:bg-surface-2")}>
      {inner}
    </Link>
  ) : (
    <div className={cls}>{inner}</div>
  );
}

function Users({ stats }: { stats: AdminStats }) {
  const t = usePrefs().t.admin.overview;
  const u = stats.users;
  return (
    <section aria-labelledby="users-title" className="box rounded-3xl p-5 md:p-6">
      <PanelHead id="users-title" title={t.usersTitle} href="/admin/users" />
      <dl className="mt-3 divide-y divide-line text-sm">
        <Row label={t.users.total} value={formatCount(u.total)} strong />
        <Row label={t.users.creators} value={formatCount(u.creators)} href="/admin/users?role=creator" />
        <Row label={t.users.brands} value={formatCount(u.brands)} href="/admin/users?role=brand" />
        <Row label={t.users.admins} value={formatCount(u.admins)} href="/admin/users?role=admin" />
        <Row label={t.users.active} value={formatCount(u.active)} href="/admin/users?status=active" />
        <Row label={t.users.suspended} value={formatCount(u.suspended)} href="/admin/users?status=suspended" />
        <Row label={t.users.deleted} value={formatCount(u.deleted)} />
        <Row label={t.users.new7d} value={formatCount(u.new_7d)} />
        <Row label={t.users.new30d} value={formatCount(u.new_30d)} />
      </dl>
    </section>
  );
}

function Money({ stats }: { stats: AdminStats }) {
  const t = usePrefs().t.admin.overview;
  const o = stats.orders;
  return (
    <section aria-labelledby="money-title" className="box rounded-3xl p-5 md:p-6">
      <PanelHead id="money-title" title={t.moneyTitle} href="/admin/orders" />
      <dl className="mt-3 divide-y divide-line text-sm">
        <Row label={t.money.revenue30d} value={formatPkr(o.revenue_paisa_30d)} strong />
        <Row label={t.money.revenueAll} value={formatPkr(o.revenue_paisa_all_time)} />
        <Row label={t.money.paid30d} value={formatCount(o.paid_30d)} href="/admin/orders?status=paid" />
        <Row label={t.money.pending} value={formatCount(o.pending)} href="/admin/orders?status=pending" />
        <Row label={t.money.sparks} value={formatCount(stats.sparks_in_circulation)} />
      </dl>
    </section>
  );
}

function Moderation({ stats, id = "mod", className }: { stats: AdminStats; id?: string; className?: string }) {
  const { t: all } = usePrefs();
  const t = all.admin.overview;
  const b = stats.brands;
  return (
    <section aria-labelledby={`${id}-title`} className={cn("box rounded-3xl p-5 md:p-6", className)}>
      <PanelHead id={`${id}-title`} title={t.brandsTitle} href="/admin/verification?badge=all" />
      <dl className="mt-3 divide-y divide-line text-sm">
        <Row label={all.admin.common.badgeChip.verified} value={formatCount(b.verified)} href="/admin/verification?badge=verified" />
        <Row label={all.admin.common.badgeChip.unverified} value={formatCount(b.unverified)} href="/admin/verification" />
      </dl>
      <h2 className="mt-5 font-display text-lg font-bold tracking-tight">{t.reportsTitle}</h2>
      <dl className="mt-3 divide-y divide-line text-sm">
        <Row label={t.reports.open} value={formatCount(stats.reports.open)} href="/admin/reports" />
        <Row label={t.reports.total} value={formatCount(stats.reports.total)} href="/admin/reports?status=resolved" />
      </dl>
    </section>
  );
}

function OverviewSkeleton() {
  return (
    <div className="grid gap-6 lg:grid-cols-[minmax(0,1fr)_22rem]" aria-hidden>
      {[0, 1].map((col) => (
        <div key={col} className="flex flex-col gap-6">
          {[0, 1].map((i) => (
            <div key={i} className="box rounded-3xl p-6 motion-safe:animate-pulse">
              <span className="block h-4 w-1/3 rounded-full bg-surface-2" />
              <span className="mt-5 block h-3 w-full rounded-full bg-surface-2" />
              <span className="mt-3 block h-3 w-5/6 rounded-full bg-surface-2" />
              <span className="mt-3 block h-3 w-2/3 rounded-full bg-surface-2" />
            </div>
          ))}
        </div>
      ))}
    </div>
  );
}
