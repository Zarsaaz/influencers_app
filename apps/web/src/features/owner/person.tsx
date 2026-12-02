"use client";

import { useQueryClient } from "@tanstack/react-query";
import {
  ArrowLeft,
  ArrowUpRight,
  AtSign,
  BadgeCheck,
  BadgeX,
  Ban,
  Banknote,
  Flag,
  Handshake,
  History,
  Info,
  Mail,
  MailCheck,
  MailX,
  MessagesSquare,
  RotateCcw,
  Send,
  ShieldCheck,
  Star,
  Trash2,
  UserRound,
  type LucideIcon,
} from "lucide-react";
import Link from "next/link";
import { useState, type ReactNode } from "react";
import { EmptyState } from "@/components/app/page-parts";
import { usePrefs } from "@/components/providers";
import { buttonClasses } from "@/components/ui/button";
import {
  AccountStatusChip,
  AdminTable,
  BadgeChip,
  EmailChip,
  FilterTabs,
  PagedBody,
  pageOf,
  pick,
  ReasonChip,
  ReportStatusChip,
  RoleChip,
  ShortId,
  td,
  th,
  useToast,
  useUrlParams,
  When,
} from "@/features/admin/parts";
import { productName, StatusChip as OrderStatusChip } from "@/features/billing/labels";
import { DealStatusChip } from "@/features/deals/labels";
import { useOptions } from "@/features/creator/api";
import { Avatar } from "@/features/creator/avatar";
import { instagramUrl } from "@/features/creator/instagram-card";
import { keyLabel } from "@/features/creator/labels";
import { fmt } from "@/i18n/format";
import { fmtNode } from "@/i18n/format-node";
import { hasCode } from "@/lib/api/problem";
import type {
  AdminReport,
  PlatformOwnerMessage,
  PlatformPersonDetail,
  PlatformPersonEvent,
  UserRef,
} from "@/lib/api/types";
import { cn } from "@/lib/cn";
import { formatPkr } from "@/lib/money";
import { formatCompact, formatCount, formatKarachiDate } from "@/lib/numbers";
import { ownerKeys, usePerson, usePersonActivity, usePersonDeals, usePersonMessages } from "./api";
import { personHref, RatingCell } from "./people";
import { BadgeDialog, DeleteDialog, MessageDialog, SuspendDialog, UnsuspendDialog } from "./person-dialogs";
import { LoadFailed, LoadMore, Metric, MetricStrip, RefreshButton, Section } from "./parts";

const TABS = ["activity", "deals", "reports", "messages", "profile"] as const;
type Tab = (typeof TABS)[number];
type DialogName = "message" | "suspend" | "unsuspend" | "verify" | "unverify" | "delete";

function BackLink() {
  const t = usePrefs().t.owner.person;
  return (
    <Link
      href="/owner/people"
      className="tap-target relative mb-5 inline-flex h-10 items-center gap-2 rounded-full pr-3 text-sm font-semibold text-muted transition-colors hover:text-fg"
    >
      <ArrowLeft className="size-4" aria-hidden /> {t.back}
    </Link>
  );
}

/** A brand or creator in the people list: name to their owner page, @username or email below. */
export function PersonLink({ user }: { user: UserRef }) {
  const { t: all } = usePrefs();
  const linkable = user.role === "brand" || user.role === "creator";
  const name = user.deleted ? all.admin.common.deletedAccount : user.display;
  const secondary = user.deleted ? null : user.username && user.username !== user.display ? `@${user.username}` : null;
  return (
    <span className="min-w-0">
      {linkable ? (
        <Link
          href={personHref(user.id)}
          className={cn(
            "font-semibold underline-offset-4 hover:underline [overflow-wrap:anywhere]",
            user.deleted && "text-muted line-through decoration-1",
          )}
        >
          {name}
        </Link>
      ) : (
        <span className="font-semibold">{name}</span>
      )}
      {secondary && <span className="block truncate text-xs text-muted">{secondary}</span>}
    </span>
  );
}

/**
 * /owner/people/[id]: one brand or creator. Header (who, chips, actions), key numbers, then tabs for
 * the activity timeline, deals, reports, the owner's messages and the profile. Refreshes at most once
 * a minute while visible; every action refetches the console.
 */
export function OwnerPerson({ id }: { id: string }) {
  const { t: all } = usePrefs();
  const t = all.owner.person;
  const query = usePerson(id);
  const url = useUrlParams();
  const tab = pick<Tab>(url.get("tab"), TABS, "activity");
  const [dialog, setDialog] = useState<DialogName | null>(null);
  const toast = useToast();

  if (query.isPending) {
    return (
      <>
        <BackLink />
        <div className="box rounded-[32px] p-6 motion-safe:animate-pulse" aria-busy="true">
          <p className="sr-only" role="status">
            {all.common.loading}
          </p>
          <div className="flex items-center gap-4" aria-hidden>
            <span className="size-16 rounded-full bg-surface-2" />
            <span className="h-6 w-48 rounded-full bg-surface-2" />
          </div>
        </div>
      </>
    );
  }
  if (query.isError && hasCode(query.error, "not_found")) {
    return (
      <>
        <BackLink />
        <EmptyState icon={<UserRound />} titleAs="h1" title={t.notFound} body={t.notFoundBody} />
      </>
    );
  }
  if (query.isError || !query.data) {
    return (
      <>
        <BackLink />
        <LoadFailed onRetry={() => query.refetch()} />
      </>
    );
  }

  const detail = query.data;
  const name = detail.person.display;
  const done = (message: string) => {
    setDialog(null);
    toast.show(message);
  };
  const target = { id, name };

  return (
    <>
      <BackLink />
      <PersonHeader detail={detail} onAction={setDialog} />
      <PersonMetrics detail={detail} />
      <div className="mt-8">
        <FilterTabs
          label={t.tabsLabel}
          value={tab}
          options={TABS.map((k) => ({
            value: k,
            label: t.tabs[k] ?? k,
            count:
              k === "deals"
                ? detail.deals.total
                : k === "reports"
                  ? detail.reports.against_total + detail.reports.by_total
                  : k === "messages"
                    ? detail.messages.total
                    : null,
            alert: k === "reports" && detail.reports.open_against > 0,
          }))}
          onChange={(k) => url.set({ tab: k === "activity" ? null : k, page: null })}
        />
      </div>
      <div className="mt-6">
        {tab === "activity" && <ActivityPane id={id} />}
        {tab === "deals" && <DealsPane id={id} />}
        {tab === "reports" && <ReportsPane detail={detail} />}
        {tab === "messages" && <MessagesPane id={id} canMessage={detail.actions.message} onSend={() => setDialog("message")} />}
        {tab === "profile" && <ProfilePane detail={detail} />}
      </div>

      {dialog === "message" && (
        <MessageDialog person={detail} onClose={() => setDialog(null)} onDone={done} />
      )}
      {dialog === "suspend" && <SuspendDialog user={target} onClose={() => setDialog(null)} onDone={done} />}
      {dialog === "unsuspend" && <UnsuspendDialog user={target} onClose={() => setDialog(null)} onDone={done} />}
      {(dialog === "verify" || dialog === "unverify") && (
        <BadgeDialog user={target} verified={dialog === "verify"} onClose={() => setDialog(null)} onDone={done} />
      )}
      {dialog === "delete" && (
        <DeleteDialog
          user={target}
          openDeals={detail.deals.open}
          onClose={() => setDialog(null)}
          onDone={done}
          onSuspendInstead={detail.actions.suspend ? () => setDialog("suspend") : undefined}
        />
      )}
      {toast.node}
    </>
  );
}

/* ------------------------------------------------------------------ header */

function PersonHeader({ detail, onAction }: { detail: PlatformPersonDetail; onAction: (name: DialogName) => void }) {
  const { t: all } = usePrefs();
  const t = all.owner.person;
  const p = detail.person;
  const a = detail.actions;
  const brand = p.role === "brand";
  const suspended = p.status === "suspended" && !p.deleted;

  return (
    <header className="box @container rounded-[32px] p-5 md:p-7">
      <div className="flex flex-col gap-6 @3xl:flex-row @3xl:items-start @3xl:justify-between">
        <div className="flex min-w-0 items-start gap-4">
          <Avatar
            src={p.deleted ? null : (detail.instagram?.profile_picture_url ?? p.profile_picture_url)}
            name={p.display}
            className={cn("size-16 text-2xl @xl:size-20 @xl:text-3xl", brand && "bg-chai")}
          />
          <div className="min-w-0">
            <h1
              className={cn(
                "font-display text-3xl font-extrabold leading-[1.05] tracking-[-0.04em] [overflow-wrap:anywhere] md:text-4xl",
                p.deleted && "text-muted",
              )}
            >
              {p.display}
            </h1>
            <div className="mt-2 flex flex-wrap items-center gap-2">
              <RoleChip role={p.role} />
              <AccountStatusChip status={p.status} deleted={p.deleted} />
              {!p.deleted &&
                (p.email ? (
                  <EmailChip verified={p.email_verified} />
                ) : (
                  <span className="inline-flex h-7 items-center gap-1.5 whitespace-nowrap rounded-full border-2 border-dashed border-line px-2.5 text-xs font-semibold text-muted">
                    <MailX className="size-3.5 shrink-0" aria-hidden /> {t.noEmail}
                  </span>
                ))}
              {brand && !p.deleted && <BadgeChip verified={p.verified_brand} />}
            </div>
            <ul className="mt-3 space-y-1 text-sm">
              {p.email && (
                <li className="flex flex-wrap items-center gap-x-2">
                  <Mail className="size-4 shrink-0 text-muted" aria-hidden />
                  <span className="[overflow-wrap:anywhere]">{p.email}</span>
                </li>
              )}
              {p.username && !p.deleted && (
                <li>
                  <a
                    href={instagramUrl(p.username)}
                    target="_blank"
                    rel="noopener noreferrer"
                    className="inline-flex items-center gap-1 underline-offset-4 hover:underline"
                  >
                    <AtSign className="size-4 text-muted" aria-hidden /> {p.username}
                  </a>
                </li>
              )}
              <li className="flex flex-wrap items-center gap-x-3 text-muted">
                <span>{fmtNode(t.joined, { date: <span className="font-mono">{formatKarachiDate(p.created_at)}</span> })}</span>
                <span>
                  {p.last_login_at
                    ? fmtNode(t.lastLogin, { date: <span className="font-mono">{formatKarachiDate(p.last_login_at)}</span> })
                    : t.neverLoggedIn}
                </span>
                {p.last_active_at && (
                  <span>{fmtNode(t.lastActive, { date: <span className="font-mono">{formatKarachiDate(p.last_active_at)}</span> })}</span>
                )}
                <ShortId id={p.id} />
              </li>
            </ul>
          </div>
        </div>

        {!p.deleted && (
          <div role="group" aria-label={t.actions} className="flex shrink-0 flex-wrap gap-2 @3xl:max-w-[20rem] @3xl:justify-end">
            <button type="button" onClick={() => onAction("message")} className={buttonClasses("volt", "sm")}>
              <Send className="size-4" aria-hidden /> {a.message_by_email ? t.sendEmail : t.sendMessage}
            </button>
            {a.verify && (
              <button type="button" onClick={() => onAction("verify")} className={buttonClasses("outline", "sm")}>
                <BadgeCheck className="size-4" aria-hidden /> {t.verify}
              </button>
            )}
            {a.unverify && (
              <button type="button" onClick={() => onAction("unverify")} className={buttonClasses("outline", "sm")}>
                <BadgeX className="size-4" aria-hidden /> {t.unverify}
              </button>
            )}
            {a.unsuspend && (
              <button type="button" onClick={() => onAction("unsuspend")} className={buttonClasses("outline", "sm")}>
                <RotateCcw className="size-4" aria-hidden /> {t.unsuspend}
              </button>
            )}
            {a.suspend && (
              <button
                type="button"
                onClick={() => onAction("suspend")}
                className={buttonClasses("outline", "sm", "border-danger text-danger dark:border-danger")}
              >
                <Ban className="size-4" aria-hidden /> {t.suspend}
              </button>
            )}
            <button
              type="button"
              onClick={() => onAction("delete")}
              className={buttonClasses("ghost", "sm", "text-danger")}
            >
              <Trash2 className="size-4" aria-hidden /> {t.delete}
            </button>
          </div>
        )}
      </div>

      {!p.deleted && (
        <p className="mt-5 flex gap-2 text-sm leading-relaxed text-muted">
          <Info className="mt-0.5 size-4 shrink-0" aria-hidden />
          {t.verifyHelp}
        </p>
      )}

      {suspended && (
        <div role="status" className="mt-5 flex gap-3 rounded-2xl border-2 border-ink bg-pink p-4 text-sm text-ink">
          <Ban className="mt-0.5 size-[18px] shrink-0" aria-hidden />
          <div className="min-w-0 leading-relaxed">
            <p className="font-display text-base font-bold leading-tight tracking-tight">{t.suspendedTitle}</p>
            {p.suspended_reason && <p className="mt-1 font-semibold [overflow-wrap:anywhere]">{fmt(t.reason, { reason: p.suspended_reason })}</p>}
          </div>
        </div>
      )}
      {p.deleted && (
        <div role="status" className="mt-5 flex gap-3 rounded-2xl border-2 border-line bg-surface-2 p-4 text-sm">
          <Trash2 className="mt-0.5 size-[18px] shrink-0 text-muted" aria-hidden />
          <div className="min-w-0 leading-relaxed">
            <p className="font-display text-base font-bold leading-tight tracking-tight">{t.deletedTitle}</p>
            <p className="mt-1 text-muted">{t.deletedBody}</p>
          </div>
        </div>
      )}
    </header>
  );
}

function PersonMetrics({ detail }: { detail: PlatformPersonDetail }) {
  const t = usePrefs().t.owner.person.metrics;
  const p = detail.person;
  const rating = detail.rating.summary;
  return (
    <div className="mt-6">
      <MetricStrip cells={4}>
        <Metric
          label={t.rating}
          value={rating.average === null || rating.average === undefined ? "-" : rating.average.toFixed(1)}
          sub={rating.count ? fmt(t.ratingSub, { n: formatCount(rating.count) }) : t.noRating}
        />
        <Metric label={t.deals} value={formatCount(detail.deals.total)} sub={fmt(t.dealsSub, { n: formatCount(detail.deals.open) })} />
        <Metric
          label={t.reports}
          value={<span className={detail.reports.open_against > 0 ? "text-danger" : undefined}>{formatCount(detail.reports.open_against)}</span>}
          sub={fmt(t.reportsSub, { total: formatCount(detail.reports.against_total), by: formatCount(detail.reports.by_total) })}
        />
        {p.role === "brand" ? (
          <Metric label={t.sparks} value={formatCount(p.sparks ?? 0)} sub={t.sparksSub} />
        ) : (
          <Metric
            label={t.followers}
            value={detail.instagram ? formatCompact(detail.instagram.followers_count) : "-"}
            sub={t.followersSub}
          />
        )}
      </MetricStrip>
    </div>
  );
}

/* ------------------------------------------------------------------ activity */

const EVENT_ICON: Record<string, LucideIcon> = {
  account: UserRound,
  deal: Handshake,
  message: MessagesSquare,
  review: Star,
  order: Banknote,
  report: Flag,
  moderation: ShieldCheck,
  owner_message: Mail,
};

function ActivityPane({ id }: { id: string }) {
  const t = usePrefs().t.owner.person;
  const query = usePersonActivity(id);
  const queryClient = useQueryClient();
  const items = query.data?.pages.flatMap((p) => p.items) ?? [];

  return (
    <Section
      title={t.tabs.activity ?? "Activity"}
      aside={
        <RefreshButton
          busy={query.isFetching && !query.isFetchingNextPage}
          onClick={() => queryClient.resetQueries({ queryKey: ownerKeys.personActivity(id) })}
        />
      }
    >
      {query.isPending ? (
        <ul className="divide-y divide-line" aria-hidden>
          {Array.from({ length: 5 }, (_, i) => (
            <li key={i} className="flex items-center gap-4 py-3.5 motion-safe:animate-pulse">
              <span className="size-9 shrink-0 rounded-full bg-surface-2" />
              <span className="h-3.5 flex-1 rounded-full bg-surface-2" />
            </li>
          ))}
        </ul>
      ) : query.isError && !items.length ? (
        <LoadFailed onRetry={() => query.refetch()} />
      ) : items.length === 0 ? (
        <EmptyState icon={<History />} title={t.activityNone} body={t.activityNoneBody} />
      ) : (
        <>
          <ol className="divide-y divide-line">
            {items.map((item, i) => (
              <EventRow key={`${item.at}-${item.kind}-${i}`} item={item} />
            ))}
          </ol>
          <LoadMore hasMore={Boolean(query.hasNextPage)} loading={query.isFetchingNextPage} onMore={() => query.fetchNextPage()} />
        </>
      )}
    </Section>
  );
}

function EventRow({ item }: { item: PlatformPersonEvent }) {
  const t = usePrefs().t.owner.person;
  const Icon = EVENT_ICON[item.kind] ?? History;
  const link = item.link && item.link.startsWith("/owner/") ? item.link : null;
  const loud = item.kind === "moderation" || item.kind === "owner_message" || (item.kind === "report" && item.action === "received");
  return (
    <li className="flex items-start gap-3 py-3">
      <span
        className={cn(
          "mt-0.5 grid size-9 shrink-0 place-items-center rounded-full",
          loud ? "border-2 border-ink bg-chai text-ink" : "bg-surface-2 text-fg",
        )}
        aria-hidden
      >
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

/* ------------------------------------------------------------------ deals */

function DealsPane({ id }: { id: string }) {
  const { t: all } = usePrefs();
  const t = all.owner.person;
  const url = useUrlParams();
  const page = pageOf(url.get("page"));
  const deals = usePersonDeals(id, page);
  return (
    <section className="box min-w-0 rounded-3xl p-5 md:p-6">
      <PagedBody
        query={deals}
        onPage={(p) => url.set({ page: p }, "push")}
        empty={<EmptyState icon={<Handshake />} title={t.dealsNone} body={t.dealsNoneBody} />}
      >
        {(data) => (
          <AdminTable
            caption={t.dealsCaption}
            minWidth="min-w-[56rem]"
            head={
              <>
                <th scope="col" className={th}>{t.dealCols.deal}</th>
                <th scope="col" className={th}>{t.dealCols.side}</th>
                <th scope="col" className={th}>{t.dealCols.with}</th>
                <th scope="col" className={th}>{t.dealCols.status}</th>
                <th scope="col" className={cn(th, "text-right")}>{t.dealCols.amount}</th>
                <th scope="col" className={cn(th, "text-right")}>
                  <span title={t.chatHint}>{t.dealCols.chat}</span>
                </th>
                <th scope="col" className={th}>{t.dealCols.updated}</th>
              </>
            }
          >
            {data.items.map((d) => (
              <tr key={d.id}>
                <td className={cn(td, "max-w-[16rem] font-semibold [overflow-wrap:anywhere]")}>{d.title}</td>
                <td className={cn(td, "whitespace-nowrap")}>{t.sides[d.side] ?? d.side}</td>
                <td className={cn(td, "max-w-[12rem]")}>
                  <PersonLink user={d.counterpart} />
                </td>
                <td className={td}>
                  <DealStatusChip status={d.status} />
                </td>
                <td className={cn(td, "whitespace-nowrap text-right font-mono tabular-nums")}>
                  {d.amount_paisa === null || d.amount_paisa === undefined ? t.barter : formatPkr(d.amount_paisa)}
                </td>
                <td className={cn(td, "whitespace-nowrap text-right font-mono tabular-nums")} title={t.chatHint}>
                  {fmt(t.chat, { sent: formatCount(d.messages_sent), total: formatCount(d.messages) })}
                </td>
                <td className={cn(td, "text-xs")}>
                  <When iso={d.updated_at} />
                </td>
              </tr>
            ))}
          </AdminTable>
        )}
      </PagedBody>
    </section>
  );
}

/* ------------------------------------------------------------------ reports */

function ReportsPane({ detail }: { detail: PlatformPersonDetail }) {
  const t = usePrefs().t.owner.person;
  return (
    <div className="grid gap-6 lg:grid-cols-2">
      <Section title={t.against} aside={<span className="font-mono">{formatCount(detail.reports.against_total)}</span>}>
        <ReportList reports={detail.reports.against} other={(r) => r.reporter} template={t.reportedBy} />
      </Section>
      <Section title={t.by} aside={<span className="font-mono">{formatCount(detail.reports.by_total)}</span>}>
        <ReportList reports={detail.reports.by} other={(r) => r.target} template={t.reportedAbout} />
      </Section>
    </div>
  );
}

function ReportList({
  reports,
  other,
  template,
}: {
  reports: AdminReport[];
  other: (report: AdminReport) => UserRef;
  template: string;
}) {
  const t = usePrefs().t.owner.person;
  if (reports.length === 0) return <p className="text-sm text-muted">{t.reportsNone}</p>;
  return (
    <ul className="divide-y divide-line">
      {reports.map((r) => (
        <li key={r.id} className="py-3 first:pt-0">
          <div className="flex flex-wrap items-center gap-2">
            <ReasonChip reason={r.reason} />
            <ReportStatusChip status={r.status} />
            <span className="ml-auto text-xs text-muted">
              <When iso={r.created_at} inline />
            </span>
          </div>
          <p className="mt-2 text-sm">{fmtNode(template, { name: <PersonLink user={other(r)} /> })}</p>
          {r.deal && <p className="mt-1 text-xs text-muted [overflow-wrap:anywhere]">{fmt(t.onDeal, { title: r.deal.title })}</p>}
          <p className="mt-2 whitespace-pre-line text-sm leading-relaxed [overflow-wrap:anywhere]">{r.details}</p>
        </li>
      ))}
    </ul>
  );
}

/* ------------------------------------------------------------------ messages */

function MessagesPane({ id, canMessage, onSend }: { id: string; canMessage: boolean; onSend: () => void }) {
  const t = usePrefs().t.owner.person;
  const url = useUrlParams();
  const page = pageOf(url.get("page"));
  const messages = usePersonMessages(id, page);
  return (
    <section className="box min-w-0 rounded-3xl p-5 md:p-6">
      <PagedBody
        query={messages}
        onPage={(p) => url.set({ page: p }, "push")}
        empty={
          <EmptyState
            icon={<Mail />}
            title={t.messagesNone}
            body={t.messagesNoneBody}
            action={
              canMessage ? (
                <button type="button" onClick={onSend} className={buttonClasses("volt", "sm")}>
                  <Send className="size-4" aria-hidden /> {t.sendMessage}
                </button>
              ) : undefined
            }
          />
        }
      >
        {(data) => (
          <ol className="divide-y divide-line">
            {data.items.map((m) => (
              <MessageRow key={m.id} message={m} />
            ))}
          </ol>
        )}
      </PagedBody>
    </section>
  );
}

const KIND_TONE: Record<string, string> = {
  info: "border-line text-fg",
  warning: "border-ink bg-chai text-ink",
  final_warning: "border-ink bg-pink text-ink",
};

function MessageRow({ message: m }: { message: PlatformOwnerMessage }) {
  const t = usePrefs().t.owner.person;
  const delivery: { icon: LucideIcon; text: string; tone: string } = m.delivered
    ? { icon: MailCheck, text: fmt(t.emailedTo, { email: m.sent_to_email ?? "" }), tone: "text-fg" }
    : m.error && m.error !== "no verified email"
      ? { icon: MailX, text: fmt(t.emailFailed, { error: m.error }), tone: "text-danger" }
      : { icon: MailX, text: t.inAppOnly, tone: "text-muted" };
  return (
    <li className="py-4 first:pt-0">
      <div className="flex flex-wrap items-center gap-2">
        <span
          className={cn(
            "inline-flex h-7 items-center whitespace-nowrap rounded-full border-2 px-2.5 text-xs font-semibold",
            KIND_TONE[m.kind] ?? KIND_TONE.info,
          )}
        >
          {t.messageKinds[m.kind] ?? m.kind}
        </span>
        <span className={cn("inline-flex items-center gap-1.5 text-xs font-semibold", delivery.tone)}>
          <delivery.icon className="size-3.5 shrink-0" aria-hidden />
          <span className="[overflow-wrap:anywhere]">{delivery.text}</span>
        </span>
        <span className="ml-auto text-xs text-muted">
          <When iso={m.created_at} inline />
        </span>
      </div>
      <p className="mt-2 font-semibold [overflow-wrap:anywhere]">{m.subject}</p>
      <details className="group mt-1">
        <summary className="cursor-pointer text-sm text-muted [overflow-wrap:anywhere] group-open:hidden">
          {m.body.length > 140 ? `${m.body.slice(0, 140).trimEnd()}…` : m.body}
        </summary>
        <p className="whitespace-pre-line text-sm leading-relaxed [overflow-wrap:anywhere]">{m.body}</p>
      </details>
    </li>
  );
}

/* ------------------------------------------------------------------ profile */

function Field({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="flex min-h-10 items-baseline justify-between gap-4 py-1.5">
      <dt className="shrink-0 text-muted">{label}</dt>
      <dd className="min-w-0 text-right font-semibold [overflow-wrap:anywhere]">{children}</dd>
    </div>
  );
}

function ProfilePane({ detail }: { detail: PlatformPersonDetail }) {
  const { t: all, lang } = usePrefs();
  const t = all.owner.person;
  const options = useOptions(null);
  const dash = all.owner.common.dash;
  const b = detail.brand_profile;
  const c = detail.creator_profile;
  const ig = detail.instagram;
  const orders = detail.orders;

  return (
    <div className="grid gap-6 lg:grid-cols-2">
      <Section title={t.profileTitle}>
        <dl className="divide-y divide-line text-sm">
          {b && (
            <>
              <Field label={t.brandName}>{b.brand_name}</Field>
              <Field label={t.website}>{b.website ?? dash}</Field>
              <Field label={t.igHandle}>{b.instagram_handle ? `@${b.instagram_handle}` : dash}</Field>
              <Field label={t.city}>{keyLabel(b.city, options.data?.cities, lang) ?? dash}</Field>
              <Field label={t.industry}>{keyLabel(b.industry, options.data?.industries, lang) ?? dash}</Field>
            </>
          )}
          {c && (
            <>
              <Field label={t.niche}>{keyLabel(c.niche, options.data?.niches, lang) ?? dash}</Field>
              <Field label={t.city}>{keyLabel(c.city, options.data?.cities, lang) ?? dash}</Field>
              <Field label={t.paidOnly}>{c.paid_only ? t.yes : t.no}</Field>
              <Field label={t.realness}>
                <span className="font-mono">{c.realness ?? dash}</span>
              </Field>
              <Field label={t.engagement}>
                <span className="font-mono">{c.engagement_rate === null ? dash : `${c.engagement_rate}%`}</span>
              </Field>
            </>
          )}
          <Field label={t.passes}>
            {detail.passes.length === 0
              ? t.noPasses
              : detail.passes.map((pass) => (
                  <span key={pass.id} className="block">
                    {all.billing.passNames[pass.kind] ?? pass.kind}{" "}
                    <span className="font-normal text-muted">{fmt(t.passEnds, { date: formatKarachiDate(pass.ends_at) })}</span>
                  </span>
                ))}
          </Field>
        </dl>
        {(b?.about || c?.bio) && <p className="mt-4 whitespace-pre-line text-sm leading-relaxed text-muted">{b?.about ?? c?.bio}</p>}
      </Section>

      {ig && (
        <Section title={t.instagram}>
          <dl className="divide-y divide-line text-sm">
            <Field label={t.followers}>
              <span className="font-mono">{formatCount(ig.followers_count)}</span>
            </Field>
            <Field label={t.following}>
              <span className="font-mono">{formatCount(ig.follows_count)}</span>
            </Field>
            <Field label={t.posts}>
              <span className="font-mono">{formatCount(ig.media_count)}</span>
            </Field>
            <Field label={t.synced}>
              <When iso={ig.last_synced_at} inline />
            </Field>
          </dl>
          {ig.sync_error && <p className="mt-3 text-sm text-danger">{fmt(t.syncError, { error: ig.sync_error })}</p>}
        </Section>
      )}

      <Section title={t.reviews} aside={<RatingCell rating={detail.rating.summary} />}>
        {detail.rating.recent.length === 0 ? (
          <p className="text-sm text-muted">{t.reviewsNone}</p>
        ) : (
          <ul className="divide-y divide-line">
            {detail.rating.recent.map((r) => (
              <li key={r.id} className="py-3 first:pt-0">
                <div className="flex items-center gap-2">
                  <span className="inline-flex items-center gap-1 font-mono font-semibold tabular-nums">
                    <Star className={cn("size-3.5", r.rating < 3 ? "text-danger" : "text-muted")} aria-hidden /> {r.rating}/5
                  </span>
                  <span className="ml-auto text-xs text-muted">
                    <When iso={r.created_at} inline />
                  </span>
                </div>
                <p className="mt-1 text-sm text-muted">
                  {fmtNode(t.reviewFrom, { name: <PersonLink user={r.reviewer} />, title: r.deal_title })}
                </p>
                {r.comment && <p className="mt-1 text-sm leading-relaxed [overflow-wrap:anywhere]">{r.comment}</p>}
              </li>
            ))}
          </ul>
        )}
      </Section>

      <Section
        title={t.orders}
        aside={fmt(t.ordersLine, { paid: formatCount(orders.paid), failed: formatCount(orders.failed), pending: formatCount(orders.pending) })}
      >
        {orders.recent.length === 0 ? (
          <p className="text-sm text-muted">{t.ordersNone}</p>
        ) : (
          <ul className="divide-y divide-line text-sm">
            {orders.recent.map((o) => (
              <li key={o.id} className="flex flex-wrap items-center gap-x-3 gap-y-1 py-2.5 first:pt-0">
                <span className="font-semibold">{productName(o.product, options.data?.products ?? [], lang)}</span>
                <OrderStatusChip status={o.status} />
                <span className="ml-auto font-mono tabular-nums">{formatPkr(o.amount_paisa)}</span>
                <span className="w-full text-xs text-muted">
                  <When iso={o.paid_at ?? o.created_at} inline />
                </span>
              </li>
            ))}
          </ul>
        )}
      </Section>
    </div>
  );
}
