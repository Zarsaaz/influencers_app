"use client";

import { BadgeCheck, BadgeX, LoaderCircle, Store } from "lucide-react";
import Link from "next/link";
import { useCallback, useState } from "react";
import { EmptyState, PageHeader } from "@/components/app/page-parts";
import { usePrefs } from "@/components/providers";
import { fmt } from "@/i18n/format";
import type { AdminUser, AdminUserQuery } from "@/lib/api/types";
import { cn } from "@/lib/cn";
import { formatCount, formatKarachiDate } from "@/lib/numbers";
import { useAdminStats, useAdminUsers, useBrandBadge } from "./api";
import {
  AccountStatusChip,
  AdminTable,
  BadgeChip,
  FilterTabs,
  PagedBody,
  SearchBox,
  pageOf,
  pick,
  td,
  th,
  useToast,
  useUrlParams,
  userHref,
} from "./parts";
import { BadgeDialog, adminProblem } from "./user-actions";

const TABS = ["all", "unverified", "verified"] as const;
type Tab = (typeof TABS)[number];

/**
 * /admin/brands: brands by verified badge (`GET /admin/users?role=brand&verified=`), with the badge
 * one click away. Giving it is quick; taking it away asks first.
 */
export function AdminBrandsView() {
  const { t: all } = usePrefs();
  const t = all.admin.brands;
  const { get, set } = useUrlParams();
  const tab = pick(get("badge"), TABS, "all");
  const q = get("q");
  const page = pageOf(get("page"));
  const query: AdminUserQuery = { role: "brand", page };
  if (tab !== "all") query.verified = tab === "verified";
  if (q) query.q = q;
  const brands = useAdminUsers(query);
  const stats = useAdminStats();
  const toast = useToast();
  const onSearch = useCallback((value: string) => set({ q: value }), [set]);

  const counts: Record<Tab, number | null> = {
    all: stats.data ? stats.data.brands.verified + stats.data.brands.unverified : null,
    unverified: stats.data?.brands.unverified ?? null,
    verified: stats.data?.brands.verified ?? null,
  };

  return (
    <>
      <PageHeader title={t.title} sub={t.sub} />
      <section className="box @container rounded-3xl p-5 md:p-6">
        <div className="flex flex-col gap-3 @2xl:flex-row @2xl:items-center @2xl:justify-between">
          <FilterTabs<Tab>
            label={t.tabsLabel}
            value={tab}
            onChange={(v) => set({ badge: v === "all" ? null : v }, "push")}
            options={TABS.map((v) => ({ value: v, label: t.tabs[v], count: counts[v], alert: v === "unverified" }))}
          />
          <SearchBox value={q} onCommit={onSearch} label={t.searchLabel} placeholder={t.searchPlaceholder} className="w-full @2xl:w-72" />
        </div>
        <div className="mt-4">
          <PagedBody
            query={brands}
            onPage={(p) => set({ page: p }, "push")}
            empty={<EmptyState icon={<Store />} title={t.emptyTitle} body={t.emptyBody} />}
          >
            {(data) => <BrandsTable items={data.items} onDone={toast.show} />}
          </PagedBody>
        </div>
      </section>
      {toast.node}
    </>
  );
}

function BrandsTable({ items, onDone }: { items: AdminUser[]; onDone: (message: string) => void }) {
  const { t: all } = usePrefs();
  const t = all.admin.brands;
  const c = all.admin.common;
  const [removing, setRemoving] = useState<AdminUser | null>(null);
  return (
    <>
      <AdminTable
        caption={t.caption}
        minWidth="min-w-[48rem]"
        head={
          <>
            <th scope="col" className={th}>{t.cols.brand}</th>
            <th scope="col" className={th}>{t.cols.email}</th>
            <th scope="col" className={th}>{t.cols.status}</th>
            <th scope="col" className={cn(th, "text-right")}>{t.cols.sparks}</th>
            <th scope="col" className={th}>{t.cols.created}</th>
            <th scope="col" className={cn(th, "text-right")}>{t.cols.badge}</th>
          </>
        }
      >
        {items.map((b) => (
          <tr key={b.id} className="transition-colors hover:bg-surface-2/60">
            <td className={cn(td, "max-w-[16rem]")}>
              <Link href={userHref(b.id)} className="font-semibold underline-offset-4 hover:underline [overflow-wrap:anywhere]">
                {b.deleted_at ? c.deletedAccount : b.display}
              </Link>
            </td>
            <td className={cn(td, "max-w-[16rem]")}>
              <span className="block truncate">{b.email ?? c.dash}</span>
              <span className={cn("block text-xs", b.email_verified_at ? "text-muted" : "font-semibold text-danger")}>
                {b.email_verified_at ? c.emailVerified : c.emailUnverified}
              </span>
            </td>
            <td className={td}>
              <AccountStatusChip status={b.status} deleted={Boolean(b.deleted_at)} />
            </td>
            <td className={cn(td, "text-right font-mono tabular-nums")}>{b.sparks === null ? c.dash : formatCount(b.sparks)}</td>
            <td className={cn(td, "whitespace-nowrap font-mono")}>{formatKarachiDate(b.created_at)}</td>
            <td className={cn(td, "text-right")}>
              <div className="flex items-center justify-end gap-2">
                <BadgeChip verified={b.verified_brand} />
                {b.verified_brand ? (
                  <button
                    type="button"
                    onClick={() => setRemoving(b)}
                    className="tap-target relative inline-flex h-10 items-center gap-1.5 rounded-full border-2 border-line px-3 text-sm font-semibold text-muted transition-colors hover:border-danger hover:text-danger"
                  >
                    <BadgeX className="size-4" aria-hidden /> {t.unverify}
                  </button>
                ) : (
                  <QuickVerify brand={b} onDone={onDone} />
                )}
              </div>
            </td>
          </tr>
        ))}
      </AdminTable>
      {removing && (
        <BadgeDialog
          brand={{ id: removing.id, name: removing.display }}
          verify={false}
          onClose={() => setRemoving(null)}
          onDone={(message) => {
            setRemoving(null);
            onDone(message);
          }}
        />
      )}
    </>
  );
}

/** Verify in one click (it only adds a badge); the error, if any, shows under the button. */
function QuickVerify({ brand, onDone }: { brand: AdminUser; onDone: (message: string) => void }) {
  const { t: all } = usePrefs();
  const mutation = useBrandBadge();
  const deleted = Boolean(brand.deleted_at);
  return (
    <div className="flex flex-col items-end">
      <button
        type="button"
        disabled={mutation.isPending || deleted}
        onClick={() =>
          mutation.mutate(
            { id: brand.id, verified: true },
            { onSuccess: () => onDone(fmt(all.admin.user.done.verify ?? "", { name: brand.display })) },
          )
        }
        className="tap-target relative inline-flex h-10 items-center gap-1.5 rounded-full border-2 border-ink bg-volt px-3 text-sm font-semibold text-ink transition-transform duration-150 hover:-translate-y-0.5 disabled:pointer-events-none disabled:opacity-60"
      >
        {mutation.isPending ? <LoaderCircle className="size-4 animate-spin" aria-hidden /> : <BadgeCheck className="size-4" aria-hidden />}
        {all.admin.brands.verify}
      </button>
      {mutation.isError && (
        <p role="alert" className="mt-1 max-w-[14rem] text-xs font-medium text-danger">
          {adminProblem(mutation.error, all)}
        </p>
      )}
    </div>
  );
}
