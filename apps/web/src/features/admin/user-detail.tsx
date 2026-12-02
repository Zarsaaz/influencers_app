"use client";

import {
  ArrowLeft,
  ArrowRight,
  AtSign,
  Ban,
  BadgeCheck,
  BadgeX,
  Coins,
  ExternalLink,
  Mail,
  RotateCcw,
  SearchX,
  Ticket,
} from "lucide-react";
import Link from "next/link";
import { useState, type ReactNode } from "react";
import { useMe } from "@/components/app/me-context";
import { EmptyState, Panel } from "@/components/app/page-parts";
import { usePrefs } from "@/components/providers";
import { buttonClasses } from "@/components/ui/button";
import { useOptions } from "@/features/creator/api";
import { Avatar } from "@/features/creator/avatar";
import { instagramUrl } from "@/features/creator/instagram-card";
import { keyLabel } from "@/features/creator/labels";
import { fmt } from "@/i18n/format";
import { fmtNode } from "@/i18n/format-node";
import { ApiError } from "@/lib/api/client";
import type { AdminUserDetail } from "@/lib/api/types";
import { cn } from "@/lib/cn";
import { formatPkr } from "@/lib/money";
import { formatCount, formatKarachiDate, formatPercent } from "@/lib/numbers";
import { safeExternalHref } from "@/lib/safe-url";
import { useAdminUser } from "./api";
import { AuditDetails } from "./audit";
import {
  AccountStatusChip,
  BadgeChip,
  EmailChip,
  LoadError,
  RoleChip,
  ShortId,
  SkeletonRows,
  When,
  isUuid,
  useToast,
} from "./parts";
import { ReportItem } from "./reports";
import { BadgeDialog, SparksDialog, SuspendDialog, UnsuspendDialog } from "./user-actions";
import { userLines } from "./users";

type Dialog = "suspend" | "unsuspend" | "verify" | "unverify" | "sparks" | null;

function BackLink() {
  const t = usePrefs().t.admin.user;
  return (
    <Link
      href="/admin/users"
      className="tap-target relative mb-5 inline-flex h-10 items-center gap-2 rounded-full pr-3 text-sm font-semibold text-muted transition-colors hover:text-fg"
    >
      <ArrowLeft className="size-4" aria-hidden /> {t.back}
    </Link>
  );
}

/**
 * /admin/users/[id] (`GET /admin/users/{id}`): who the account is, its wallet, passes, deals and
 * reports either way, the admin actions taken on it, and the actions an admin can take now
 * (suspend or unsuspend; for brands the badge and Sparks). Every action refetches on success.
 */
export function AdminUserView({ id }: { id: string }) {
  const { t: all } = usePrefs();
  const valid = isUuid(id);
  const query = useAdminUser(id, valid);
  const notFound = !valid || (query.error instanceof ApiError && (query.error.status === 404 || query.error.status === 422));

  if (notFound) return <UserNotFound />;
  if (query.isPending) {
    return (
      <>
        <BackLink />
        <h1 className="sr-only">{all.admin.users.title}</h1>
        <div className="box rounded-[32px] p-6" aria-busy="true">
          <p className="sr-only" role="status">
            {all.common.loading}
          </p>
          <SkeletonRows rows={4} />
        </div>
      </>
    );
  }
  if (query.isError || !query.data) {
    return (
      <>
        <BackLink />
        <h1 className="sr-only">{all.admin.users.title}</h1>
        <LoadError onRetry={() => query.refetch()} />
      </>
    );
  }
  return <UserDetail detail={query.data} />;
}

function UserNotFound() {
  const c = usePrefs().t.admin.common;
  const t = usePrefs().t.admin.user;
  return (
    <>
      <BackLink />
      <Panel>
        <EmptyState
          icon={<SearchX />}
          titleAs="h1"
          title={c.notFoundTitle}
          body={c.notFoundBody}
          action={
            <Link href="/admin/users" className={buttonClasses("volt", "sm")}>
              {t.back}
            </Link>
          }
        />
      </Panel>
    </>
  );
}

function UserDetail({ detail }: { detail: AdminUserDetail }) {
  const me = useMe();
  const { t: all, lang } = usePrefs();
  const t = all.admin.user;
  const c = all.admin.common;
  const u = detail.user;
  const toast = useToast();
  const [dialog, setDialog] = useState<Dialog>(null);
  const { primary, secondary } = userLines(u, c.deletedAccount);
  const name = primary;
  const brand = u.role === "brand";
  const deleted = Boolean(u.deleted_at);
  const self = me.user.id === u.id;
  const canAct = !self && !deleted && u.role !== "admin";
  const suspended = u.status === "suspended";
  const ig = detail.instagram;
  const done = (message: string) => {
    setDialog(null);
    toast.show(message);
  };
  const target = { id: u.id, name };

  return (
    <>
      <BackLink />

      <header className="box @container rounded-[32px] p-5 md:p-7">
        <div className="flex flex-col gap-6 @3xl:flex-row @3xl:items-start @3xl:justify-between">
          <div className="flex min-w-0 items-start gap-4">
            <Avatar
              src={ig?.profile_picture_url ?? null}
              name={name}
              className={cn("size-16 text-2xl @xl:size-20 @xl:text-3xl", brand && "bg-chai")}
            />
            <div className="min-w-0">
              <h1 className="font-display text-3xl font-extrabold leading-[1.05] tracking-[-0.04em] [overflow-wrap:anywhere] md:text-4xl">
                {name}
              </h1>
              <div className="mt-2 flex flex-wrap items-center gap-2">
                <RoleChip role={u.role} />
                <AccountStatusChip status={u.status} deleted={deleted} />
                {u.email && !deleted && <EmailChip verified={Boolean(u.email_verified_at)} />}
                {brand && <BadgeChip verified={u.verified_brand} />}
              </div>
              <ul className="mt-3 space-y-1 text-sm">
                {u.email && (
                  <li className="flex flex-wrap items-center gap-x-2">
                    <Mail className="size-4 shrink-0 text-muted" aria-hidden />
                    <span className="[overflow-wrap:anywhere]">{u.email}</span>
                  </li>
                )}
                {u.username && (
                  <li className="flex flex-wrap items-center gap-x-3">
                    <a
                      href={instagramUrl(u.username)}
                      target="_blank"
                      rel="noopener noreferrer"
                      className="inline-flex items-center gap-1 underline-offset-4 hover:underline"
                    >
                      <AtSign className="size-4 text-muted" aria-hidden /> {u.username}
                    </a>
                    {detail.creator_profile?.onboarded_at && !suspended && (
                      <Link
                        href={`/c/${u.username}`}
                        className="tap-target relative inline-flex min-h-8 items-center gap-1 font-semibold text-accent-text underline-offset-4 hover:underline"
                      >
                        {t.publicKit} <ExternalLink className="size-3.5" aria-hidden />
                      </Link>
                    )}
                  </li>
                )}
                {secondary && !u.email && !u.username && <li className="text-muted">{secondary}</li>}
                <li className="flex flex-wrap items-center gap-x-3 text-muted">
                  <span>{fmtNode(t.joined, { date: <span className="font-mono">{formatKarachiDate(u.created_at)}</span> })}</span>
                  <span>
                    {u.last_login_at
                      ? fmtNode(t.lastLogin, { date: <span className="font-mono">{formatKarachiDate(u.last_login_at)}</span> })
                      : t.neverLoggedIn}
                  </span>
                  <ShortId id={u.id} />
                </li>
              </ul>
            </div>
          </div>

          {canAct ? (
            <div role="group" aria-label={t.actionsTitle} className="flex shrink-0 flex-wrap gap-2 @3xl:max-w-[18rem] @3xl:justify-end">
              {brand && (
                <button type="button" onClick={() => setDialog("sparks")} className={buttonClasses("outline", "sm")}>
                  <Coins className="size-4" aria-hidden /> {t.adjust}
                </button>
              )}
              {brand &&
                (u.verified_brand ? (
                  <button type="button" onClick={() => setDialog("unverify")} className={buttonClasses("outline", "sm")}>
                    <BadgeX className="size-4" aria-hidden /> {t.unverify}
                  </button>
                ) : (
                  <button type="button" onClick={() => setDialog("verify")} className={buttonClasses("volt", "sm")}>
                    <BadgeCheck className="size-4" aria-hidden /> {t.verify}
                  </button>
                ))}
              {suspended ? (
                <button type="button" onClick={() => setDialog("unsuspend")} className={buttonClasses("outline", "sm")}>
                  <RotateCcw className="size-4" aria-hidden /> {t.unsuspend}
                </button>
              ) : (
                <button
                  type="button"
                  onClick={() => setDialog("suspend")}
                  className={buttonClasses("outline", "sm", "border-danger text-danger dark:border-danger")}
                >
                  <Ban className="size-4" aria-hidden /> {t.suspend}
                </button>
              )}
            </div>
          ) : (
            !deleted && <p className="text-sm text-muted @3xl:max-w-[16rem] @3xl:text-right">{self ? t.selfNote : t.adminNote}</p>
          )}
        </div>

        {suspended && (
          <div role="status" className="mt-5 flex gap-3 rounded-2xl border-2 border-ink bg-pink p-4 text-sm text-ink">
            <Ban className="mt-0.5 size-[18px] shrink-0" aria-hidden />
            <div className="min-w-0 leading-relaxed">
              <p className="font-display text-base font-bold leading-tight tracking-tight">{t.suspendedTitle}</p>
              <p className="mt-1">{t.suspendedBody}</p>
              {u.suspended_reason && <p className="mt-1 font-semibold [overflow-wrap:anywhere]">{fmt(t.reason, { reason: u.suspended_reason })}</p>}
            </div>
          </div>
        )}
      </header>

      <div className="mt-6 grid gap-6 xl:grid-cols-[minmax(0,1fr)_22rem] xl:items-start">
        <div className="flex min-w-0 flex-col gap-6">
          <ProfilePanel detail={detail} lang={lang} />
          <DealsPanel detail={detail} />
          <Panel title={t.reportsAgainstTitle}>
            {detail.open_reports_against > 0 && (
              <p className="-mt-2 mb-2 text-sm font-semibold text-danger">
                {fmtNode(t.openAgainst, { n: <span className="font-mono">{detail.open_reports_against}</span> })}
              </p>
            )}
            <ReportList reports={detail.reports_against} onDone={toast.show} />
          </Panel>
          <Panel title={t.reportsByTitle}>
            <ReportList reports={detail.reports_by} onDone={toast.show} />
          </Panel>
        </div>
        <div className="flex min-w-0 flex-col gap-6">
          {!deleted && u.role !== "admin" && (
            <VerificationPanel detail={detail} />
          )}
          {brand && (
            <Panel title={t.walletTitle}>
              {u.sparks === null ? (
                <p className="text-sm text-muted">{t.noWallet}</p>
              ) : (
                <p>
                  <span className="block font-mono text-4xl font-semibold tabular-nums">{formatCount(u.sparks)}</span>
                  <span className="text-sm text-muted">{t.sparks}</span>
                </p>
              )}
            </Panel>
          )}
          <Panel title={t.passesTitle}>
            {detail.passes.length === 0 ? (
              <p className="text-sm text-muted">{t.passesNone}</p>
            ) : (
              <ul className="space-y-2">
                {detail.passes.map((p) => (
                  <li key={p.id} className="flex items-center justify-between gap-3 rounded-2xl bg-surface-2 px-4 py-3 text-sm">
                    <span className="inline-flex items-center gap-2 font-semibold">
                      <Ticket className="size-4 text-muted" aria-hidden /> {all.billing.passNames[p.kind] ?? p.kind}
                    </span>
                    <span className="text-muted">
                      {fmtNode(t.passEnds, { date: <span className="font-mono">{formatKarachiDate(p.ends_at)}</span> })}
                    </span>
                  </li>
                ))}
              </ul>
            )}
            {u.role !== "admin" && (
              <Link
                href={`/admin/orders?user=${u.id}`}
                className="mt-3 inline-flex min-h-11 items-center gap-1 text-sm font-semibold text-accent-text underline-offset-4 hover:underline"
              >
                {t.ordersLink} <ArrowRight className="size-3.5" aria-hidden />
              </Link>
            )}
          </Panel>
          <Panel title={t.auditTitle}>
            {detail.recent_audit.length === 0 ? (
              <p className="text-sm text-muted">{t.auditNone}</p>
            ) : (
              <ol className="divide-y divide-line">
                {detail.recent_audit.map((e) => (
                  <li key={e.id} className="py-3 first:pt-0">
                    <p className="flex flex-wrap items-baseline justify-between gap-x-3 text-sm">
                      <span className="font-semibold">{all.admin.audit.actions[e.action] ?? e.action}</span>
                      <span className="text-xs text-muted">
                        <When iso={e.created_at} inline />
                      </span>
                    </p>
                    <p className="mt-0.5 text-xs text-muted">
                      {e.actor?.display ?? (e.by_owner ? all.admin.audit.owner : all.admin.audit.system)}
                    </p>
                    <div className="mt-1">
                      <AuditDetails entry={e} />
                    </div>
                  </li>
                ))}
              </ol>
            )}
            <Link
              href={`/admin/audit?target=${u.id}`}
              className="tap-target relative mt-3 inline-flex min-h-10 items-center gap-1 text-sm font-semibold text-accent-text underline-offset-4 hover:underline"
            >
              {t.auditLink} <ArrowRight className="size-3.5" aria-hidden />
            </Link>
          </Panel>
        </div>
      </div>

      {dialog === "suspend" && <SuspendDialog user={target} onClose={() => setDialog(null)} onDone={done} />}
      {dialog === "unsuspend" && <UnsuspendDialog user={target} onClose={() => setDialog(null)} onDone={done} />}
      {(dialog === "verify" || dialog === "unverify") && (
        <BadgeDialog brand={target} verify={dialog === "verify"} onClose={() => setDialog(null)} onDone={done} />
      )}
      {dialog === "sparks" && <SparksDialog user={target} balance={u.sparks ?? 0} onClose={() => setDialog(null)} onDone={done} />}
      {toast.node}
    </>
  );
}

/**
 * The two kinds of "verified", side by side and explained, so nobody reads one as the other: the
 * email the user confirms themselves, and the brand badge an admin gives (its action is in the header).
 */
function VerificationPanel({ detail }: { detail: AdminUserDetail }) {
  const { t: all } = usePrefs();
  const t = all.admin.user;
  const c = all.admin.common;
  const u = detail.user;
  const brand = u.role === "brand";
  return (
    <Panel title={t.verificationTitle}>
      <dl className="divide-y divide-line">
        <div className="pb-3">
          <dt className="text-xs font-medium text-muted">{t.emailRow}</dt>
          <dd className="mt-1.5">
            {u.email ? (
              <>
                <EmailChip verified={Boolean(u.email_verified_at)} />
                <p className="mt-1.5 text-sm leading-relaxed text-muted">{c.emailHelp}</p>
              </>
            ) : (
              <p className="text-sm leading-relaxed text-muted">{t.noEmail}</p>
            )}
          </dd>
        </div>
        {brand && (
          <div className="pt-3">
            <dt className="text-xs font-medium text-muted">{t.badgeRow}</dt>
            <dd className="mt-1.5">
              <BadgeChip verified={u.verified_brand} />
              <p className="mt-1.5 text-sm leading-relaxed text-muted">{c.badgeHelp}</p>
            </dd>
          </div>
        )}
      </dl>
    </Panel>
  );
}

function Field({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="min-w-0 py-2.5">
      <dt className="text-xs font-medium text-muted">{label}</dt>
      <dd className="mt-0.5 font-semibold [overflow-wrap:anywhere]">{children}</dd>
    </div>
  );
}

function ProfilePanel({ detail, lang }: { detail: AdminUserDetail; lang: "en" | "ur" }) {
  const { t: all } = usePrefs();
  const t = all.admin.user.profile;
  const c = all.admin.common;
  const options = useOptions(null);
  const b = detail.brand_profile;
  const p = detail.creator_profile;
  const ig = detail.instagram;
  if (!b && !p && !ig) return null;
  const dash = <span className="font-normal text-muted">{c.dash}</span>;
  const money = (paisa: number | null) => (paisa === null ? c.dash : formatPkr(paisa));

  return (
    <Panel title={all.admin.user.profileTitle} className="@container">
      <dl className="grid gap-x-6 divide-y divide-line @lg:grid-cols-2 @lg:divide-y-0 @4xl:grid-cols-3">
        {b && (
          <>
            <Field label={t.brandName}>{b.brand_name}</Field>
            <Field label={t.website}>
              {safeExternalHref(b.website) ? (
                <a href={safeExternalHref(b.website) ?? undefined} target="_blank" rel="noopener noreferrer" className="underline-offset-4 hover:underline">
                  {b.website}
                </a>
              ) : (
                dash
              )}
            </Field>
            <Field label={t.instagram}>{b.instagram_handle ? `@${b.instagram_handle}` : dash}</Field>
            <Field label={t.city}>{keyLabel(b.city, options.data?.cities, lang) ?? dash}</Field>
            <Field label={t.industry}>{keyLabel(b.industry, options.data?.industries, lang) ?? dash}</Field>
          </>
        )}
        {p && (
          <>
            <Field label={t.displayName}>{p.display_name}</Field>
            <Field label={t.niche}>{keyLabel(p.niche, options.data?.niches, lang) ?? dash}</Field>
            <Field label={t.city}>{keyLabel(p.city, options.data?.cities, lang) ?? dash}</Field>
            <Field label={t.paidOnly}>{p.paid_only ? t.yes : t.no}</Field>
            <Field label={t.realness}>{p.realness === null ? dash : <span className="font-mono">{p.realness}</span>}</Field>
            <Field label={t.engagement}>{p.engagement_rate === null ? dash : <span className="font-mono">{formatPercent(p.engagement_rate)}</span>}</Field>
            <Field label={t.rates}>
              <span className="font-mono text-sm">
                {money(p.rate_reel_paisa)} / {money(p.rate_story_paisa)} / {money(p.rate_post_paisa)}
              </span>
            </Field>
            <Field label={t.onboarded}>
              {p.onboarded_at ? <span className="font-mono">{formatKarachiDate(p.onboarded_at)}</span> : <span className="text-muted">{t.notOnboarded}</span>}
            </Field>
          </>
        )}
        {ig && (
          <>
            <Field label={t.followers}>
              <span className="font-mono">{formatCount(ig.followers_count)}</span>
            </Field>
            <Field label={t.lastSync}>
              {ig.last_synced_at ? <When iso={ig.last_synced_at} inline /> : dash}
              {ig.sync_error && <span className="mt-0.5 block text-xs font-medium text-danger">{fmt("{label}: {error}", { label: t.syncError, error: ig.sync_error })}</span>}
            </Field>
          </>
        )}
      </dl>
      {(b?.about || p?.bio) && (
        <div className="mt-3 border-t border-line pt-3">
          <p className="text-xs font-medium text-muted">{t.about}</p>
          <p className="mt-1 max-w-[65ch] whitespace-pre-line text-sm leading-relaxed [overflow-wrap:anywhere]">{b?.about ?? p?.bio}</p>
        </div>
      )}
    </Panel>
  );
}

function DealsPanel({ detail }: { detail: AdminUserDetail }) {
  const t = usePrefs().t.admin.user;
  const d = detail.deal_counts;
  const cells: { label: string; n: number; alert?: boolean; href: string }[] = [
    { label: t.deals.total, n: d.total, href: "" },
    { label: t.deals.offers, n: d.offers, href: "&status=offered" },
    { label: t.deals.active, n: d.active, href: "" },
    { label: t.deals.completed, n: d.completed, href: "&status=completed" },
    { label: t.deals.disputed, n: d.disputed, alert: true, href: "&status=disputed" },
    { label: t.deals.closed, n: d.closed, href: "" },
  ];
  const base = `/admin/deals?user=${detail.user.id}`;
  return (
    <Panel title={t.dealsTitle} className="@container">
      <dl className="grid grid-cols-2 overflow-hidden rounded-2xl border-2 border-line @md:grid-cols-3 @2xl:grid-cols-6">
        {cells.map((cell) => (
          <div key={cell.label} className={cn("border-b-2 border-r-2 border-line px-4 py-3 -mb-0.5 -mr-0.5", cell.alert && cell.n > 0 && "bg-pink text-ink")}>
            <dt className={cn("text-xs font-medium", cell.alert && cell.n > 0 ? "text-ink" : "text-muted")}>{cell.label}</dt>
            <dd className="mt-0.5 font-mono text-xl font-semibold tabular-nums">
              {cell.href ? (
                <Link href={`${base}${cell.href}`} className="underline-offset-4 hover:underline">
                  {formatCount(cell.n)}
                </Link>
              ) : (
                formatCount(cell.n)
              )}
            </dd>
          </div>
        ))}
      </dl>
      {d.total > 0 && (
        <Link href={base} className="mt-3 inline-flex min-h-11 items-center gap-1 text-sm font-semibold text-accent-text underline-offset-4 hover:underline">
          {t.dealsLink} <ArrowRight className="size-3.5" aria-hidden />
        </Link>
      )}
    </Panel>
  );
}

function ReportList({ reports, onDone }: { reports: AdminUserDetail["reports_against"]; onDone: (message: string) => void }) {
  const t = usePrefs().t.admin.user;
  if (!reports.length) return <p className="text-sm text-muted">{t.reportsNone}</p>;
  return (
    <ul className="-my-4 divide-y-2 divide-line">
      {reports.map((r) => (
        <li key={r.id}>
          <ReportItem report={r} onDone={onDone} />
        </li>
      ))}
    </ul>
  );
}
