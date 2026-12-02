"use client";

import { Banknote, RefreshCw } from "lucide-react";
import { useId, useState, type ReactNode } from "react";
import { EmptyState, Panel } from "@/components/app/page-parts";
import { usePrefs } from "@/components/providers";
import { Alert } from "@/components/ui/alert";
import { buttonClasses } from "@/components/ui/button";
import { fmtNode } from "@/i18n/format-node";
import type { MonthlyEarnings } from "@/lib/api/types";
import { cn } from "@/lib/cn";
import { formatPkr, formatPkrCompact } from "@/lib/money";
import { formatCount, formatMonth } from "@/lib/numbers";
import { useEarnings } from "./api";

function Row({ label, hint, children }: { label: string; hint?: ReactNode; children: ReactNode }) {
  return (
    <div className="flex items-baseline justify-between gap-3 py-3 first:pt-0">
      <dt className="min-w-0">
        <span className="font-semibold">{label}</span>
        {hint && <span className="mt-0.5 block text-xs leading-snug text-muted">{hint}</span>}
      </dt>
      <dd className="shrink-0 font-mono text-lg font-semibold tabular-nums">{children}</dd>
    </div>
  );
}

// Chart geometry (viewBox units; the SVG scales to the panel width, text stays near 1:1 in a 22rem column).
const W = 320;
const H = 168;
const BASE = 138;
const TOP = 26;
const BAR = 26;

/** A bar with 4px rounded top corners, anchored flat on the baseline. */
function barPath(x: number, height: number): string {
  const r = Math.min(4, height / 2, BAR / 2);
  const y = BASE - height;
  return `M${x},${BASE} V${y + r} Q${x},${y} ${x + r},${y} H${x + BAR - r} Q${x + BAR},${y} ${x + BAR},${y + r} V${BASE} Z`;
}

/**
 * Cash earned per month, last 6 months (oldest first), as solid single-hue bars: volt on dark, grape
 * on cream (both ≥ 3:1 against the panel). The newest month is labelled; hovering a month shows its
 * value. Screen readers get the same numbers as a table.
 */
function EarningsChart({ months }: { months: MonthlyEarnings[] }) {
  const t = usePrefs().t.earnings;
  const titleId = useId();
  const [hover, setHover] = useState<number | null>(null);
  const max = Math.max(...months.map((m) => m.earned_paisa), 1);
  const slot = W / Math.max(months.length, 1);
  const labelled = hover ?? months.length - 1;

  return (
    <figure aria-labelledby={titleId}>
      <figcaption id={titleId} className="text-sm font-semibold text-muted">
        {t.chartTitle}
      </figcaption>
      <svg viewBox={`0 0 ${W} ${H}`} className="mt-2 block h-auto w-full overflow-visible" aria-hidden onMouseLeave={() => setHover(null)}>
        <line x1={0} x2={W} y1={BASE + 1} y2={BASE + 1} className="stroke-line" strokeWidth={2} />
        {months.map((m, i) => {
          const x = i * slot + (slot - BAR) / 2;
          const height = m.earned_paisa > 0 ? Math.max(4, ((BASE - TOP) * m.earned_paisa) / max) : 0;
          const active = labelled === i;
          return (
            <g key={m.month} onMouseEnter={() => setHover(i)}>
              {/* Hit target: the whole column, taller and wider than the bar. */}
              <rect x={i * slot} y={0} width={slot} height={H} className="fill-transparent" />
              {height > 0 ? (
                <path
                  d={barPath(x, height)}
                  className={cn(
                    "fill-volt transition-opacity duration-150 light:fill-grape",
                    hover !== null && !active && "opacity-50",
                  )}
                />
              ) : (
                <rect x={x} y={BASE - 2} width={BAR} height={2} rx={1} className="fill-muted opacity-60" />
              )}
              {active && (
                <text
                  x={x + BAR / 2}
                  y={BASE - height - 8}
                  textAnchor="middle"
                  className="fill-fg font-mono text-[12px] font-semibold"
                >
                  {formatPkrCompact(m.earned_paisa)}
                </text>
              )}
              <text
                x={x + BAR / 2}
                y={BASE + 20}
                textAnchor="middle"
                className={cn("text-[11px]", active ? "fill-fg font-semibold" : "fill-muted")}
              >
                {formatMonth(m.month)}
              </text>
            </g>
          );
        })}
      </svg>
      <table className="sr-only">
        <caption>{t.chartLabel}</caption>
        <thead>
          <tr>
            <th scope="col">{t.month}</th>
            <th scope="col">{t.amount}</th>
          </tr>
        </thead>
        <tbody>
          {months.map((m) => (
            <tr key={m.month}>
              <th scope="row">{formatMonth(m.month, true)}</th>
              <td>{formatPkr(m.earned_paisa)}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </figure>
  );
}

/**
 * The creator dashboard's earnings (SPEC §12): cash earned from completed deals, cash on the way
 * (approved or marked paid, not confirmed), completed deals with barter counted (not valued), and
 * the last 6 months as bars. Money is integer paisa from `GET /me/earnings`.
 */
export function EarningsPanel({ className }: { className?: string }) {
  const { t: all } = usePrefs();
  const t = all.earnings;
  const earnings = useEarnings();
  const data = earnings.data;

  return (
    <Panel title={t.title} className={className}>
      {earnings.isPending ? (
        <div className="space-y-3" aria-hidden>
          <div className="h-24 rounded-2xl bg-surface-2 motion-safe:animate-pulse" />
          <div className="h-36 rounded-2xl bg-surface-2 motion-safe:animate-pulse" />
        </div>
      ) : earnings.isError || !data ? (
        <Alert
          title={t.error}
          action={
            <button type="button" onClick={() => earnings.refetch()} className={buttonClasses("outline", "sm")}>
              <RefreshCw className="size-4" aria-hidden /> {all.common.retry}
            </button>
          }
        />
      ) : data.completed_deals === 0 && data.pending_paisa === 0 ? (
        <EmptyState icon={<Banknote />} title={all.dashboard.earningsEmptyTitle} body={all.dashboard.earningsEmptyBody} />
      ) : (
        <>
          <dl className="divide-y-[length:var(--box-border)] divide-line">
            <Row label={t.earned}>{formatPkr(data.earned_paisa)}</Row>
            <Row label={t.pending} hint={t.pendingHint}>
              {formatPkr(data.pending_paisa)}
            </Row>
            <Row
              label={t.completed}
              hint={
                data.barter_completed > 0
                  ? fmtNode(t.barter, { n: <span className="font-mono">{formatCount(data.barter_completed)}</span> })
                  : undefined
              }
            >
              {formatCount(data.completed_deals)}
            </Row>
          </dl>
          <div className="mt-4 border-t-[length:var(--box-border)] border-line pt-4">
            {data.by_month.some((m) => m.earned_paisa > 0) ? (
              <EarningsChart months={data.by_month} />
            ) : (
              <p className="text-sm text-muted">{t.chartEmpty}</p>
            )}
          </div>
        </>
      )}
    </Panel>
  );
}
