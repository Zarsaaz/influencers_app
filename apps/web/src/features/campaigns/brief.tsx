"use client";

import { Panel } from "@/components/app/page-parts";
import { usePrefs } from "@/components/providers";
import { keyLabel } from "@/features/creator/labels";
import type { Campaign, Options } from "@/lib/api/types";
import { cn } from "@/lib/cn";

/**
 * The campaign's description, deliverables with their notes and the product (barter or paid + product).
 * Stacked in a side column; in a wide main column the description and the work sit side by side.
 */
export function Brief({
  campaign,
  options,
  className,
}: {
  campaign: Campaign;
  options: Options | undefined;
  className?: string;
}) {
  const { t: all, lang } = usePrefs();
  const t = all.campaign;
  return (
    <Panel title={t.briefTitle} className={cn("@container", className)}>
      {/* Wide panels put the description at a reading measure on the left and the work on the right. */}
      <div className="grid gap-6 @4xl:grid-cols-[minmax(0,1fr)_minmax(18rem,26rem)] @4xl:gap-10">
        <p className="max-w-[65ch] whitespace-pre-line leading-relaxed [overflow-wrap:anywhere]">{campaign.description}</p>
        <div className="flex min-w-0 flex-col gap-6">
          <section>
            <h3 className="text-sm font-semibold text-muted">{t.deliverablesTitle}</h3>
            <ul className="mt-2 divide-y divide-line rounded-2xl border-2 border-line">
              {campaign.deliverables.map((d, i) => (
                <li key={`${d.kind}-${i}`} className="flex flex-col gap-0.5 px-4 py-3">
                  <span className="font-semibold">
                    <span className="font-mono">{d.count}</span> × {keyLabel(d.kind, options?.deliverable_kinds, lang) ?? d.kind}
                  </span>
                  {d.notes && <span className="text-sm text-muted [overflow-wrap:anywhere]">{d.notes}</span>}
                </li>
              ))}
            </ul>
          </section>
          {campaign.product_details && (
            <section>
              <h3 className="text-sm font-semibold text-muted">{t.productTitle}</h3>
              <p className="mt-2 max-w-[65ch] whitespace-pre-line leading-relaxed [overflow-wrap:anywhere]">{campaign.product_details}</p>
            </section>
          )}
        </div>
      </div>
    </Panel>
  );
}
