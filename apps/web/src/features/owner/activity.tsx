"use client";

import { useQueryClient } from "@tanstack/react-query";
import {
  ArrowUpRight,
  Banknote,
  Handshake,
  History,
  Send,
  ShieldCheck,
  UserPlus,
  type LucideIcon,
} from "lucide-react";
import Link from "next/link";
import { EmptyState } from "@/components/app/page-parts";
import { usePrefs } from "@/components/providers";
import { FilterTabs, pick, useUrlParams, When } from "@/features/admin/parts";
import { ownerKeys, useActivity } from "./api";
import { FilterRow, LoadFailed, LoadMore, RefreshButton, SectionHeader } from "./parts";
import type { PlatformActivityItem as ActivityItem } from "@/lib/api/types";

const KINDS = ["all", "signup", "offer", "deal", "payment", "audit"] as const;
type Kind = (typeof KINDS)[number];

const ICON: Record<string, LucideIcon> = {
  signup: UserPlus,
  offer: Send,
  deal: Handshake,
  payment: Banknote,
  audit: ShieldCheck,
};

/** /owner/activity?kind=: one feed over sign-ups, offers, deal steps, payments and admin actions. */
export function OwnerActivity() {
  const { t: all } = usePrefs();
  const t = all.owner.activity;
  const url = useUrlParams();
  const kind = pick<Kind>(url.get("kind"), KINDS, "all");
  const query = useActivity(kind);
  const queryClient = useQueryClient();
  const items = query.data?.pages.flatMap((p) => p.items) ?? [];

  return (
    <>
      <SectionHeader
        title={t.title}
        sub={t.sub}
        actions={
          <RefreshButton
            busy={query.isFetching && !query.isFetchingNextPage}
            onClick={() => queryClient.resetQueries({ queryKey: ownerKeys.activity(kind) })}
          />
        }
      />
      <FilterRow>
        <FilterTabs
          label={t.kind}
          value={kind}
          options={KINDS.map((k) => ({ value: k, label: t.kinds[k] ?? k }))}
          onChange={(k) => url.set({ kind: k === "all" ? null : k })}
        />
      </FilterRow>
      <section className="box rounded-3xl p-5 md:p-6">
        {query.isPending ? (
          <SectionSkeletonRows />
        ) : query.isError && !items.length ? (
          <LoadFailed onRetry={() => query.refetch()} />
        ) : items.length === 0 ? (
          <EmptyState icon={<History />} title={t.none} body={t.noneBody} />
        ) : (
          <>
            <ol className="divide-y divide-line">
              {items.map((item, i) => (
                <ActivityRow key={`${item.at}-${item.kind}-${i}`} item={item} />
              ))}
            </ol>
            <LoadMore
              hasMore={Boolean(query.hasNextPage)}
              loading={query.isFetchingNextPage}
              onMore={() => query.fetchNextPage()}
            />
          </>
        )}
      </section>
    </>
  );
}

function SectionSkeletonRows() {
  return (
    <ul className="divide-y divide-line" aria-hidden>
      {Array.from({ length: 6 }, (_, i) => (
        <li key={i} className="flex items-center gap-4 py-3.5 motion-safe:animate-pulse">
          <span className="size-9 shrink-0 rounded-full bg-surface-2" />
          <span className="h-3.5 flex-1 rounded-full bg-surface-2" />
          <span className="h-3 w-24 rounded-full bg-surface-2" />
        </li>
      ))}
    </ul>
  );
}

/** One event: kind icon, the API's one-line summary (English), a link when there's a public page, and when. */
function ActivityRow({ item }: { item: ActivityItem }) {
  const t = usePrefs().t.owner.activity;
  const Icon = ICON[item.kind] ?? History;
  const link = item.link && item.link.startsWith("/") && !item.link.startsWith("//") ? item.link : null;

  return (
    <li className="flex items-start gap-3 py-3">
      <span className="mt-0.5 grid size-9 shrink-0 place-items-center rounded-full bg-surface-2 text-fg" aria-hidden>
        <Icon className="size-4" />
      </span>
      <div className="min-w-0 flex-1">
        <p className="text-sm leading-relaxed [overflow-wrap:anywhere]">{item.summary}</p>
        <p className="mt-0.5 flex flex-wrap items-center gap-x-2 text-xs text-muted">
          <span>{t.kinds[item.kind] ?? item.kind}</span>
          {link && (
            <Link
              href={link}
              className="tap-target relative inline-flex min-h-6 items-center gap-0.5 font-semibold text-accent-text underline-offset-4 hover:underline"
            >
              {t.open} <ArrowUpRight className="size-3.5" aria-hidden />
            </Link>
          )}
        </p>
      </div>
      <span className="shrink-0 text-right text-xs text-muted">
        <When iso={item.at} />
      </span>
    </li>
  );
}
