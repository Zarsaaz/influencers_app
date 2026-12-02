"use client";

import { usePrefs } from "@/components/providers";
import { fmt } from "@/i18n/format";
import { fmtNode } from "@/i18n/format-node";
import type { ApplicationQuota, Product } from "@/lib/api/types";
import { cn } from "@/lib/cn";
import { formatDay } from "@/lib/numbers";
import { CreatorPassUpsell } from "./creator-pass";

/**
 * This month's campaign applications (SPEC §6: 5 on the free plan, 30 with a Creator Pass): used of
 * limit, a solid meter, when the count resets, and on the free plan the Creator Pass strip.
 */
export function QuotaBar({
  quota,
  hasPass,
  product,
  className,
}: {
  quota: ApplicationQuota;
  hasPass: boolean;
  product: Product | undefined;
  className?: string;
}) {
  const t = usePrefs().t.quota;
  const remaining = Math.max(0, quota.limit - quota.used);
  const full = remaining === 0;
  const pct = quota.limit > 0 ? Math.min(100, Math.round((quota.used / quota.limit) * 100)) : 100;
  const mono = (n: number | string) => <span className="font-mono">{n}</span>;

  return (
    <section aria-labelledby="quota-title" className={cn("box @container rounded-3xl p-4 md:p-5", className)}>
      <div className="flex flex-col gap-4 @3xl:flex-row @3xl:items-center @3xl:gap-8">
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-baseline justify-between gap-x-4 gap-y-1">
            <h2 id="quota-title" className="text-sm font-semibold">
              {t.title}
            </h2>
            <p className={cn("text-sm font-semibold", full ? "text-danger" : "text-muted")}>
              {full ? t.noneLeft : remaining === 1 ? t.oneLeft : fmtNode(t.left, { n: mono(remaining) })}
            </p>
          </div>
          <p className="mt-1 font-display text-3xl font-extrabold leading-none tracking-tight">
            <span className="font-mono">{quota.used}</span>
            <span className="font-mono text-xl text-muted"> / {quota.limit}</span>
          </p>
          <div
            role="meter"
            aria-label={t.title}
            aria-valuemin={0}
            aria-valuemax={quota.limit}
            aria-valuenow={Math.min(quota.used, quota.limit)}
            aria-valuetext={fmt(t.label, { used: quota.used, limit: quota.limit })}
            className="mt-3 h-3.5 overflow-hidden rounded-full border-2 border-line bg-surface-2"
          >
            <div
              className={cn("h-full rounded-full transition-[width] duration-500 ease-out", full ? "bg-pink" : "bg-volt")}
              style={{ width: `${pct}%` }}
            />
          </div>
          <p className="mt-2 text-sm text-muted">
            {fmtNode(t.resets, { date: mono(formatDay(quota.resets_on, true)) })}
            {hasPass && <> · {t.passOn}</>}
          </p>
        </div>
        {!hasPass && (
          <CreatorPassUpsell variant="strip" product={product} near={remaining === 1} full={full} className="@3xl:w-[24rem] @3xl:shrink-0" />
        )}
      </div>
    </section>
  );
}
