"use client";

import { Route } from "lucide-react";
import { EmptyState } from "@/components/app/page-parts";
import { Alert } from "@/components/ui/alert";
import { usePrefs } from "@/components/providers";
import { AdminTable, pick, td, th, useUrlParams } from "@/features/admin/parts";
import { fmt } from "@/i18n/format";
import { cn } from "@/lib/cn";
import { formatCount } from "@/lib/numbers";
import { useTraffic, type Granularity, type TrafficRange } from "./api";
import { BarList, TimeChart } from "./charts";
import { bucketLong, bucketTick, ms, p95, ratio } from "./format";
import { FilterRow, LoadFailed, Metric, MetricStrip, Refetching, Section, SectionHeader, SectionSkeleton, Segmented } from "./parts";
import type { PlatformTraffic } from "@/lib/api/types";

const RANGES: readonly TrafficRange[] = ["24h", "7d", "30d"];
const GRANULARITIES: readonly Granularity[] = ["hour", "day"];

/** /owner/traffic?range=&per=: page views and visitors from the beacon, API load and errors from the server. */
export function OwnerTraffic() {
  const { t: all } = usePrefs();
  const t = all.owner.traffic;
  const c = all.owner.common;
  const url = useUrlParams();
  const range = pick(url.get("range"), RANGES, "24h");
  // A day has no daily buckets worth a chart: 24 hours always reads per hour.
  const granularity = range === "24h" ? "hour" : pick(url.get("per"), GRANULARITIES, range === "30d" ? "day" : "hour");
  const query = useTraffic(range, granularity);
  const data = query.data;

  return (
    <>
      <SectionHeader title={t.title} sub={t.sub} updatedAt={data ? query.dataUpdatedAt : undefined} fetching={query.isFetching} />
      <FilterRow>
        <Segmented
          label={c.range}
          value={range}
          options={RANGES.map((r) => ({ value: r, label: c.ranges[r] ?? r }))}
          onChange={(r) => url.set({ range: r === "24h" ? null : r, per: null })}
        />
        {range !== "24h" && (
          <Segmented
            label={c.per}
            value={granularity}
            options={[
              { value: "hour", label: c.hour },
              { value: "day", label: c.day },
            ]}
            onChange={(g) => url.set({ per: g })}
          />
        )}
      </FilterRow>
      {query.isPending ? (
        <SectionSkeleton />
      ) : query.isError || !data ? (
        <LoadFailed onRetry={() => query.refetch()} />
      ) : (
        <Refetching active={query.isPlaceholderData}>
          <TrafficBody data={data} per={granularity} spansDays={range !== "24h"} />
        </Refetching>
      )}
    </>
  );
}

function TrafficBody({ data, per, spansDays }: { data: PlatformTraffic; per: Granularity; spansDays: boolean }) {
  const { t: all } = usePrefs();
  const t = all.owner.traffic;
  const tick = (k: string) => bucketTick(k, per, spansDays);
  const long = (k: string) => bucketLong(k, per);
  const totals = data.api_totals;
  const apiX = data.api.map((p) => p.at);

  return (
    <div className="flex flex-col gap-6">
      <MetricStrip cells={6}>
        <Metric label={t.views} value={formatCount(data.page_views_total)} />
        <Metric label={t.api} value={formatCount(totals.requests)} />
        <Metric label={t.rate4xx} value={ratio(totals.error_rate_4xx)} sub={fmt(t.responses, { n: formatCount(totals.client_errors) })} />
        <Metric label={t.rate5xx} value={ratio(totals.error_rate_5xx, 2)} sub={fmt(t.responses, { n: formatCount(totals.server_errors) })} />
        <Metric label={t.latency} value={p95(totals.p95_ms)} />
        <Metric label={t.rateLimited} value={formatCount(totals.rate_limited)} sub={t.rateLimitedSub} />
      </MetricStrip>

      {!data.live && <Alert tone="info">{t.notLive}</Alert>}

      <div className="grid gap-6 lg:grid-cols-[minmax(0,1fr)_minmax(0,24rem)] lg:items-start">
        <section className="box min-w-0 rounded-3xl p-5 md:p-6">
          <TimeChart
            headingLevel="h2"
            title={t.pages}
            summary={<p className="text-sm text-muted">{t.visitorsNote}</p>}
            kind="line"
            legendValue="none"
            x={data.page_views.map((p) => p.at)}
            series={[
              { key: "views", label: t.views, color: "var(--chart-1)", values: data.page_views.map((p) => p.count) },
              { key: "visitors", label: t.visitors, color: "var(--chart-2)", values: data.visitors.map((p) => p.count) },
            ]}
            xTick={tick}
            xLong={long}
          />
        </section>
        <Section title={t.topPages}>
          <BarList
            items={data.top_pages.map((p) => ({
              key: p.path,
              label: <span className="font-mono text-xs">{p.path}</span>,
              value: p.views,
            }))}
            labelWidth="minmax(0,11rem)"
            empty={<p className="text-sm text-muted">{t.pagesNone}</p>}
          />
        </Section>
      </div>

      <div className="grid gap-6 lg:grid-cols-3">
        <section className="box min-w-0 rounded-3xl p-5 md:p-6">
          <TimeChart
            headingLevel="h2"
            title={t.api}
            kind="bar"
            height={150}
            x={apiX}
            series={[{ key: "requests", label: t.api, color: "var(--chart-1)", values: data.api.map((p) => p.requests) }]}
            xTick={tick}
            xLong={long}
          />
        </section>
        <section className="box min-w-0 rounded-3xl p-5 md:p-6">
          {/* Status colours: these series mean "something went wrong". */}
          <TimeChart
            headingLevel="h2"
            title={t.errors}
            kind="line"
            height={150}
            x={apiX}
            series={[
              { key: "e4xx", label: t.errors4xx, color: "var(--muted)", values: data.api.map((p) => p.client_errors) },
              { key: "e5xx", label: t.errors5xx, color: "var(--danger)", values: data.api.map((p) => p.server_errors) },
            ]}
            xTick={tick}
            xLong={long}
          />
        </section>
        <section className="box min-w-0 rounded-3xl p-5 md:p-6">
          <TimeChart
            headingLevel="h2"
            title={t.latency}
            summary={<p className="text-sm text-muted">{t.latencyNote}</p>}
            kind="line"
            height={150}
            x={apiX}
            series={[{ key: "p95", label: t.latency, color: "var(--chart-1)", values: data.api.map((p) => p.p95_ms) }]}
            format={p95}
            axisFormat={(v) => ms(v)}
            legendValue="latest"
            xTick={tick}
            xLong={long}
          />
        </section>
      </div>

      <Section title={t.topEndpoints}>
        {data.top_endpoints.length === 0 ? (
          <EmptyState icon={<Route />} title={t.endpointsNone} body={t.endpointsNoneBody} />
        ) : (
          <AdminTable
            caption={t.topEndpoints}
            minWidth="min-w-[46rem]"
            head={
              <>
                <th scope="col" className={th}>{t.cols.route}</th>
                <th scope="col" className={cn(th, "text-right")}>{t.cols.requests}</th>
                <th scope="col" className={cn(th, "text-right")}>{t.cols.e4}</th>
                <th scope="col" className={cn(th, "text-right")}>{t.cols.e5}</th>
                <th scope="col" className={cn(th, "text-right")}>{t.cols.errorRate}</th>
                <th scope="col" className={cn(th, "text-right")}>{t.cols.p95}</th>
                <th scope="col" className={cn(th, "text-right")}>{t.cols.avg}</th>
              </>
            }
          >
            {data.top_endpoints.map((e) => (
              <tr key={e.route}>
                <td className={cn(td, "font-mono text-xs [overflow-wrap:anywhere]")}>{e.route}</td>
                <td className={cn(td, "text-right font-mono tabular-nums")}>{formatCount(e.requests)}</td>
                <td className={cn(td, "text-right font-mono tabular-nums", !e.client_errors && "text-muted")}>
                  {formatCount(e.client_errors)}
                </td>
                <td className={cn(td, "text-right font-mono tabular-nums", e.server_errors ? "font-semibold text-danger" : "text-muted")}>
                  {formatCount(e.server_errors)}
                </td>
                <td className={cn(td, "text-right font-mono tabular-nums")}>{ratio(e.error_rate)}</td>
                <td className={cn(td, "whitespace-nowrap text-right font-mono tabular-nums")}>{p95(e.p95_ms)}</td>
                <td className={cn(td, "whitespace-nowrap text-right font-mono tabular-nums")}>{ms(e.avg_ms)}</td>
              </tr>
            ))}
          </AdminTable>
        )}
      </Section>
    </div>
  );
}
