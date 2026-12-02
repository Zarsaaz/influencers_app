"use client";

import { ArrowRight, AtSign, BadgeCheck, BadgeX, ChevronDown, ExternalLink, Globe, LoaderCircle, ScrollText, Store } from "lucide-react";
import Link from "next/link";
import { Fragment, useCallback, useState, type ReactNode } from "react";
import { EmptyState, PageHeader } from "@/components/app/page-parts";
import { usePrefs } from "@/components/providers";
import { useOptions } from "@/features/creator/api";
import { instagramUrl } from "@/features/creator/instagram-card";
import { keyLabel } from "@/features/creator/labels";
import { fmt } from "@/i18n/format";
import type { AdminUser, AdminUserQuery } from "@/lib/api/types";
import { cn } from "@/lib/cn";
import { formatKarachiDate } from "@/lib/numbers";
import { safeExternalHref } from "@/lib/safe-url";
import { useAdminStats, useAdminUser, useAdminUsers, useBrandBadge } from "./api";
import {
  AccountStatusChip,
  AdminTable,
  BadgeChip,
  EmailChip,
  FilterTabs,
  LoadError,
  PagedBody,
  SearchBox,
  SkeletonRows,
  pageOf,
  pick,
  td,
  th,
  useToast,
  useUrlParams,
  userHref,
} from "./parts";
import { BadgeDialog, adminProblem } from "./user-actions";

export const VERIFICATION_TABS = ["unverified", "verified", "all"] as const;
type Tab = (typeof VERIFICATION_TABS)[number];

/**
 * /admin/verification: who gets the brand badge (`GET /admin/users?role=brand&verified=`, newest
 * first). Opens on the brands still waiting. Each row can unfold the brand's own details (website,
 * Instagram, city, about) so an admin checks them in place, then verifies in one click; taking a
 * badge away asks first. The checklist beside the table says what to check before verifying.
 */
export function AdminVerificationView() {
  const { t: all } = usePrefs();
  const t = all.admin.verification;
  const { get, set } = useUrlParams();
  const tab = pick(get("badge"), VERIFICATION_TABS, "unverified");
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
    unverified: stats.data?.brands.unverified ?? null,
    verified: stats.data?.brands.verified ?? null,
    all: stats.data ? stats.data.brands.verified + stats.data.brands.unverified : null,
  };
  const empty = t.empty[tab] ?? t.empty.all;

  return (
    <>
      <PageHeader title={t.title} sub={t.sub} />
      {/* The checklist sits above the table, and beside it once the table still has room (2xl). */}
      <div className="grid grid-cols-1 gap-6 2xl:grid-cols-[minmax(0,1fr)_24rem] 2xl:items-start">
        <Checklist />
        <section aria-label={t.caption} className="box @container min-w-0 rounded-3xl p-5 md:p-6 2xl:col-start-1 2xl:row-start-1">
          <div className="flex flex-col gap-3 @2xl:flex-row @2xl:items-center @2xl:justify-between">
            <FilterTabs<Tab>
              label={t.tabsLabel}
              value={tab}
              onChange={(v) => set({ badge: v === "unverified" ? null : v }, "push")}
              options={VERIFICATION_TABS.map((v) => ({ value: v, label: t.tabs[v], count: counts[v], alert: v === "unverified" }))}
            />
            <SearchBox value={q} onCommit={onSearch} label={t.searchLabel} placeholder={t.searchPlaceholder} className="w-full @2xl:w-72" />
          </div>
          <div className="mt-4">
            <PagedBody
              query={brands}
              onPage={(p) => set({ page: p }, "push")}
              empty={<EmptyState icon={<Store />} title={empty.title} body={empty.body} />}
            >
              {(data) => <BrandsTable items={data.items} onDone={toast.show} />}
            </PagedBody>
          </div>
        </section>
      </div>
      {toast.node}
    </>
  );
}

/** What to check before giving the badge, and where it shows (sticky beside the table on wide screens). */
function Checklist() {
  const { t: all } = usePrefs();
  const t = all.admin.verification;
  return (
    <aside
      aria-labelledby="verify-help-title"
      className="@container rounded-3xl border-2 border-ink bg-lilac p-5 text-ink shadow-[4px_4px_0_0_var(--pop-shadow)] md:p-6 2xl:sticky 2xl:top-28 2xl:col-start-2"
    >
      <div className="flex items-start gap-3">
        <span className="grid size-10 shrink-0 -rotate-3 place-items-center rounded-xl border-2 border-ink bg-volt" aria-hidden>
          <BadgeCheck className="size-5" />
        </span>
        <div className="min-w-0">
          <h2 id="verify-help-title" className="font-display text-lg font-bold leading-tight tracking-tight">
            {t.helpTitle}
          </h2>
          <p className="mt-1 max-w-[65ch] text-sm leading-relaxed">{t.helpBody}</p>
        </div>
      </div>
      <ol className="mt-4 grid gap-x-8 gap-y-2.5 @3xl:grid-cols-2">
        {t.checks.map((line, i) => {
          const [head, ...rest] = line.split(": ");
          return (
            <li key={i} className="flex gap-3 text-sm leading-relaxed">
              <span className="grid size-6 shrink-0 place-items-center rounded-full border-2 border-ink bg-cream font-mono text-xs font-bold" aria-hidden>
                {i + 1}
              </span>
              <span className="min-w-0 max-w-[65ch]">
                {rest.length ? (
                  <>
                    <strong className="font-semibold">{head}:</strong> {rest.join(": ")}
                  </>
                ) : (
                  line
                )}
              </span>
            </li>
          );
        })}
      </ol>
      <div className="mt-4 border-t-2 border-ink/20 pt-3 text-sm leading-relaxed">
        <p className="max-w-[75ch]">{all.admin.common.emailHelp}</p>
        <p className="mt-2 max-w-[75ch] font-semibold">{t.helpFoot}</p>
      </div>
    </aside>
  );
}

function BrandsTable({ items, onDone }: { items: AdminUser[]; onDone: (message: string) => void }) {
  const { t: all } = usePrefs();
  const t = all.admin.verification;
  const c = all.admin.common;
  const [removing, setRemoving] = useState<AdminUser | null>(null);
  const [open, setOpen] = useState<string | null>(null);
  return (
    <>
      <AdminTable
        caption={t.caption}
        minWidth="min-w-[50rem]"
        head={
          <>
            <th scope="col" className={th}>{t.cols.brand}</th>
            <th scope="col" className={th}>{t.cols.email}</th>
            <th scope="col" className={th}>{t.cols.status}</th>
            <th scope="col" className={th}>{t.cols.created}</th>
            <th scope="col" className={cn(th, "text-right")}>{t.cols.badge}</th>
          </>
        }
      >
        {items.map((b) => {
          const expanded = open === b.id;
          const detailsId = `brand-details-${b.id}`;
          const deleted = Boolean(b.deleted_at);
          return (
            <Fragment key={b.id}>
              <tr className={cn("transition-colors", expanded ? "bg-surface-2" : "hover:bg-surface-2/60")}>
                <td className={cn(td, "max-w-[18rem]")}>
                  <Link href={userHref(b.id)} className="font-semibold underline-offset-4 hover:underline [overflow-wrap:anywhere]">
                    {deleted ? c.deletedAccount : b.display}
                  </Link>
                  {!deleted && (
                    <button
                      type="button"
                      aria-expanded={expanded}
                      aria-controls={detailsId}
                      onClick={() => setOpen(expanded ? null : b.id)}
                      className="tap-target relative mt-1 flex min-h-8 items-center gap-1 whitespace-nowrap text-xs font-semibold text-accent-text underline-offset-4 hover:underline"
                    >
                      {expanded ? t.hideReview : t.review}
                      <ChevronDown className={cn("size-3.5 transition-transform duration-150", expanded && "rotate-180")} aria-hidden />
                    </button>
                  )}
                </td>
                <td className={cn(td, "max-w-[18rem]")}>
                  <span className="block truncate">{b.email ?? c.dash}</span>
                  {b.email && !deleted && <EmailChip verified={Boolean(b.email_verified_at)} />}
                </td>
                <td className={td}>
                  <AccountStatusChip status={b.status} deleted={deleted} />
                </td>
                <td className={cn(td, "whitespace-nowrap font-mono")}>{formatKarachiDate(b.created_at)}</td>
                <td className={cn(td, "text-right")}>
                  <div className="flex flex-wrap items-center justify-end gap-2">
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
              {expanded && (
                <tr className="bg-surface-2">
                  <td colSpan={5} className="px-3 pb-4 pt-0">
                    <BrandDetails id={b.id} name={b.display} panelId={detailsId} />
                  </td>
                </tr>
              )}
            </Fragment>
          );
        })}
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

/** The brand's own profile, fetched when its row unfolds: what an admin checks before verifying. */
function BrandDetails({ id, name, panelId }: { id: string; name: string; panelId: string }) {
  const { t: all, lang } = usePrefs();
  const t = all.admin.verification;
  const p = all.admin.user.profile;
  const query = useAdminUser(id);
  const options = useOptions(null);
  const b = query.data?.brand_profile;
  const missing = <span className="font-normal text-muted">{t.notGiven}</span>;
  const website = safeExternalHref(b?.website ?? null);

  return (
    <div id={panelId} role="region" aria-label={fmt(t.detailsTitle, { name })} className="rounded-2xl border-2 border-line bg-surface p-4">
      {query.isPending ? (
        <SkeletonRows rows={2} />
      ) : query.isError || !query.data ? (
        <LoadError onRetry={() => query.refetch()} />
      ) : (
        <div className="@container">
          <dl className="grid gap-x-6 gap-y-3 @xl:grid-cols-2 @4xl:grid-cols-4">
            <Detail label={p.website} icon={<Globe />}>
              {website ? (
                <a href={website} target="_blank" rel="noopener noreferrer" className="inline-flex items-center gap-1 underline-offset-4 hover:underline [overflow-wrap:anywhere]">
                  {b?.website} <ExternalLink className="size-3.5 shrink-0" aria-hidden />
                </a>
              ) : (
                missing
              )}
            </Detail>
            <Detail label={p.instagram} icon={<AtSign />}>
              {b?.instagram_handle ? (
                <a
                  href={instagramUrl(b.instagram_handle)}
                  target="_blank"
                  rel="noopener noreferrer"
                  className="inline-flex items-center gap-1 underline-offset-4 hover:underline [overflow-wrap:anywhere]"
                >
                  @{b.instagram_handle} <ExternalLink className="size-3.5 shrink-0" aria-hidden />
                </a>
              ) : (
                missing
              )}
            </Detail>
            <Detail label={p.city}>{keyLabel(b?.city, options.data?.cities, lang) ?? missing}</Detail>
            <Detail label={p.industry}>{keyLabel(b?.industry, options.data?.industries, lang) ?? missing}</Detail>
          </dl>
          <div className="mt-3 border-t border-line pt-3">
            <p className="text-xs font-medium text-muted">{p.about}</p>
            <p className="mt-1 max-w-[75ch] whitespace-pre-line text-sm leading-relaxed [overflow-wrap:anywhere]">
              {b?.about || <span className="text-muted">{t.notGiven}</span>}
            </p>
          </div>
          <div className="mt-3 flex flex-wrap gap-x-5 gap-y-1">
            <Link
              href={userHref(id)}
              className="tap-target relative inline-flex min-h-10 items-center gap-1 text-sm font-semibold text-accent-text underline-offset-4 hover:underline"
            >
              {t.openAccount} <ArrowRight className="size-3.5" aria-hidden />
            </Link>
            <Link
              href={`/admin/audit?target=${id}`}
              className="tap-target relative inline-flex min-h-10 items-center gap-1.5 text-sm font-semibold text-muted underline-offset-4 hover:text-fg hover:underline"
            >
              <ScrollText className="size-3.5" aria-hidden /> {all.admin.user.auditLink}
            </Link>
          </div>
        </div>
      )}
    </div>
  );
}

function Detail({ label, icon, children }: { label: string; icon?: ReactNode; children: ReactNode }) {
  return (
    <div className="min-w-0">
      <dt className="flex items-center gap-1.5 text-xs font-medium text-muted [&>svg]:size-3.5">
        {icon && <span aria-hidden className="[&>svg]:size-3.5">{icon}</span>}
        {label}
      </dt>
      <dd className="mt-0.5 text-sm font-semibold">{children}</dd>
    </div>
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
        {all.admin.verification.verify}
      </button>
      {mutation.isError && (
        <p role="alert" className="mt-1 max-w-[14rem] text-xs font-medium text-danger">
          {adminProblem(mutation.error, all)}
        </p>
      )}
    </div>
  );
}
