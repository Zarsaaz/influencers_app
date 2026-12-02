"use client";

import {
  useEffect,
  useId,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent,
  type PointerEvent,
  type ReactNode,
} from "react";
import { useCopy } from "@/components/providers";
import { fmt } from "@/i18n/format";
import { cn } from "@/lib/cn";
import { formatCompact, formatCount } from "@/lib/numbers";

/* ------------------------------------------------------------------ helpers */

/** Width of the element, measured after mount (null until then, so nothing is drawn at a guessed size). */
function useWidth<T extends HTMLElement>() {
  const ref = useRef<T>(null);
  const [width, setWidth] = useState<number | null>(null);
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const ro = new ResizeObserver(([entry]) => {
      if (entry) setWidth(Math.max(180, Math.round(entry.contentRect.width)));
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  return [ref, width] as const;
}

/** Zero-based ticks up to a clean maximum: 0 / 50 / 100, 0 / 2.5k / 5k. Counts get whole steps. */
function zeroTicks(max: number, integer = true): number[] {
  if (!(max > 0)) return [0, integer ? 1 : 0.5, integer ? 2 : 1];
  const raw = max / 2;
  const mag = 10 ** Math.floor(Math.log10(raw));
  let step = [1, 2, 2.5, 5, 10].map((s) => s * mag).find((s) => s >= raw) ?? 10 * mag;
  if (integer) step = Math.max(1, Math.ceil(step));
  const top = Math.ceil(max / step) * step;
  const ticks: number[] = [];
  for (let v = 0; v <= top + step / 2; v += step) ticks.push(Number(v.toFixed(6)));
  return ticks;
}

/** A bar with a 4px rounded data end (top) and a square base. */
function barPath(x: number, y: number, w: number, h: number, round: boolean): string {
  if (h <= 0 || w <= 0) return "";
  const r = round ? Math.min(4, w / 2, h) : 0;
  return `M${x},${y + h}V${y + r}${r ? `Q${x},${y} ${x + r},${y}` : ""}H${x + w - r}${r ? `Q${x + w},${y} ${x + w},${y + r}` : ""}V${y + h}Z`;
}

/* ------------------------------------------------------------------ time chart */

export type Series = {
  key: string;
  label: string;
  /** A chart token, e.g. "var(--chart-1)". Follows the series, never its rank. */
  color: string;
  /** One value per time key; `null` is a gap (lines break there, bars draw nothing). */
  values: (number | null)[];
};

const M = { top: 10, right: 12, bottom: 24, left: 48 };

/**
 * A time series as columns (several series stack) or 2px lines on one zero-based axis. The crosshair
 * follows the pointer or the arrow keys and reads out every series at that point; the same numbers
 * are in a table view. Two or more series get a legend (with each one's total or latest value).
 */
export function TimeChart({
  title,
  headingLevel: Heading = "h3",
  summary,
  x,
  series,
  kind,
  format = formatCount,
  axisFormat = formatCompact,
  xTick,
  xLong,
  legendValue = "total",
  integer = true,
  height = 180,
  className,
}: {
  title: string;
  /** "h2" when the chart is a section's only heading, "h3" under a section title. */
  headingLevel?: "h2" | "h3";
  /** One line under the title, usually the headline number for the range. */
  summary?: ReactNode;
  /** The time keys, oldest first (ISO dates or hours). */
  x: string[];
  series: Series[];
  kind: "bar" | "line";
  format?: (v: number) => string;
  axisFormat?: (v: number) => string;
  /** Short label for the first / middle / last tick. */
  xTick: (key: string) => string;
  /** Full label for the readout and the table. */
  xLong: (key: string) => string;
  /** What the legend shows beside each name: the range total, the latest value, or nothing (non-additive series). */
  legendValue?: "total" | "latest" | "none";
  integer?: boolean;
  height?: number;
  className?: string;
}) {
  const t = useCopy().owner.chart;
  const titleId = useId();
  const [ref, measured] = useWidth<HTMLDivElement>();
  const width = measured ?? 560;
  const [active, setActive] = useState<number | null>(null);
  const [tableOpen, setTableOpen] = useState(false);

  const n = x.length;
  const stacked = kind === "bar" && series.length > 1;
  const totals = useMemo(
    () => x.map((_, i) => series.reduce((sum, s) => sum + (s.values[i] ?? 0), 0)),
    [x, series],
  );
  const peak = stacked ? Math.max(0, ...totals) : Math.max(0, ...series.flatMap((s) => s.values.map((v) => v ?? 0)));
  const ticks = zeroTicks(peak, integer);
  const yMax = ticks.at(-1) ?? 1;
  const innerW = Math.max(1, width - M.left - M.right);
  const innerH = height - M.top - M.bottom;
  const band = innerW / Math.max(1, n);
  const y = (v: number) => M.top + innerH - (v / (yMax || 1)) * innerH;
  const cx = (i: number) => M.left + band * i + band / 2;
  const barW = band >= 6 ? Math.min(24, band * 0.7) : Math.max(1, band - 1);
  const gap = band >= 6 ? 2 : 0;

  const hasData = n > 0 && peak > 0;
  const shown = active ?? (n ? n - 1 : null);

  function indexAt(clientX: number, rect: DOMRect): number {
    const px = ((clientX - rect.left) / rect.width) * width;
    return Math.max(0, Math.min(n - 1, Math.floor((px - M.left) / band)));
  }
  function onPointer(e: PointerEvent<SVGSVGElement>) {
    if (n) setActive(indexAt(e.clientX, e.currentTarget.getBoundingClientRect()));
  }
  function onKey(e: KeyboardEvent<HTMLDivElement>) {
    if (!n || !["ArrowLeft", "ArrowRight", "Home", "End", "Escape"].includes(e.key)) return;
    e.preventDefault();
    if (e.key === "Escape") return setActive(null);
    const idx = active ?? n - 1;
    const next = e.key === "Home" ? 0 : e.key === "End" ? n - 1 : idx + (e.key === "ArrowLeft" ? -1 : 1);
    setActive(Math.max(0, Math.min(n - 1, next)));
  }

  const legendNumber = (s: Series): string | null => {
    if (legendValue === "none") return null;
    if (legendValue === "total") return format(s.values.reduce<number>((a, b) => a + (b ?? 0), 0));
    const last = s.values.at(-1);
    return last === null || last === undefined ? "-" : format(last);
  };
  const show = (v: number | null | undefined) => (v === null || v === undefined ? "-" : format(v));
  // The readout sits beside the crosshair, on the side with more room, so it never covers the point.
  const tipRight = active !== null && cx(active) > width / 2;
  const TIP = 160; // about the readout's width: keep it inside the chart on narrow screens
  const tipX =
    active === null
      ? 0
      : tipRight
        ? Math.max(TIP, cx(active) - band / 2 - 8)
        : Math.min(width - TIP, cx(active) + band / 2 + 8);
  const middle = Math.floor((n - 1) / 2);

  return (
    <figure className={cn("min-w-0", className)}>
      <figcaption className="flex flex-wrap items-start justify-between gap-x-4 gap-y-2">
        <div className="min-w-0">
          <Heading id={titleId} className="text-sm font-semibold">
            {title}
          </Heading>
          {summary && <div className="mt-1">{summary}</div>}
        </div>
        {series.length > 1 && (
          <ul className="flex flex-wrap gap-x-4 gap-y-1 text-xs text-muted" aria-label={t.legend}>
            {series.map((s) => (
              <li key={s.key} className="inline-flex items-center gap-1.5">
                {kind === "bar" ? (
                  <span className="size-2.5 shrink-0 rounded-[3px]" style={{ background: s.color }} aria-hidden />
                ) : (
                  <span className="h-0.5 w-3.5 shrink-0 rounded-full" style={{ background: s.color }} aria-hidden />
                )}
                <span>{s.label}</span>
                {legendNumber(s) !== null && <span className="font-mono tabular-nums text-fg">{legendNumber(s)}</span>}
              </li>
            ))}
          </ul>
        )}
      </figcaption>

      <div
        ref={ref}
        role="group"
        tabIndex={hasData ? 0 : -1}
        aria-labelledby={titleId}
        aria-describedby={`${titleId}-desc`}
        onKeyDown={onKey}
        onBlur={() => setActive(null)}
        className="relative mt-3 rounded-xl"
      >
        <span id={`${titleId}-desc`} className="sr-only">
          {n ? fmt(t.span, { from: xLong(x[0] ?? ""), to: xLong(x[n - 1] ?? "") }) : t.empty}
        </span>
        {measured === null ? (
          <div style={{ height }} aria-hidden />
        ) : (
          <svg
            width={width}
            height={height}
            viewBox={`0 0 ${width} ${height}`}
            className="block max-w-full touch-pan-y select-none"
            onPointerMove={onPointer}
            onPointerDown={onPointer}
            onPointerLeave={() => setActive(null)}
            aria-hidden
          >
            {ticks.map((v) => (
              <g key={v}>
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

            {n > 0 && (
              <>
                <text x={M.left} y={height - 6} className="fill-muted font-mono text-[11px]">
                  {xTick(x[0] ?? "")}
                </text>
                {n > 4 && width > 360 && (
                  <text x={cx(middle)} y={height - 6} textAnchor="middle" className="fill-muted font-mono text-[11px]">
                    {xTick(x[middle] ?? "")}
                  </text>
                )}
                {n > 1 && (
                  <text x={width - M.right} y={height - 6} textAnchor="end" className="fill-muted font-mono text-[11px]">
                    {xTick(x[n - 1] ?? "")}
                  </text>
                )}
              </>
            )}

            {active !== null && (
              <rect
                x={M.left + band * active}
                y={M.top}
                width={band}
                height={innerH}
                className="fill-surface-2"
              />
            )}

            {kind === "bar"
              ? x.map((key, i) => {
                  let base = 0;
                  const visible = series.filter((s) => (s.values[i] ?? 0) > 0);
                  const topKey = visible.at(-1)?.key;
                  return (
                    <g key={key}>
                      {series.map((s) => {
                        const v = s.values[i] ?? 0;
                        if (v <= 0) return null;
                        const y0 = y(base);
                        base += v;
                        const y1 = y(base);
                        const isTop = s.key === topKey;
                        // 2px surface gap between stacked segments (taken off the lower one's top).
                        const h = Math.max(1, y0 - y1 - (isTop ? 0 : gap));
                        return (
                          <path
                            key={s.key}
                            d={barPath(cx(i) - barW / 2, y0 - h, barW, h, isTop)}
                            fill={s.color}
                          />
                        );
                      })}
                    </g>
                  );
                })
              : series.map((s) => {
                  // A null breaks the line: the next point starts a new segment.
                  let pen = "M";
                  const d = s.values
                    .map((v, i) => {
                      if (v === null) {
                        pen = "M";
                        return "";
                      }
                      const seg = `${pen}${cx(i).toFixed(1)},${y(v).toFixed(1)}`;
                      pen = "L";
                      return seg;
                    })
                    .join(" ");
                  const dotAt = shown ?? s.values.length - 1;
                  const dotValue = s.values[dotAt];
                  return (
                    <g key={s.key}>
                      <path d={d} fill="none" stroke={s.color} strokeWidth={2} strokeLinejoin="round" strokeLinecap="round" />
                      {dotAt >= 0 && dotValue !== null && dotValue !== undefined && (
                        <circle
                          cx={cx(dotAt)}
                          cy={y(dotValue)}
                          r={4}
                          fill={s.color}
                          stroke="var(--surface)"
                          strokeWidth={2}
                        />
                      )}
                    </g>
                  );
                })}
          </svg>
        )}

        {!hasData && (
          <p className="pointer-events-none absolute inset-x-0 top-1/2 -translate-y-1/2 text-center text-sm text-muted">
            {t.empty}
          </p>
        )}

        {active !== null && hasData && (
          <div
            className={cn(
              "pointer-events-none absolute top-0 z-10 min-w-36 rounded-xl border-2 border-line bg-surface px-3 py-2 text-xs shadow-[3px_3px_0_0_var(--pop-shadow)]",
              tipRight && "-translate-x-full",
            )}
            style={{ left: tipX }}
            aria-live="polite"
          >
            <p className="whitespace-nowrap font-mono text-muted">{xLong(x[active] ?? "")}</p>
            <ul className="mt-1 space-y-0.5">
              {series.map((s) => (
                <li key={s.key} className="flex items-center gap-2">
                  <span className="h-0.5 w-3 shrink-0 rounded-full" style={{ background: s.color }} aria-hidden />
                  <span className="font-mono text-sm font-semibold tabular-nums">{show(s.values[active])}</span>
                  <span className="truncate text-muted">{s.label}</span>
                </li>
              ))}
            </ul>
          </div>
        )}
      </div>

      {n > 0 && (
        <details className="mt-2 text-sm" onToggle={(e) => setTableOpen(e.currentTarget.open)}>
          <summary className="tap-target relative inline-flex min-h-10 cursor-pointer items-center rounded-full text-xs font-semibold text-muted hover:text-fg">
            {t.showTable}
          </summary>
          {tableOpen && (
            <div className="mt-2 max-h-72 overflow-auto rounded-2xl border-2 border-line">
              <table className="w-full text-left text-sm">
                <caption className="sr-only">{title}</caption>
                <thead className="sticky top-0 bg-surface-2">
                  <tr>
                    <th scope="col" className="px-3 py-2 font-semibold">
                      {t.when}
                    </th>
                    {series.map((s) => (
                      <th key={s.key} scope="col" className="px-3 py-2 text-right font-semibold">
                        {s.label}
                      </th>
                    ))}
                  </tr>
                </thead>
                <tbody className="divide-y divide-line">
                  {[...x.keys()].reverse().map((i) => (
                    <tr key={x[i]}>
                      <td className="whitespace-nowrap px-3 py-1.5 font-mono text-xs">{xLong(x[i] ?? "")}</td>
                      {series.map((s) => (
                        <td key={s.key} className="px-3 py-1.5 text-right font-mono tabular-nums">
                          {show(s.values[i])}
                        </td>
                      ))}
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </details>
      )}
    </figure>
  );
}

/* ------------------------------------------------------------------ sparkline */

/**
 * A tiny trend under a headline number (decorative: the number and its label carry the meaning, so
 * it is hidden from screen readers). Columns for counts per day, a line for levels.
 */
export function Sparkline({
  values,
  color = "var(--chart-1)",
  kind = "line",
  className,
}: {
  values: number[];
  color?: string;
  kind?: "line" | "bar";
  className?: string;
}) {
  const W = 120;
  const H = 28;
  if (values.length < 2) return <span className={cn("block h-7", className)} aria-hidden />;
  const max = Math.max(...values, 0);
  const min = kind === "bar" ? 0 : Math.min(...values, 0);
  const span = max - min || 1;
  const yy = (v: number) => H - 2 - ((v - min) / span) * (H - 4);
  if (kind === "bar") {
    const band = W / values.length;
    const w = Math.max(1, band * 0.55);
    return (
      <svg viewBox={`0 0 ${W} ${H}`} preserveAspectRatio="none" className={cn("block h-7 w-full", className)} aria-hidden>
        {/* Baseline, so empty days read as zero rather than missing. */}
        <line x1={0} x2={W} y1={H - 0.5} y2={H - 0.5} stroke="var(--line)" strokeWidth={1} vectorEffect="non-scaling-stroke" />
        {values.map((v, i) => {
          const top = yy(v);
          return v > 0 ? <rect key={i} x={i * band + (band - w) / 2} y={top} width={w} height={H - top} fill={color} /> : null;
        })}
      </svg>
    );
  }
  const step = W / (values.length - 1);
  const d = values.map((v, i) => `${i ? "L" : "M"}${(i * step).toFixed(1)},${yy(v).toFixed(1)}`).join(" ");
  return (
    <svg viewBox={`0 0 ${W} ${H}`} preserveAspectRatio="none" className={cn("block h-7 w-full", className)} aria-hidden>
      <path d={d} fill="none" stroke={color} strokeWidth={2} vectorEffect="non-scaling-stroke" strokeLinejoin="round" strokeLinecap="round" />
    </svg>
  );
}

/* ------------------------------------------------------------------ bar list */

export type BarItem = { key: string; label: ReactNode; value: number; display?: string; note?: ReactNode };

/**
 * Ranked horizontal bars on a shared scale (one series, one colour), value at the end in mono.
 * For top pages, top endpoints, revenue by product and similar breakdowns.
 */
export function BarList({
  items,
  format = formatCount,
  empty,
  labelWidth = "minmax(0,12rem)",
  color = "var(--chart-1)",
}: {
  items: BarItem[];
  format?: (v: number) => string;
  empty?: ReactNode;
  labelWidth?: string;
  color?: string;
}) {
  if (!items.length) return <>{empty}</>;
  const max = Math.max(1, ...items.map((i) => i.value));
  return (
    <ul className="@container space-y-1">
      {items.map((item) => (
        <li
          key={item.key}
          className="grid min-h-9 grid-cols-[minmax(0,1fr)_auto] items-center gap-x-3 gap-y-1 @md:[grid-template-columns:var(--bl-label)_minmax(0,1fr)_auto]"
          style={{ ["--bl-label" as string]: labelWidth }}
        >
          <span className="min-w-0 truncate text-sm">{item.label}</span>
          <span className="order-3 col-span-2 block h-2 overflow-hidden rounded-full bg-surface-2 @md:order-none @md:col-span-1" aria-hidden>
            <span
              className="block h-full rounded-full"
              style={{ width: item.value > 0 ? `${Math.max(1.5, (item.value / max) * 100)}%` : 0, background: color }}
            />
          </span>
          <span className="text-right font-mono text-sm font-semibold tabular-nums">
            {item.display ?? format(item.value)}
            {item.note && <span className="ml-2 text-xs font-normal text-muted">{item.note}</span>}
          </span>
        </li>
      ))}
    </ul>
  );
}
