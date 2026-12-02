"use client";

import { ArrowRight, ArrowUpRight, Handshake, Inbox, RefreshCw } from "lucide-react";
import Link from "next/link";
import type { ReactNode } from "react";
import { displayName, useMe } from "@/components/app/me-context";
import { EmptyState, PageHeader, Panel } from "@/components/app/page-parts";
import { useCopy } from "@/components/providers";
import { Alert } from "@/components/ui/alert";
import { buttonClasses } from "@/components/ui/button";
import { activeCreatorPass, creatorPassProduct, CreatorPassUpsell } from "@/features/campaigns/creator-pass";
import { DealsPreview } from "@/features/deals/dashboard-deals";
import { fmt } from "@/i18n/format";
import type { DealPage, Options } from "@/lib/api/types";
import { formatCount, formatPercent } from "@/lib/numbers";
import { useCreatorStats, useOptions } from "./api";
import { EarningsPanel } from "./earnings-panel";
import { VerifyEmailNote } from "./email-panel";
import { useLastSynced } from "./instagram-card";
import { RealnessCard } from "./realness-card";
import { RefreshButton } from "./refresh-button";
import { StatsTrend } from "./stats-trend";

/**
 * /creator (SPEC §12): Real-ness, the stats trend, the offers inbox (Accept / Decline inline), active
 * deals and earnings (C6), and the Creator Pass entry while the creator has none (C7). On phones the
 * order is Real-ness, stats, offers, deals, earnings, Creator Pass.
 */
export function CreatorDashboard({
  initialOffers,
  initialActive,
  initialOptions,
}: {
  initialOffers: DealPage | null;
  initialActive: DealPage | null;
  initialOptions: Options | null;
}) {
  const me = useMe();
  const all = useCopy();
  const t = all.dashboard;
  const stats = useCreatorStats();
  const options = useOptions(initialOptions);
  const hasPass = Boolean(activeCreatorPass(me));
  const synced = useLastSynced(me.instagram);
  const username = me.instagram?.username;

  return (
    <>
      <PageHeader
        title={fmt(t.title, { name: displayName(me) })}
        sub={t.sub}
        actions={
          username && (
            <Link href={`/c/${username}`} className={buttonClasses("outline", "sm")}>
              {t.mediaKit} <ArrowUpRight className="size-4" aria-hidden />
            </Link>
          )
        }
      />

      <VerifyEmailNote />

      <div className="flex flex-col gap-6 xl:grid xl:grid-cols-[minmax(0,1fr)_22rem] xl:items-start">
        <div className="contents xl:flex xl:flex-col xl:gap-6">
          <Panel className="@container order-2 xl:order-none">
            <div className="mb-5 flex flex-col gap-4 @lg:flex-row @lg:items-start @lg:justify-between">
              <div>
                <h2 className="font-display text-lg font-bold tracking-tight">{t.statsTitle}</h2>
                <p className="mt-1 min-h-5 text-sm text-muted">{synced}</p>
              </div>
              <RefreshButton align="end" />
            </div>

            <CurrentStats />

            <div className="mt-6 border-t-[length:var(--box-border)] border-line pt-6">
              <h3 className="mb-4 text-sm font-semibold text-muted">{t.trendTitle}</h3>
              {stats.isPending ? (
                <div className="h-56 rounded-2xl bg-surface-2 motion-safe:animate-pulse" aria-hidden />
              ) : stats.isError ? (
                <Alert
                  tone="error"
                  title={t.statsError}
                  action={
                    <button type="button" onClick={() => stats.refetch()} className={buttonClasses("outline", "sm")}>
                      <RefreshCw className="size-4" aria-hidden /> {all.common.retry}
                    </button>
                  }
                />
              ) : (
                <StatsTrend snapshots={stats.data.snapshots} />
              )}
            </div>
          </Panel>

          <DealsPreview
            side="creator"
            group="offers"
            initial={initialOffers}
            title={t.offersTitle}
            className="order-3 xl:order-none"
            empty={
              <EmptyState
                icon={<Inbox />}
                title={t.offersEmptyTitle}
                body={t.offersEmptyBody}
                action={
                  <Link href="/creator/profile" className={buttonClasses("volt", "sm")}>
                    {t.offersEmptyCta} <ArrowRight className="size-4" strokeWidth={2.5} aria-hidden />
                  </Link>
                }
              />
            }
          />

          <DealsPreview
            side="creator"
            group="active"
            initial={initialActive}
            title={t.dealsTitle}
            className="order-4 xl:order-none"
            empty={<EmptyState icon={<Handshake />} title={t.dealsEmptyTitle} body={t.dealsEmptyBody} />}
          />
        </div>

        <div className="contents xl:flex xl:flex-col xl:gap-6">
          <RealnessCard
            className="order-1 xl:order-none"
            score={me.creator_profile?.realness ?? null}
            breakdown={stats.data?.realness_breakdown ?? null}
            loading={stats.isPending}
          />
          <EarningsPanel className="order-5 xl:order-none" />
          {!hasPass && (
            <CreatorPassUpsell variant="card" product={creatorPassProduct(options.data)} className="order-6 xl:order-none" />
          )}
        </div>
      </div>
    </>
  );
}

/** Followers, engagement and posts right now (from /me), above the 90-day trend. */
function CurrentStats() {
  const me = useMe();
  const t = useCopy().dashboard;
  const ig = me.instagram;
  const er = me.creator_profile?.engagement_rate;

  return (
    <dl className="@container grid grid-cols-3 divide-x-2 divide-surface rounded-2xl bg-surface-2">
      <Stat label={t.followers}>{ig ? formatCount(ig.followers_count) : "-"}</Stat>
      <Stat label={t.engagement}>{er === null || er === undefined ? "-" : formatPercent(er)}</Stat>
      <Stat label={t.posts}>{ig ? formatCount(ig.media_count) : "-"}</Stat>
    </dl>
  );
}

function Stat({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="flex min-w-0 flex-col-reverse justify-end gap-1 px-3 py-3.5 @lg:px-5">
      <dt className="text-xs font-medium leading-tight text-muted @lg:text-sm">{label}</dt>
      <dd className="truncate font-mono text-lg font-semibold tracking-tight @sm:text-xl @lg:text-2xl">{children}</dd>
    </div>
  );
}
