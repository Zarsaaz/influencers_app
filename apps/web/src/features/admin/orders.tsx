"use client";

import { ReceiptText } from "lucide-react";
import { EmptyState, PageHeader } from "@/components/app/page-parts";
import { usePrefs } from "@/components/providers";
import { MethodIcon, StatusChip, productName } from "@/features/billing/labels";
import { useOptions } from "@/features/creator/api";
import type { AdminOrder } from "@/lib/api/types";
import { cn } from "@/lib/cn";
import { formatPkr } from "@/lib/money";
import { useAdminOrders, useAdminStats } from "./api";
import {
  AdminTable,
  FilterTabs,
  PagedBody,
  ShortId,
  UserCell,
  UserFilterChip,
  When,
  isUuid,
  pageOf,
  pick,
  td,
  th,
  useUrlParams,
} from "./parts";

const TABS = ["all", "paid", "pending", "failed", "cancelled"] as const;
type Tab = (typeof TABS)[number];

/**
 * /admin/orders (SPEC §9 `GET /admin/orders`): every purchase, newest first, by status, or one buyer's
 * (`?user=`, from their admin page).
 */
export function AdminOrdersView() {
  const { t: all } = usePrefs();
  const t = all.admin.orders;
  const { get, set } = useUrlParams();
  const tab = pick(get("status"), TABS, "all");
  const userId = isUuid(get("user")) ? get("user") : "";
  const page = pageOf(get("page"));
  const orders = useAdminOrders(tab === "all" ? "" : tab, page, userId);
  const stats = useAdminStats();

  return (
    <>
      <PageHeader title={t.title} sub={t.sub} />
      <section className="box @container rounded-3xl p-5 md:p-6">
        <div className="flex flex-wrap items-center gap-3">
          <FilterTabs<Tab>
            label={t.tabsLabel}
            value={tab}
            onChange={(v) => set({ status: v === "all" ? null : v }, "push")}
            options={TABS.map((v) => ({
              value: v,
              label: v === "all" ? all.admin.common.all : (all.billing.statuses[v] ?? v),
              // The pending count is platform-wide, so it only shows without a user filter.
              count: v === "pending" && !userId ? (stats.data?.orders.pending ?? null) : null,
            }))}
          />
          {userId && (
            <UserFilterChip id={userId} label={t.userFilter} clearLabel={t.userFilterClear} onClear={() => set({ user: null }, "push")} />
          )}
        </div>
        <div className="mt-4">
          <PagedBody
            query={orders}
            onPage={(p) => set({ page: p }, "push")}
            empty={
              <EmptyState
                icon={<ReceiptText />}
                title={userId ? t.emptyUserTitle : t.emptyTitle}
                body={userId ? t.emptyUserBody : t.emptyBody}
              />
            }
          >
            {(data) => <OrdersTable items={data.items} />}
          </PagedBody>
        </div>
      </section>
    </>
  );
}

function OrdersTable({ items }: { items: AdminOrder[] }) {
  const { t: all, lang } = usePrefs();
  const t = all.admin.orders;
  const c = all.admin.common;
  const options = useOptions(null);
  const products = options.data?.products ?? [];
  return (
    <AdminTable
      caption={t.caption}
      minWidth="min-w-[60rem]"
      head={
        <>
          <th scope="col" className={th}>{t.cols.date}</th>
          <th scope="col" className={th}>{t.cols.buyer}</th>
          <th scope="col" className={th}>{t.cols.product}</th>
          <th scope="col" className={cn(th, "text-right")}>{t.cols.amount}</th>
          <th scope="col" className={cn(th, "pl-6")}>{t.cols.method}</th>
          <th scope="col" className={th}>{t.cols.status}</th>
          <th scope="col" className={th}>{t.cols.txn}</th>
          <th scope="col" className={th}>{t.cols.paid}</th>
        </>
      }
    >
      {items.map((o) => (
        <tr key={o.id}>
          <td className={td}>
            <When iso={o.created_at} />
            <ShortId id={o.id} className="mt-0.5" />
          </td>
          <td className={cn(td, "max-w-[14rem]")}>
            <UserCell user={o.buyer} showRole />
          </td>
          <td className={cn(td, "whitespace-nowrap font-semibold")}>{productName(o.product, products, lang)}</td>
          <td className={cn(td, "whitespace-nowrap text-right font-mono font-semibold tabular-nums")}>{formatPkr(o.amount_paisa)}</td>
          <td className={cn(td, "pl-6")}>
            <span className="inline-flex items-center gap-1.5 whitespace-nowrap">
              <MethodIcon method={o.method} className="size-4 shrink-0 text-muted" />
              {all.billing.methods[o.method] ?? o.method}
            </span>
            <span className="block text-xs text-muted">{t.provider[o.provider] ?? o.provider}</span>
          </td>
          <td className={cn(td, "max-w-[14rem]")}>
            <StatusChip status={o.status} />
            {o.failure_reason && <span className="mt-1 block text-xs text-muted [overflow-wrap:anywhere]">{o.failure_reason}</span>}
          </td>
          <td className={cn(td, "max-w-[10rem]")}>
            {o.provider_txn_id ? (
              <span className="block truncate font-mono text-xs" title={o.provider_txn_id}>
                {o.provider_txn_id}
              </span>
            ) : (
              <span className="text-muted">{c.dash}</span>
            )}
          </td>
          <td className={td}>{o.paid_at ? <When iso={o.paid_at} /> : <span className="text-muted">{c.dash}</span>}</td>
        </tr>
      ))}
    </AdminTable>
  );
}
