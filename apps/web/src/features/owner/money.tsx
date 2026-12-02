"use client";

import { Receipt, Ticket } from "lucide-react";
import { EmptyState } from "@/components/app/page-parts";
import { usePrefs } from "@/components/providers";
import { AdminTable, pick, td, th, useUrlParams, When } from "@/features/admin/parts";
import { MethodIcon, productName } from "@/features/billing/labels";
import { useOptions } from "@/features/creator/api";
import { fmt } from "@/i18n/format";
import { cn } from "@/lib/cn";
import { formatPkr, formatPkrCompact } from "@/lib/money";
import { formatCount } from "@/lib/numbers";
import { useMoney, type MoneyRange } from "./api";
import { BarList, TimeChart } from "./charts";
import { bucketLong, bucketTick, ratio } from "./format";
import { FilterRow, LoadFailed, Metric, MetricStrip, Refetching, Section, SectionHeader, SectionSkeleton, Segmented } from "./parts";
import type { PlatformMoney } from "@/lib/api/types";

export const MONEY_RANGES: readonly MoneyRange[] = ["7d", "30d", "90d", "365d"];

/** /owner/money?range=: revenue per day, where it comes from, and the latest paid orders. */
export function OwnerMoney() {
  const { t: all } = usePrefs();
  const t = all.owner.money;
  const c = all.owner.common;
  const url = useUrlParams();
  const range = pick(url.get("range"), MONEY_RANGES, "30d");
  const query = useMoney(range);
  const data = query.data;

  return (
    <>
      <SectionHeader title={t.title} sub={t.sub} updatedAt={data ? query.dataUpdatedAt : undefined} fetching={query.isFetching} />
      <FilterRow>
        <Segmented
          label={c.range}
          value={range}
          options={MONEY_RANGES.map((r) => ({ value: r, label: c.ranges[r] ?? r }))}
          onChange={(r) => url.set({ range: r === "30d" ? null : r })}
        />
      </FilterRow>
      {query.isPending ? (
        <SectionSkeleton />
      ) : query.isError || !data ? (
        <LoadFailed onRetry={() => query.refetch()} />
      ) : (
        <Refetching active={query.isPlaceholderData}>
          <MoneyBody data={data} />
        </Refetching>
      )}
    </>
  );
}

function MoneyBody({ data }: { data: PlatformMoney }) {
  const { t: all, lang } = usePrefs();
  const t = all.owner.money;
  const products = useOptions(null).data?.products ?? [];
  const methodLabel = (m: string) => t.methods[m] ?? m;
  const avg = data.paid_orders ? Math.round(data.revenue_paisa / data.paid_orders) : 0;
  const passes = (["brand_pass", "creator_pass"] as const).map((kind) => ({
    key: kind,
    label: productName(kind, products, lang),
    value: data.active_passes[kind],
  }));

  return (
    <div className="flex flex-col gap-6">
      <MetricStrip cells={4}>
        <Metric label={t.revenue} value={formatPkr(data.revenue_paisa)} />
        <Metric label={t.paidOrders} value={formatCount(data.paid_orders)} />
        <Metric
          label={t.failedRate}
          value={ratio(data.orders.failed_rate)}
          sub={fmt(t.failedSub, {
            failed: formatCount(data.orders.failed),
            total: formatCount(data.orders.paid + data.orders.failed),
          })}
        />
        <Metric label={t.avgOrder} value={data.paid_orders ? formatPkr(avg) : "-"} />
      </MetricStrip>

      <section className="box rounded-3xl p-5 md:p-6">
        <TimeChart
          headingLevel="h2"
          title={t.daily}
          kind="bar"
          x={data.daily.map((d) => d.day)}
          series={[{ key: "revenue", label: t.revenue, color: "var(--chart-1)", values: data.daily.map((d) => d.revenue_paisa) }]}
          format={formatPkr}
          axisFormat={formatPkrCompact}
          xTick={(k) => bucketTick(k)}
          xLong={bucketLong}
        />
      </section>

      <div className="grid gap-6 lg:grid-cols-2">
        <Section title={t.byProduct}>
          <BarList
            items={data.by_product.map((p) => ({
              key: p.key,
              label: productName(p.key, products, lang),
              value: p.revenue_paisa,
              note: fmt(t.ordersN, { n: formatCount(p.orders) }),
            }))}
            format={formatPkr}
            empty={<p className="text-sm text-muted">{t.ordersNone}</p>}
          />
        </Section>
        <Section title={t.byMethod}>
          <BarList
            items={data.by_method.map((m) => ({
              key: m.key,
              label: (
                <span className="inline-flex items-center gap-2">
                  <MethodIcon method={m.key} className="size-4 shrink-0 text-muted" />
                  {methodLabel(m.key)}
                </span>
              ),
              value: m.revenue_paisa,
              note: fmt(t.ordersN, { n: formatCount(m.orders) }),
            }))}
            format={formatPkr}
            empty={<p className="text-sm text-muted">{t.ordersNone}</p>}
          />
        </Section>
      </div>

      <div className="grid gap-6 lg:grid-cols-[minmax(0,1fr)_minmax(0,20rem)] lg:items-start">
        <Section title={t.latest}>
          {data.latest_paid.length === 0 ? (
            <EmptyState icon={<Receipt />} title={t.latestNone} body={t.ordersNoneBody} />
          ) : (
            <AdminTable
              caption={t.latest}
              minWidth="min-w-[40rem]"
              head={
                <>
                  <th scope="col" className={th}>{t.cols.when}</th>
                  <th scope="col" className={th}>{t.cols.buyer}</th>
                  <th scope="col" className={th}>{t.cols.product}</th>
                  <th scope="col" className={th}>{t.cols.method}</th>
                  <th scope="col" className={cn(th, "text-right")}>{t.cols.amount}</th>
                </>
              }
            >
              {data.latest_paid.map((o) => (
                <tr key={o.id}>
                  <td className={cn(td, "text-xs")}><When iso={o.paid_at} /></td>
                  <td className={td}>
                    <span className="block font-semibold [overflow-wrap:anywhere]">{o.buyer ?? all.admin.common.deletedAccount}</span>
                    <span className="block text-xs text-muted">{all.admin.common.roles[o.buyer_role] ?? o.buyer_role}</span>
                  </td>
                  <td className={cn(td, "whitespace-nowrap")}>{productName(o.product, products, lang)}</td>
                  <td className={cn(td, "whitespace-nowrap")}>
                    <span className="inline-flex items-center gap-1.5">
                      <MethodIcon method={o.method} className="size-4 text-muted" /> {methodLabel(o.method)}
                    </span>
                    {o.provider === "mock" && <span className="block text-xs text-muted">{t.methods.mock}</span>}
                  </td>
                  <td className={cn(td, "text-right font-mono font-semibold tabular-nums")}>{formatPkr(o.amount_paisa)}</td>
                </tr>
              ))}
            </AdminTable>
          )}
        </Section>
        <Section title={t.passes}>
          {passes.every((p) => p.value === 0) ? (
            <EmptyState icon={<Ticket />} title={t.passesNone} body={t.passesNoneBody} />
          ) : (
            <BarList labelWidth="8rem" items={passes} />
          )}
        </Section>
      </div>
    </div>
  );
}
