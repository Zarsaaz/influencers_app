"use client";

import { RefreshCw } from "lucide-react";
import type { ReactNode } from "react";
import { Panel } from "@/components/app/page-parts";
import { usePrefs } from "@/components/providers";
import { Alert } from "@/components/ui/alert";
import { buttonClasses } from "@/components/ui/button";
import { useOptions } from "@/features/creator/api";
import type { DealPage, DealSide } from "@/lib/api/types";
import { cn } from "@/lib/cn";
import { useDeals } from "./api";
import { DealCard, DealSkeleton, SeeAllLink } from "./deal-list";
import { PREVIEW_LIMIT, type DealGroup } from "./groups";

/**
 * A dashboard panel with the newest few deals of one group (offers waiting with their countdowns,
 * or active deals), "See all" into the full list, and the dashboard's own empty state. A creator's
 * open offers carry inline Accept / Decline.
 */
export function DealsPreview({
  side,
  group,
  title,
  empty,
  initial,
  limit = PREVIEW_LIMIT,
  className,
}: {
  side: DealSide;
  group: DealGroup;
  title: string;
  empty: ReactNode;
  /** The server-rendered first page for exactly this group and `limit`. */
  initial?: DealPage | null;
  limit?: number;
  className?: string;
}) {
  const { t: all } = usePrefs();
  const deals = useDeals(group, 1, limit, initial);
  const options = useOptions(null);
  const listHref = `${side === "brand" ? "/brand/deals" : "/creator/offers"}?tab=${group}`;
  const data = deals.data;

  return (
    // A container: on wide dashboards (the panel ≥ 64rem) the cards sit two to a row.
    <Panel className={cn("@container", className)}>
      <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-1">
        <h2 className="font-display text-lg font-bold tracking-tight">
          {title}
          {data && data.total > 0 && <span className="ml-2 font-mono text-base font-semibold text-muted">{data.total}</span>}
        </h2>
        {data && data.total > 0 && <SeeAllLink href={listHref} />}
      </div>
      <div className="mt-4">
        {deals.isPending ? (
          <DealSkeleton rows={2} />
        ) : deals.isError || !data ? (
          <Alert
            title={all.dealList.error}
            action={
              <button type="button" onClick={() => deals.refetch()} className={buttonClasses("outline", "sm")}>
                <RefreshCw className="size-4" aria-hidden /> {all.common.retry}
              </button>
            }
          />
        ) : data.items.length === 0 ? (
          empty
        ) : (
          <ul className="grid grid-cols-1 gap-3 @5xl:grid-cols-2">
            {data.items.map((deal) => (
              <DealCard key={deal.id} deal={deal} options={options.data} />
            ))}
          </ul>
        )}
      </div>
    </Panel>
  );
}
