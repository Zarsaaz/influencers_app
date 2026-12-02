"use client";

import { usePrefs } from "@/components/providers";
import { DealStatusChip } from "@/features/deals/labels";
import { fmt } from "@/i18n/format";
import type { DealStatus } from "@/lib/api/types";
import { formatPkr, formatPkrCompact } from "@/lib/money";
import { formatCount } from "@/lib/numbers";
import { useOverview } from "./api";
import { BarList, Sparkline, TimeChart } from "./charts";
import { bucketLong, bucketTick, p95, ratio } from "./format";
import { LoadFailed, Metric, MetricStrip, Rows, Section, SectionHeader, SectionSkeleton, StatusChip } from "./parts";
import type { PlatformApiHealth as ApiHealth, PlatformOverview as Overview } from "@/lib/api/types";

const DEAL_ORDER: DealStatus[] = [
  "offered",
  "accepted",
  "submitted",
  "approved",
  "paid",
  "completed",
  "disputed",
  "declined",
  "withdrawn",
  "cancelled",
  "expired",
];

/** /owner: the headline numbers with their last two weeks, then the breakdowns behind them. */
export function OwnerOverview() {
  const t = usePrefs().t.owner.overview;
  const query = useOverview();
  const data = query.data;

  return (
    <>
      <SectionHeader title={t.title} sub={t.sub} updatedAt={data ? query.dataUpdatedAt : undefined} fetching={query.isFetching} />
      {query.isPending ? (
        <SectionSkeleton />
      ) : query.isError || !data ? (
        <LoadFailed onRetry={() => query.refetch()} />
      ) : (
        <div className="flex flex-col gap-6">
          <Headline data={data} />
          {/* Two columns from lg; from 2xl the deals and revenue sections sit side by side, not stacked and stretched. */}
          <div className="grid gap-6 lg:grid-cols-[minmax(0,1fr)_minmax(0,22rem)] lg:items-start 2xl:grid-cols-[minmax(0,1fr)_minmax(0,1fr)_minmax(0,24rem)]">
            <div className="flex min-w-0 flex-col gap-6 2xl:contents">
              <Deals data={data} />
              <Revenue data={data} />
            </div>
            <div className="flex min-w-0 flex-col gap-6">
              <Users data={data} />
              <Health data={data} />
              <Sparks data={data} />
            </div>
          </div>
        </div>
      )}
    </>
  );
}

/** Down at 5% server errors; degraded at 1%, a p95 over a second, or unreadable live counters. */
function healthState(h: ApiHealth): { tone: "ok" | "warn" | "bad"; key: "healthy" | "degraded" | "down" } {
  const rate = h.error_rate_5xx ?? 0;
  if (rate >= 0.05) return { tone: "bad", key: "down" };
  if (!h.live || rate >= 0.01 || (h.p95_ms ?? 0) > 1000) return { tone: "warn", key: "degraded" };
  return { tone: "ok", key: "healthy" };
}

function Headline({ data }: { data: Overview }) {
  const { t: all } = usePrefs();
  const t = all.owner.overview;
  const health = healthState(data.api_health);
  return (
    <MetricStrip cells={6}>
      <Metric
        label={t.users}
        value={formatCount(data.users.total)}
        sub={fmt(t.newToday, { n: formatCount(data.users.new_today) })}
        trend={<Sparkline kind="bar" values={data.users.series.map((d) => d.count)} />}
      />
      <Metric
        label={t.dau}
        value={formatCount(data.active_users.today)}
        sub={t.dauSub}
        trend={<Sparkline values={data.active_users.series.map((d) => d.count)} />}
      />
      <Metric
        label={t.revenue}
        value={formatPkrCompact(data.revenue.last_30d_paisa)}
        sub={`${t.revenue30} · ${all.owner.common.today} ${formatPkrCompact(data.revenue.today_paisa)}`}
        trend={<Sparkline kind="bar" values={data.revenue.series.map((d) => d.revenue_paisa)} />}
      />
      <Metric
        label={t.offers}
        value={formatCount(data.offers.sent_30d)}
        sub={`${t.offersSub} · ${fmt(t.acceptRate, { rate: ratio(data.offers.accept_rate_30d, 0) })}`}
      />
      <Metric
        label={t.sparks}
        value={formatCount(data.sparks.issued_30d)}
        sub={fmt(t.sparksLine, { spent: formatCount(data.sparks.spent_30d) })}
      />
      <Metric
        label={t.health}
        value={<StatusChip tone={health.tone}>{t[health.key]}</StatusChip>}
        sub={`${t.p95} ${p95(data.api_health.p95_ms)} · ${t.errorRate} ${ratio(data.api_health.error_rate_5xx, 2)}`}
      />
    </MetricStrip>
  );
}

function Deals({ data }: { data: Overview }) {
  const t = usePrefs().t.owner.overview;
  const counts = data.deals.by_status;
  return (
    <Section title={t.dealsTitle} aside={<span className="font-mono">{fmt(t.dealsTotal, { n: formatCount(data.deals.total) })}</span>}>
      <BarList
        labelWidth="9.5rem"
        items={DEAL_ORDER.map((status) => ({
          key: status,
          label: <DealStatusChip status={status} />,
          value: counts[status] ?? 0,
        }))}
      />
    </Section>
  );
}

function Revenue({ data }: { data: Overview }) {
  const { t: all } = usePrefs();
  const t = all.owner.overview;
  const c = all.owner.common;
  const r = data.revenue;
  return (
    <Section title={t.revenueTitle}>
      <div className="@container">
        <div className="grid gap-6 @2xl:grid-cols-[minmax(0,1fr)_minmax(0,17rem)] @2xl:items-start">
          <TimeChart
            title={t.revenue7}
            kind="bar"
            height={150}
            x={r.series.map((d) => d.day)}
            series={[{ key: "revenue", label: t.revenue, color: "var(--chart-1)", values: r.series.map((d) => d.revenue_paisa) }]}
            format={formatPkr}
            axisFormat={formatPkrCompact}
            xTick={(k) => bucketTick(k)}
            xLong={bucketLong}
          />
          <Rows
            rows={[
              { label: c.today, value: formatPkr(r.today_paisa) },
              { label: c.last7, value: formatPkr(r.last_7d_paisa) },
              { label: c.last30, value: formatPkr(r.last_30d_paisa), strong: true },
              { label: c.allTime, value: formatPkr(r.all_time_paisa) },
              { label: all.owner.money.paidOrders, value: formatCount(r.paid_orders) },
            ]}
          />
        </div>
      </div>
    </Section>
  );
}

function Users({ data }: { data: Overview }) {
  const t = usePrefs().t.owner.overview;
  const u = data.users;
  return (
    <Section title={t.usersTitle}>
      <Rows
        rows={[
          { label: t.byRole.creator, value: formatCount(u.creators) },
          { label: t.byRole.brand, value: formatCount(u.brands) },
          { label: t.byRole.admin, value: formatCount(u.admins) },
          { label: t.verified, value: formatCount(u.verified_brands) },
          { label: t.suspended, value: formatCount(u.suspended) },
          { label: t.new7, value: formatCount(u.new_7d) },
          { label: t.new30, value: formatCount(u.new_30d) },
        ]}
      />
    </Section>
  );
}

function Health({ data }: { data: Overview }) {
  const t = usePrefs().t.owner.overview;
  const h = data.api_health;
  const health = healthState(h);
  return (
    <Section title={t.healthTitle} aside={<StatusChip tone={health.tone}>{t[health.key]}</StatusChip>}>
      <p className="-mt-2 mb-2 text-sm text-muted">{fmt(t.window, { n: h.window_minutes })}</p>
      <Rows
        rows={[
          { label: t.requests, value: formatCount(h.requests) },
          { label: t.clientErrors, value: formatCount(h.client_errors) },
          { label: t.serverErrors, value: formatCount(h.server_errors) },
          { label: t.errorRate, value: ratio(h.error_rate_5xx, 2) },
          { label: t.p95, value: p95(h.p95_ms) },
          { label: t.rateLimited, value: formatCount(h.rate_limited) },
        ]}
      />
      {!h.live && <p className="mt-3 text-sm text-danger">{t.notLive}</p>}
    </Section>
  );
}

function Sparks({ data }: { data: Overview }) {
  const t = usePrefs().t.owner.overview;
  const s = data.sparks;
  return (
    <Section title={t.sparksTitle} aside={t.sparksSub}>
      <BarList
        labelWidth="6rem"
        items={[
          { key: "issued", label: t.issued, value: s.issued_30d },
          { key: "spent", label: t.spent, value: s.spent_30d },
        ]}
      />
    </Section>
  );
}
