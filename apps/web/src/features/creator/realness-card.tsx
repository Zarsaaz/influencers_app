"use client";

import { CircleCheck, CircleMinus, Gauge, Hourglass, TriangleAlert } from "lucide-react";
import type { ReactNode } from "react";
import { useCopy } from "@/components/providers";
import { Sticker } from "@/components/ui/sticker";
import { fmt } from "@/i18n/format";
import type { RealnessBreakdown, RealnessFactor, RealnessReason } from "@/lib/api/types";
import { cn } from "@/lib/cn";
import { factorLabel, reasonText } from "./labels";

/** A factor that can only take points away (follow ratio): it has no positive maximum. */
function isPenalty(f: RealnessFactor) {
  return f.max <= 0 || f.points < 0;
}

function clampPct(value: number, max: number) {
  if (max <= 0) return 0;
  return Math.max(0, Math.min(100, (value / max) * 100));
}

/**
 * Real-ness (SPEC §5): the score out of 100, always labelled "estimate", with the factor breakdown
 * and the reasons behind it. Used on the creator dashboard and the public media kit.
 */
export function RealnessCard({
  score,
  breakdown,
  audience = "own",
  loading = false,
  footer,
  className,
}: {
  score: number | null | undefined;
  breakdown: RealnessBreakdown | null | undefined;
  audience?: "own" | "public";
  /** The breakdown is still on its way (the score itself comes with `/me`). */
  loading?: boolean;
  footer?: ReactNode;
  className?: string;
}) {
  const t = useCopy().realness;
  const value = score ?? breakdown?.score ?? null;
  const factors = breakdown?.factors ?? [];
  const reasons = breakdown?.reasons ?? [];

  return (
    <section className={cn("box @container rounded-3xl p-5 md:p-6", className)} aria-labelledby="realness-title">
      <div className="flex items-start justify-between gap-3">
        <h2 id="realness-title" className="flex items-center gap-2 font-display text-lg font-bold tracking-tight">
          <Gauge className="size-5 text-accent-text" aria-hidden /> {t.title}
        </h2>
        <Sticker color="lilac" rotate={3}>
          {t.estimate}
        </Sticker>
      </div>

      {value === null ? (
        <div className="mt-5 flex gap-3 rounded-2xl border-2 border-dashed border-line p-4">
          <Hourglass className="mt-0.5 size-5 shrink-0 text-accent-text" aria-hidden />
          <div>
            <p className="font-semibold">{audience === "own" ? t.pendingTitle : t.publicPending}</p>
            {audience === "own" && <p className="mt-1 text-sm leading-relaxed text-muted">{t.pendingBody}</p>}
          </div>
        </div>
      ) : (
        // Wide containers (single-column dashboard, tablet): score on the left, breakdown on the right.
        <div className="@xl:grid @xl:grid-cols-[minmax(0,1fr)_minmax(0,1.25fr)] @xl:gap-10">
          <div>
            <p className="mt-4 flex items-baseline gap-2">
              <span className="sr-only">{fmt(t.scoreLabel, { score: value })}</span>
              <span aria-hidden className="font-mono text-6xl font-semibold leading-none tracking-tight @xs:text-7xl">
                {value}
              </span>
              <span aria-hidden className="font-mono text-lg text-muted">
                /100
              </span>
            </p>
            <div aria-hidden className="mt-4 h-3 overflow-hidden rounded-full border-2 border-ink bg-surface-2">
              <div className="h-full rounded-full bg-accent-text" style={{ width: `${clampPct(value, 100)}%` }} />
            </div>
            <p className="mt-4 text-sm leading-relaxed text-muted">{audience === "own" ? t.intro : t.introPublic}</p>
          </div>

          <div>
            {loading && factors.length === 0 && (
              <div className="mt-6 space-y-4 motion-safe:animate-pulse @xl:mt-5" aria-hidden>
                {[0, 1, 2, 3].map((i) => (
                  <div key={i} className="space-y-2">
                    <div className="h-3 w-2/5 rounded-full bg-surface-2" />
                    <div className="h-2 rounded-full bg-surface-2" />
                  </div>
                ))}
              </div>
            )}
            {factors.length > 0 && (
              <div className="mt-6 @xl:mt-5">
                <h3 className="text-sm font-semibold">{t.factorsTitle}</h3>
                <ul className="mt-3 space-y-3.5">
                  {factors.map((f) => (
                    <FactorRow key={f.key} factor={f} />
                  ))}
                </ul>
              </div>
            )}

            {reasons.length > 0 && (
              <div className="mt-6">
                <h3 className="text-sm font-semibold">{t.reasonsTitle}</h3>
                <ul className="mt-3 space-y-2.5 text-sm leading-relaxed">
                  {reasons.map((r, i) => (
                    <li key={`${r.key}-${i}`} className="flex gap-2.5">
                      <ToneIcon tone={r.tone} />
                      <span>{reasonText(r, t)}</span>
                    </li>
                  ))}
                </ul>
              </div>
            )}
          </div>
        </div>
      )}

      {footer && <div className="mt-6">{footer}</div>}
    </section>
  );
}

function FactorRow({ factor }: { factor: RealnessFactor }) {
  const t = useCopy().realness;
  const label = factorLabel(factor, t);

  if (isPenalty(factor)) {
    const hit = factor.points < 0;
    return (
      <li className="flex items-baseline justify-between gap-3 text-sm">
        <span className="min-w-0">{label}</span>
        {hit ? (
          <span className="shrink-0 font-semibold text-danger">
            <span className="font-mono tabular-nums">{`−${Math.abs(factor.points)}`}</span> {t.penalty}
          </span>
        ) : (
          <span className="shrink-0 text-muted">{t.noPenalty}</span>
        )}
      </li>
    );
  }

  return (
    <li className="text-sm">
      <div className="flex items-baseline justify-between gap-3">
        <span className="min-w-0">{label}</span>
        <span className="shrink-0 font-mono text-xs tabular-nums text-muted">
          <span aria-hidden>
            {factor.points}/{factor.max}
          </span>
          <span className="sr-only">{fmt(t.points, { points: factor.points, max: factor.max })}</span>
        </span>
      </div>
      <div aria-hidden className="mt-1.5 h-2 overflow-hidden rounded-full bg-surface-2">
        <div className="h-full rounded-full bg-accent-text" style={{ width: `${clampPct(factor.points, factor.max)}%` }} />
      </div>
    </li>
  );
}

/** Helps, neutral or hurts: shape and colour together, so it never relies on colour alone. */
export function ToneIcon({ tone }: { tone: RealnessReason["tone"] }) {
  const cls = "mt-0.5 size-[18px] shrink-0";
  if (tone === "positive") return <CircleCheck className={cn(cls, "text-accent-text")} aria-hidden />;
  if (tone === "negative") return <TriangleAlert className={cn(cls, "text-danger")} aria-hidden />;
  return <CircleMinus className={cn(cls, "text-muted")} aria-hidden />;
}
