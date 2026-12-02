"use client";

import { CircleAlert, CircleCheck, CircleX, LoaderCircle, RefreshCw, type LucideIcon } from "lucide-react";
import type { ReactNode } from "react";
import { PageHeader } from "@/components/app/page-parts";
import { useCopy } from "@/components/providers";
import { Alert } from "@/components/ui/alert";
import { buttonClasses } from "@/components/ui/button";
import { FilterTabs } from "@/features/admin/parts";
import { fmtNode } from "@/i18n/format-node";
import { cn } from "@/lib/cn";
import { formatKarachiTime } from "@/lib/numbers";

/* ------------------------------------------------------------------ header */

/** Section title, its sub line, and when the numbers were fetched (polling sections only). */
export function SectionHeader({
  title,
  sub,
  updatedAt,
  fetching = false,
  actions,
}: {
  title: string;
  sub: string;
  /** Epoch ms of the last successful fetch, for "Updated 14:05". */
  updatedAt?: number;
  fetching?: boolean;
  actions?: ReactNode;
}) {
  const t = useCopy().owner.common;
  return (
    <PageHeader
      title={title}
      sub={sub}
      actions={
        actions ??
        (updatedAt ? (
          <p className="flex items-center gap-2 text-sm text-muted" title={t.live}>
            <span
              className={cn("size-2 shrink-0 rounded-full bg-chart-1", fetching && "motion-safe:animate-pulse")}
              aria-hidden
            />
            {fmtNode(t.updated, { time: <span className="font-mono">{formatKarachiTime(new Date(updatedAt).toISOString())}</span> })}
          </p>
        ) : undefined)
      }
    />
  );
}

/** The one filter row above everything it scopes (dataviz: filters sit above the charts). */
export function FilterRow({ children }: { children: ReactNode }) {
  return <div className="mb-6 flex flex-wrap items-center gap-3">{children}</div>;
}

/** Range / granularity segmented control, labelled for screen readers. */
export function Segmented<T extends string>({
  label,
  value,
  options,
  onChange,
}: {
  label: string;
  value: T;
  options: { value: T; label: string }[];
  onChange: (value: T) => void;
}) {
  return (
    <div className="flex min-w-0 items-center gap-2">
      <span className="text-sm text-muted" aria-hidden>
        {label}
      </span>
      <FilterTabs label={label} value={value} options={options} onChange={onChange} />
    </div>
  );
}

/* ------------------------------------------------------------------ panels */

/** A solid section box with a heading and an optional right-hand note or control. */
export function Section({
  title,
  aside,
  children,
  className,
}: {
  title: string;
  aside?: ReactNode;
  children: ReactNode;
  className?: string;
}) {
  return (
    <section className={cn("box min-w-0 rounded-3xl p-5 md:p-6", className)}>
      <div className="flex flex-wrap items-baseline justify-between gap-x-4 gap-y-1">
        <h2 className="font-display text-lg font-bold tracking-tight">{title}</h2>
        {aside && <div className="text-sm text-muted">{aside}</div>}
      </div>
      <div className="mt-4">{children}</div>
    </section>
  );
}

/** Label / value rows (value in mono, right-aligned). */
export function Rows({ rows }: { rows: { label: ReactNode; value: ReactNode; strong?: boolean }[] }) {
  return (
    <dl className="divide-y divide-line text-sm">
      {rows.map((r, i) => (
        <div key={i} className="flex min-h-10 items-center justify-between gap-3 py-1.5">
          <dt className={cn("min-w-0", r.strong ? "font-semibold" : "text-muted")}>{r.label}</dt>
          <dd className={cn("text-right font-mono tabular-nums", r.strong ? "text-base font-semibold" : "font-semibold")}>
            {r.value}
          </dd>
        </div>
      ))}
    </dl>
  );
}

/**
 * The headline numbers as one strip: cells divided by hairlines inside a single box (not a grid of
 * separate cards). Each cell: label, the number, one supporting line, and an optional trend.
 * Column counts divide the cell count, so no row is ever left with a hole.
 */
export function MetricStrip({ cells, children }: { cells: 4 | 6; children: ReactNode }) {
  return (
    <section className="box @container overflow-hidden rounded-3xl">
      {/* 1px gaps over a line-coloured ground draw the hairlines. */}
      <div
        className={cn(
          "grid grid-cols-2 gap-px bg-line",
          cells === 6 ? "@3xl:grid-cols-3 @6xl:grid-cols-6" : "@4xl:grid-cols-4",
        )}
      >
        {children}
      </div>
    </section>
  );
}

export function Metric({
  label,
  value,
  sub,
  trend,
}: {
  label: string;
  value: ReactNode;
  sub?: ReactNode;
  trend?: ReactNode;
}) {
  return (
    <div className="flex min-w-0 flex-col bg-surface p-4 @md:p-5">
      <p className="text-sm font-semibold text-muted">{label}</p>
      <p className="mt-1.5 font-mono text-xl font-semibold leading-tight tracking-tight [overflow-wrap:anywhere] @md:text-2xl @6xl:text-[1.75rem]">
        {value}
      </p>
      {sub && <p className="mt-1 text-sm text-muted">{sub}</p>}
      {trend && <div className="mt-auto w-full max-w-40 pt-3">{trend}</div>}
    </div>
  );
}

/* ------------------------------------------------------------------ states */

export function LoadFailed({ onRetry }: { onRetry: () => void }) {
  const t = useCopy().owner.common;
  return (
    <Alert
      title={t.loadError}
      action={
        <button type="button" onClick={onRetry} className={buttonClasses("outline", "sm")}>
          <RefreshCw className="size-4" aria-hidden /> {t.retry}
        </button>
      }
    />
  );
}

/** Placeholder blocks while a section loads for the first time (refetches keep the old render). */
export function SectionSkeleton({ blocks = 4 }: { blocks?: number }) {
  return (
    <div className="grid gap-6 lg:grid-cols-2" aria-hidden>
      {Array.from({ length: blocks }, (_, i) => (
        <div key={i} className={cn("box rounded-3xl p-6 motion-safe:animate-pulse", i === 0 && "lg:col-span-2")}>
          <span className="block h-4 w-1/4 rounded-full bg-surface-2" />
          <span className="mt-6 block h-28 w-full rounded-2xl bg-surface-2" />
        </div>
      ))}
    </div>
  );
}

/** Dims a section's content while a range change loads (the frame never jumps). */
export function Refetching({ active, children }: { active: boolean; children: ReactNode }) {
  return (
    <div aria-busy={active} className={cn("transition-opacity duration-150", active && "opacity-60")}>
      {children}
    </div>
  );
}

/* ------------------------------------------------------------------ status */

type Tone = "ok" | "warn" | "bad";
const TONES: Record<Tone, { icon: LucideIcon; cls: string }> = {
  ok: { icon: CircleCheck, cls: "border-ink bg-volt text-ink" },
  warn: { icon: CircleAlert, cls: "border-ink bg-chai text-ink" },
  bad: { icon: CircleX, cls: "border-ink bg-pink text-ink" },
};

/** State chip: always an icon and a word, never colour alone. */
export function StatusChip({ tone, children }: { tone: Tone; children: ReactNode }) {
  const s = TONES[tone];
  return (
    <span className={cn("inline-flex h-7 items-center gap-1.5 whitespace-nowrap rounded-full border-2 px-2.5 text-xs font-semibold", s.cls)}>
      <s.icon className="size-3.5 shrink-0" aria-hidden /> {children}
    </span>
  );
}

/* ------------------------------------------------------------------ feeds */

/** Manual refresh for on-demand feeds (activity, logs): back to the newest page. */
export function RefreshButton({ busy, onClick }: { busy: boolean; onClick: () => void }) {
  const t = useCopy().owner.common;
  return (
    <button type="button" onClick={onClick} disabled={busy} className={buttonClasses("outline", "sm")}>
      <RefreshCw className={cn("size-4", busy && "motion-safe:animate-spin")} aria-hidden /> {t.refresh}
    </button>
  );
}

export function LoadMore({ hasMore, loading, onMore }: { hasMore: boolean; loading: boolean; onMore: () => void }) {
  const t = useCopy().owner.common;
  return (
    <div className="mt-4 flex justify-center border-t-2 border-line pt-4">
      {hasMore ? (
        <button type="button" onClick={onMore} disabled={loading} className={buttonClasses("outline", "sm")}>
          {loading && <LoaderCircle className="size-4 animate-spin" aria-hidden />}
          {loading ? t.loading : t.loadMore}
        </button>
      ) : (
        <p className="text-sm text-muted">{t.noMore}</p>
      )}
    </div>
  );
}

