"use client";

import { ChartLine } from "lucide-react";
import { useEffect, useId, useMemo, useRef, useState, type KeyboardEvent, type PointerEvent } from "react";
import { EmptyState } from "@/components/app/page-parts";
import { useCopy } from "@/components/providers";
import { fmt } from "@/i18n/format";
import { fmtNode } from "@/i18n/format-node";
import type { Snapshot } from "@/lib/api/types";
import { formatCompact, formatCount, formatDay, formatPercent, formatSigned } from "@/lib/numbers";

type Point = { day: number; date: string; value: number };

const HEIGHT = 150;
const M = { top: 12, right: 14, bottom: 26, left: 46 };

/** "2026-11-30" → whole days since the epoch (UTC), so gaps between snapshots stay to scale. */
function dayNumber(iso: string): number {
  const [y, m, d] = iso.slice(0, 10).split("-").map(Number);
  return Date.UTC(y ?? 1970, (m ?? 1) - 1, d ?? 1) / 86_400_000;
}

/** Three clean ticks around the data (a line chart needn't start at zero). */
function niceTicks(min: number, max: number, integer: boolean): number[] {
  if (min === max) {
    const pad = Math.max(Math.abs(min) * 0.05, integer ? 1 : 0.1);
    min -= pad;
    max += pad;
  }
  const raw = (max - min) / 2;
  const mag = 10 ** Math.floor(Math.log10(raw));
  const step = [1, 2, 2.5, 5, 10].map((s) => s * mag).find((s) => s >= raw) ?? 10 * mag;
  const lo = Math.floor(min / step) * step;
  const hi = Math.ceil(max / step) * step;
  const ticks: number[] = [];
  for (let v = lo; v <= hi + step / 2; v += step) ticks.push(Number(v.toFixed(6)));
  return ticks;
}

/** Width of the element, measured after mount (SSR renders at a sensible default). */
function useWidth<T extends HTMLElement>(fallback: number) {
  const ref = useRef<T>(null);
  const [width, setWidth] = useState(fallback);
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const ro = new ResizeObserver(([entry]) => {
      if (entry) setWidth(Math.max(200, Math.round(entry.contentRect.width)));
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  return [ref, width] as const;
}

/**
 * Followers and engagement over time from daily snapshots, as two small multiples (two measures,
 * two charts, never a dual axis). A shared crosshair follows the pointer or the arrow keys, and the
 * same numbers are available as a table.
 */
export function StatsTrend({
  snapshots,
  headingLevel = "h4",
}: {
  snapshots: Snapshot[];
  /** Level of each chart's title: one below the section heading it sits under. */
  headingLevel?: "h3" | "h4";
}) {
  const t = useCopy().dashboard;
  const sorted = useMemo(() => [...snapshots].sort((a, b) => a.taken_on.localeCompare(b.taken_on)), [snapshots]);
  const [active, setActive] = useState<string | null>(null);

  const followers = useMemo<Point[]>(
    () => sorted.map((s) => ({ day: dayNumber(s.taken_on), date: s.taken_on, value: s.followers_count })),
    [sorted],
  );
  const engagement = useMemo<Point[]>(
    () =>
      sorted
        .filter((s) => s.engagement_rate !== null && s.engagement_rate !== undefined)
        .map((s) => ({ day: dayNumber(s.taken_on), date: s.taken_on, value: Number(s.engagement_rate) })),
    [sorted],
  );

  if (sorted.length < 2) {
    return <EmptyState icon={<ChartLine />} title={t.chartEmptyTitle} body={t.chartEmptyBody} />;
  }

  const domain: [number, number] = [followers[0]?.day ?? 0, followers.at(-1)?.day ?? 0];

  return (
    <div>
      <div className="@container">
        <div className="grid gap-6 @2xl:grid-cols-2 @2xl:gap-8">
          <TrendChart
            heading={headingLevel}
            title={t.followers}
            points={followers}
            domain={domain}
            active={active}
            onActive={setActive}
            format={formatCount}
            axisFormat={formatCompact}
            integer
          />
          {engagement.length >= 2 && (
            <TrendChart
              heading={headingLevel}
              title={t.engagement}
              points={engagement}
              domain={domain}
              active={active}
              onActive={setActive}
              format={(v) => formatPercent(v)}
              axisFormat={(v) => formatPercent(v, 1)}
            />
          )}
        </div>
      </div>

      <details className="group mt-5 text-sm">
        <summary className="inline-flex min-h-11 cursor-pointer items-center gap-2 rounded-full font-semibold text-muted hover:text-fg">
          {t.showTable}
        </summary>
        <div className="mt-3 max-h-72 overflow-auto rounded-2xl border-2 border-line">
          <table className="w-full text-left">
            <caption className="sr-only">{`${t.statsTitle}, ${t.trendTitle}`}</caption>
            <thead className="sticky top-0 bg-surface-2">
              <tr>
                <th scope="col" className="px-4 py-2 font-semibold">
                  {t.date}
                </th>
                <th scope="col" className="px-4 py-2 text-right font-semibold">
                  {t.followers}
                </th>
                <th scope="col" className="px-4 py-2 text-right font-semibold">
                  {t.engagement}
                </th>
              </tr>
            </thead>
            <tbody className="divide-y divide-line">
              {[...sorted].reverse().map((s) => (
                <tr key={s.taken_on}>
                  <td className="px-4 py-2">{formatDay(s.taken_on, true)}</td>
                  <td className="px-4 py-2 text-right font-mono tabular-nums">{formatCount(s.followers_count)}</td>
                  <td className="px-4 py-2 text-right font-mono tabular-nums">
                    {s.engagement_rate === null || s.engagement_rate === undefined
                      ? "-"
                      : formatPercent(Number(s.engagement_rate))}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </details>
    </div>
  );
}

function TrendChart({
  heading: Heading,
  title,
  points,
  domain,
  active,
  onActive,
  format,
  axisFormat,
  integer = false,
}: {
  heading: "h3" | "h4";
  title: string;
  points: Point[];
  domain: [number, number];
  /** The hovered snapshot date, shared by both charts. */
  active: string | null;
  onActive: (date: string | null) => void;
  format: (v: number) => string;
  axisFormat: (v: number) => string;
  integer?: boolean;
}) {
  const t = useCopy().dashboard;
  const titleId = useId();
  const [ref, width] = useWidth<HTMLDivElement>(420);

  const values = points.map((p) => p.value);
  const ticks = niceTicks(Math.min(...values), Math.max(...values), integer);
  const yMin = ticks[0] ?? 0;
  const yMax = ticks.at(-1) ?? 1;
  const innerW = width - M.left - M.right;
  const innerH = HEIGHT - M.top - M.bottom;
  const span = Math.max(1, domain[1] - domain[0]);
  const x = (day: number) => M.left + ((day - domain[0]) / span) * innerW;
  const y = (v: number) => M.top + innerH - ((v - yMin) / (yMax - yMin || 1)) * innerH;

  const path = points.map((p, i) => `${i ? "L" : "M"}${x(p.day).toFixed(1)},${y(p.value).toFixed(1)}`).join(" ");
  const first = points[0];
  const last = points.at(-1);
  if (!first || !last) return null;
  const hovered = active ? (points.find((p) => p.date === active) ?? null) : null;
  const shown = hovered ?? last;
  const change = last.value - first.value;

  function nearest(clientX: number, rect: DOMRect): Point {
    const px = ((clientX - rect.left) / rect.width) * width;
    let best: Point = points[0] ?? shown;
    for (const p of points) if (Math.abs(x(p.day) - px) < Math.abs(x(best.day) - px)) best = p;
    return best;
  }

  function onPointer(e: PointerEvent<SVGSVGElement>) {
    onActive(nearest(e.clientX, e.currentTarget.getBoundingClientRect()).date);
  }

  function onKey(e: KeyboardEvent<HTMLDivElement>) {
    if (!["ArrowLeft", "ArrowRight", "Home", "End", "Escape"].includes(e.key)) return;
    e.preventDefault();
    if (e.key === "Escape") return onActive(null);
    const idx = hovered ? points.indexOf(hovered) : points.length - 1;
    const next =
      e.key === "Home" ? 0 : e.key === "End" ? points.length - 1 : idx + (e.key === "ArrowLeft" ? -1 : 1);
    const target = points[Math.max(0, Math.min(points.length - 1, next))];
    if (target) onActive(target.date);
  }

  return (
    <figure className="min-w-0">
      <figcaption>
        <Heading id={titleId} className="text-sm font-semibold">
          {title}
        </Heading>
        <p className="mt-1 font-mono text-3xl font-semibold leading-none tracking-tight">{format(shown.value)}</p>
        <p className="mt-2 text-sm text-muted" aria-live="polite">
          {hovered ? (
            formatDay(hovered.date, true)
          ) : (
            fmtNode(t.change, {
              change: <span className="font-mono tabular-nums text-fg">{formatSigned(change, format)}</span>,
              date: formatDay(first.date),
            })
          )}
        </p>
      </figcaption>

      <div
        ref={ref}
        role="group"
        tabIndex={0}
        aria-labelledby={titleId}
        aria-describedby={`${titleId}-desc`}
        onKeyDown={onKey}
        onBlur={() => onActive(null)}
        className="mt-3 rounded-xl"
      >
        <span id={`${titleId}-desc`} className="sr-only">
          {fmt(t.chartLabel, { metric: title, from: formatDay(first.date), to: formatDay(last.date) })}
        </span>
        <svg
          width={width}
          height={HEIGHT}
          viewBox={`0 0 ${width} ${HEIGHT}`}
          className="block max-w-full touch-pan-y select-none"
          onPointerMove={onPointer}
          onPointerDown={onPointer}
          onPointerLeave={() => onActive(null)}
          aria-hidden
        >
          {ticks.map((v) => (
            <g key={v}>
              {/* Recessive hairlines: --line is ink in light mode, so step down to the well colour there. */}
              <line
                x1={M.left}
                x2={width - M.right}
                y1={y(v)}
                y2={y(v)}
                strokeWidth={1}
                className="stroke-line light:stroke-surface-2"
              />
              <text
                x={M.left - 8}
                y={y(v)}
                textAnchor="end"
                dominantBaseline="middle"
                className="fill-muted font-mono text-[11px] tabular-nums"
              >
                {axisFormat(v)}
              </text>
            </g>
          ))}

          <text x={M.left} y={HEIGHT - 6} className="fill-muted font-mono text-[11px]">
            {formatDay(first.date)}
          </text>
          <text x={width - M.right} y={HEIGHT - 6} textAnchor="end" className="fill-muted font-mono text-[11px]">
            {formatDay(last.date)}
          </text>

          <path
            d={path}
            fill="none"
            stroke="var(--accent-text)"
            strokeWidth={2}
            strokeLinejoin="round"
            strokeLinecap="round"
          />

          {hovered && (
            <line
              x1={x(hovered.day)}
              x2={x(hovered.day)}
              y1={M.top}
              y2={M.top + innerH}
              stroke="var(--muted)"
              strokeWidth={1}
            />
          )}
          <circle
            cx={x(shown.day)}
            cy={y(shown.value)}
            r={5}
            fill="var(--accent-text)"
            stroke="var(--surface)"
            strokeWidth={2}
          />
        </svg>
      </div>
    </figure>
  );
}
