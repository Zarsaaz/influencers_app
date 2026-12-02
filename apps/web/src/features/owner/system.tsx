"use client";

import { Clock } from "lucide-react";
import { EmptyState } from "@/components/app/page-parts";
import { usePrefs } from "@/components/providers";
import { AdminTable, td, th, When } from "@/features/admin/parts";
import { fmt } from "@/i18n/format";
import { cn } from "@/lib/cn";
import { formatCount, formatKarachiDate, formatKarachiTime } from "@/lib/numbers";
import { useSystem } from "./api";
import { ms, uptime } from "./format";
import { LoadFailed, Rows, Section, SectionHeader, SectionSkeleton, StatusChip } from "./parts";
import type { PlatformSystem as SystemData } from "@/lib/api/types";

/** /owner/system: dependency health, the running build, providers, dropped events and job runs. */
export function OwnerSystem() {
  const t = usePrefs().t.owner.system;
  const query = useSystem();
  const data = query.data;
  return (
    <>
      <SectionHeader title={t.title} sub={t.sub} updatedAt={data ? query.dataUpdatedAt : undefined} fetching={query.isFetching} />
      {query.isPending ? (
        <SectionSkeleton />
      ) : query.isError || !data ? (
        <LoadFailed onRetry={() => query.refetch()} />
      ) : (
        <SystemBody data={data} />
      )}
    </>
  );
}

/** "every 60 min", "every 5 min", "every 24 h" from a job's interval. */
function every(secs: number, t: { everyMin: string; everyHour: string }): string {
  return secs >= 3600 && secs % 3600 === 0
    ? fmt(t.everyHour, { n: secs / 3600 })
    : fmt(t.everyMin, { n: Math.max(1, Math.round(secs / 60)) });
}

function SystemBody({ data }: { data: SystemData }) {
  const { t: all } = usePrefs();
  const t = all.owner.system;
  const health = (ok: boolean, latency: number | null) => (
    <span className="inline-flex items-center gap-3">
      <span className="font-mono">{ms(latency)}</span>
      <StatusChip tone={ok ? "ok" : "bad"}>{ok ? t.ok : t.failing}</StatusChip>
    </span>
  );
  const a = data.analytics;
  const b = a.beacons;
  const l = data.logs;
  const warnIf = (n: number) => <span className={cn(n > 0 && "text-danger")}>{formatCount(n)}</span>;

  return (
    <div className="flex flex-col gap-6">
      <div className="grid gap-6 md:grid-cols-2 xl:grid-cols-3">
        <Section title={t.health}>
          <Rows
            rows={[
              { label: t.db, value: health(data.database.ok, data.database.latency_ms) },
              { label: t.redis, value: health(data.redis.ok, data.redis.latency_ms) },
            ]}
          />
        </Section>
        <Section title={t.build}>
          <Rows
            rows={[
              { label: t.version, value: data.version },
              { label: t.env, value: data.app_env },
              { label: t.uptime, value: uptime(data.uptime_secs) },
              { label: t.started, value: `${formatKarachiDate(data.started_at)}, ${formatKarachiTime(data.started_at)}` },
            ]}
          />
        </Section>
        <Section title={t.providers}>
          <Rows
            rows={[
              { label: t.provider.payments, value: data.providers.payments },
              { label: t.provider.instagram, value: data.providers.instagram },
            ]}
          />
        </Section>
      </div>

      <div className="grid gap-6 lg:grid-cols-2">
        <Section title={t.analytics} aside={t.sinceStart}>
          <Rows
            rows={[
              { label: t.lastFlush, value: a.last_flush_at ? <When iso={a.last_flush_at} inline /> : t.never },
              { label: t.flushLag, value: fmt(t.seconds, { n: formatCount(a.flush_lag_secs) }) },
              { label: t.flushFailures, value: warnIf(a.flush_failures) },
              { label: t.flushDropped, value: warnIf(a.flush_dropped) },
              { label: t.beacons.accepted, value: formatCount(b.accepted) },
              { label: t.beacons.bot, value: formatCount(b.bot) },
              { label: t.beacons.prefetch, value: formatCount(b.prefetch) },
              { label: t.beacons.invalid, value: formatCount(b.invalid) },
              { label: t.beacons.rate_limited, value: formatCount(b.rate_limited) },
              { label: t.beacons.dropped, value: warnIf(b.dropped) },
              { label: t.beacons.unavailable, value: warnIf(b.unavailable) },
            ]}
          />
        </Section>
        <Section title={t.logCapture} aside={t.sinceStart}>
          <Rows
            rows={[
              { label: t.logs.captured, value: formatCount(l.captured) },
              { label: t.logs.written, value: formatCount(l.written) },
              { label: t.logs.dropped, value: warnIf(l.dropped) },
              { label: t.logs.write_failed, value: warnIf(l.write_failed) },
              { label: t.logs.warn_24h, value: formatCount(l.warn_24h) },
              { label: t.logs.error_24h, value: warnIf(l.error_24h) },
            ]}
          />
        </Section>
      </div>

      <Section title={t.jobs}>
        {data.jobs.length === 0 ? (
          <EmptyState icon={<Clock />} title={t.jobsNone} body={t.jobsNoneBody} />
        ) : (
          <AdminTable
            caption={t.jobs}
            minWidth="min-w-[52rem]"
            head={
              <>
                <th scope="col" className={th}>{t.cols.job}</th>
                <th scope="col" className={th}>{t.cols.last}</th>
                <th scope="col" className={cn(th, "text-right")}>{t.cols.duration}</th>
                <th scope="col" className={th}>{t.cols.result}</th>
                <th scope="col" className={cn(th, "text-right")}>{t.cols.runs}</th>
                <th scope="col" className={th}>{t.cols.note}</th>
              </>
            }
          >
            {data.jobs.map((j) => (
              <tr key={j.job}>
                <td className={td}>
                  <span className="block font-mono text-xs font-semibold">{j.job}</span>
                  <span className="block text-xs text-muted">{every(j.interval_secs, t)}</span>
                </td>
                <td className={cn(td, "text-xs")}>
                  {j.last_started_at ? <When iso={j.last_started_at} /> : <span className="text-muted">{t.never}</span>}
                </td>
                <td className={cn(td, "whitespace-nowrap text-right font-mono tabular-nums")}>{ms(j.last_duration_ms)}</td>
                <td className={td}>
                  {!j.last_started_at ? (
                    <span className="text-muted">{all.owner.common.dash}</span>
                  ) : j.last_ok === null ? (
                    <StatusChip tone="warn">{t.jobRunning}</StatusChip>
                  ) : j.last_ok ? (
                    <StatusChip tone="ok">{t.jobOk}</StatusChip>
                  ) : (
                    <StatusChip tone="bad">{t.jobFailed}</StatusChip>
                  )}
                </td>
                <td className={cn(td, "whitespace-nowrap text-right font-mono tabular-nums")}>
                  {formatCount(j.runs_24h)}
                  {j.failed_24h > 0 && <span className="ml-1.5 text-danger">({fmt(t.failedN, { n: formatCount(j.failed_24h) })})</span>}
                </td>
                <td className={cn(td, "max-w-[26rem] font-mono text-xs text-muted [overflow-wrap:anywhere]")}>
                  {j.last_note || all.owner.common.dash}
                </td>
              </tr>
            ))}
          </AdminTable>
        )}
      </Section>
    </div>
  );
}
