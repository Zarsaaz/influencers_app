"use client";

import { Gavel, Handshake, X } from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useCallback } from "react";
import { EmptyState, PageHeader } from "@/components/app/page-parts";
import { usePrefs } from "@/components/providers";
import { DealStatusChip, PayAmount } from "@/features/deals/labels";
import { fmt } from "@/i18n/format";
import type { AdminDeal, AdminDealQuery, DealStatus } from "@/lib/api/types";
import { cn } from "@/lib/cn";
import { formatDay } from "@/lib/numbers";
import { useAdminDeals, useAdminStats, useAdminUser } from "./api";
import {
  AdminTable,
  FilterSelect,
  PagedBody,
  SearchBox,
  ShortId,
  UserCell,
  When,
  isUuid,
  pageOf,
  pick,
  td,
  th,
  useUrlParams,
} from "./parts";

export const DEAL_STATUSES: DealStatus[] = [
  "offered",
  "accepted",
  "submitted",
  "approved",
  "paid",
  "completed",
  "disputed",
  "declined",
  "withdrawn",
  "cancelled",
  "expired",
];

export function adminDealHref(id: string): string {
  return `/admin/deals/${id}`;
}

/**
 * /admin/deals (SPEC §9 `GET /admin/deals?status`): every deal, filtered by status, a search, or one
 * user (`?user=`, from their admin page). Disputed deals are tinted and one click away.
 */
export function AdminDealsView() {
  const { t: all } = usePrefs();
  const t = all.admin.deals;
  const c = all.admin.common;
  const { get, set } = useUrlParams();
  const status = pick(get("status"), ["", ...DEAL_STATUSES] as const, "");
  const q = get("q");
  const userId = isUuid(get("user")) ? get("user") : "";
  const page = pageOf(get("page"));
  const query: AdminDealQuery = { page };
  if (status) query.status = status;
  if (q) query.q = q;
  if (userId) query.user_id = userId;
  const deals = useAdminDeals(query);
  const stats = useAdminStats();
  const disputed = stats.data?.deals.disputed ?? 0;
  const onSearch = useCallback((value: string) => set({ q: value }), [set]);

  return (
    <>
      <PageHeader title={t.title} sub={t.sub} />
      <section className="box @container rounded-3xl p-5 md:p-6">
        <div className="flex flex-wrap items-center gap-3">
          <SearchBox value={q} onCommit={onSearch} label={t.searchLabel} placeholder={t.searchPlaceholder} className="w-full @2xl:w-72" />
          <FilterSelect
            label={t.statusLabel}
            value={status}
            onChange={(v) => set({ status: v }, "push")}
            options={[{ value: "", label: c.all }, ...DEAL_STATUSES.map((s) => ({ value: s, label: all.deal.statuses[s] ?? s }))]}
          />
          <button
            type="button"
            aria-pressed={status === "disputed"}
            onClick={() => set({ status: status === "disputed" ? null : "disputed" }, "push")}
            className={cn(
              "inline-flex h-11 items-center gap-2 rounded-full border-2 px-4 text-sm font-semibold transition-colors",
              status === "disputed"
                ? "border-ink bg-pink text-ink"
                : "border-line text-fg hover:border-fg",
            )}
          >
            <Gavel className="size-4" aria-hidden /> {t.disputedOnly}
            <span className={cn("rounded-full px-1.5 font-mono text-xs tabular-nums", disputed > 0 && status !== "disputed" ? "bg-pink text-ink" : "bg-ink/10")}>
              {disputed}
            </span>
          </button>
          {userId && <UserFilterChip id={userId} onClear={() => set({ user: null }, "push")} />}
        </div>
        <div className="mt-4">
          <PagedBody
            query={deals}
            onPage={(p) => set({ page: p }, "push")}
            empty={<EmptyState icon={<Handshake />} title={t.emptyTitle} body={t.emptyBody} />}
          >
            {(data) => <DealsTable items={data.items} />}
          </PagedBody>
        </div>
      </section>
    </>
  );
}

/** "Deals of Chai Co. ×": the user filter, named from their (usually cached) admin record. */
function UserFilterChip({ id, onClear }: { id: string; onClear: () => void }) {
  const t = usePrefs().t.admin.deals;
  const user = useAdminUser(id);
  const name = user.data?.user.display ?? id.slice(0, 8);
  return (
    <span className="inline-flex h-11 items-center gap-1 rounded-full border-2 border-ink bg-lilac pl-4 pr-1 text-sm font-semibold text-ink">
      {fmt(t.userFilter, { name })}
      <button
        type="button"
        onClick={onClear}
        aria-label={t.userFilterClear}
        className="grid size-9 place-items-center rounded-full transition-colors hover:bg-ink/10"
      >
        <X className="size-4" aria-hidden />
      </button>
    </span>
  );
}

function DealsTable({ items }: { items: AdminDeal[] }) {
  const { t: all } = usePrefs();
  const t = all.admin.deals;
  const router = useRouter();
  return (
    <AdminTable
      caption={t.caption}
      minWidth="min-w-[62rem]"
      head={
        <>
          <th scope="col" className={th}>{t.cols.deal}</th>
          <th scope="col" className={th}>{t.cols.brand}</th>
          <th scope="col" className={th}>{t.cols.creator}</th>
          <th scope="col" className={th}>{t.cols.status}</th>
          <th scope="col" className={cn(th, "text-right")}>{t.cols.pay}</th>
          <th scope="col" className={th}>{t.cols.deadline}</th>
          <th scope="col" className={th}>{t.cols.updated}</th>
        </>
      }
    >
      {items.map((d) => {
        const href = adminDealHref(d.id);
        const disputed = d.status === "disputed";
        return (
          <tr
            key={d.id}
            onClick={(e) => {
              if ((e.target as HTMLElement).closest("a,button")) return;
              router.push(href);
            }}
            className={cn("cursor-pointer transition-colors", disputed ? "bg-pink/15 hover:bg-pink/25" : "hover:bg-surface-2")}
          >
            <td className={cn(td, "max-w-[18rem]")}>
              <Link href={href} className="font-semibold underline-offset-4 hover:underline [overflow-wrap:anywhere]">
                {d.title}
              </Link>
              <ShortId id={d.id} className="mt-0.5 flex" />
            </td>
            <td className={cn(td, "max-w-[12rem]")}>
              <UserCell user={d.brand} />
            </td>
            <td className={cn(td, "max-w-[12rem]")}>
              <UserCell user={d.creator} />
            </td>
            <td className={td}>
              <DealStatusChip status={d.status} />
            </td>
            <td className={cn(td, "text-right")}>
              <PayAmount deal={d} />
            </td>
            <td className={cn(td, "whitespace-nowrap font-mono")}>{formatDay(d.deadline, true)}</td>
            <td className={td}>
              <When iso={d.updated_at} />
            </td>
          </tr>
        );
      })}
    </AdminTable>
  );
}
