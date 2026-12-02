"use client";

import { ArrowRight, CircleCheck, CircleX, Flag, Handshake } from "lucide-react";
import Link from "next/link";
import { useState } from "react";
import { EmptyState, PageHeader } from "@/components/app/page-parts";
import { usePrefs } from "@/components/providers";
import { buttonClasses } from "@/components/ui/button";
import { TextAreaField } from "@/components/ui/field";
import { DealStatusChip } from "@/features/deals/labels";
import { fmtNode } from "@/i18n/format-node";
import { fieldErrors, hasCode } from "@/lib/api/problem";
import type { AdminReport, ReportOutcome, ReportStatus, UserRef } from "@/lib/api/types";
import { cn } from "@/lib/cn";
import { formatKarachiDate } from "@/lib/numbers";
import { useAdminReports, useAdminStats, useResolveReport } from "./api";
import { AdminDialog } from "./dialog";
import { FilterTabs, PagedBody, ReasonChip, ReportStatusChip, ShortId, pageOf, pick, useToast, useUrlParams, userHref } from "./parts";
import { LIMITS, adminProblem, textError } from "./user-actions";

const TABS: ReportStatus[] = ["open", "resolved", "dismissed"];

/** /admin/reports (SPEC §9 `GET /admin/reports?status`): the queue by status, each closed with a note. */
export function AdminReportsView() {
  const { t: all } = usePrefs();
  const t = all.admin.reports;
  const { get, set } = useUrlParams();
  const status = pick(get("status"), TABS, "open");
  const page = pageOf(get("page"));
  const reports = useAdminReports(status, page);
  const stats = useAdminStats();
  const toast = useToast();

  return (
    <>
      <PageHeader title={t.title} sub={t.sub} />
      <section className="box @container rounded-3xl p-5 md:p-6">
        <FilterTabs<ReportStatus>
          label={t.tabsLabel}
          value={status}
          onChange={(v) => set({ status: v === "open" ? null : v }, "push")}
          options={TABS.map((v) => ({
            value: v,
            label: t.tabs[v] ?? v,
            count: v === "open" ? (stats.data?.reports.open ?? null) : null,
            alert: v === "open",
          }))}
        />
        <div className="mt-4">
          <PagedBody
            query={reports}
            onPage={(p) => set({ page: p }, "push")}
            empty={
              <EmptyState
                icon={<Flag />}
                title={status === "open" ? t.emptyOpenTitle : t.emptyClosedTitle}
                body={status === "open" ? t.emptyOpenBody : t.emptyClosedBody}
              />
            }
          >
            {(data) => (
              <ul className="divide-y-2 divide-line">
                {data.items.map((r) => (
                  <li key={r.id}>
                    <ReportItem report={r} onDone={toast.show} />
                  </li>
                ))}
              </ul>
            )}
          </PagedBody>
        </div>
      </section>
      {toast.node}
    </>
  );
}

function PartyLink({ user }: { user: UserRef }) {
  const c = usePrefs().t.admin.common;
  return (
    <Link
      href={userHref(user.id)}
      className={cn("font-semibold underline-offset-4 hover:underline [overflow-wrap:anywhere]", user.deleted && "text-muted")}
    >
      {user.deleted ? c.deletedAccount : user.display}
      <span className="ml-1 text-xs font-normal text-muted">({c.roles[user.role] ?? user.role})</span>
    </Link>
  );
}

/**
 * One report: who reported whom (both linked to their admin pages), the reason, the deal it's about,
 * the details (long ones fold), and either the Resolve / Dismiss buttons or how it was closed.
 * `compact` drops the action buttons (user and deal pages list reports for context).
 */
export function ReportItem({
  report: r,
  onDone,
  compact = false,
}: {
  report: AdminReport;
  onDone?: (message: string) => void;
  compact?: boolean;
}) {
  const { t: all } = usePrefs();
  const t = all.admin.reports;
  const [expanded, setExpanded] = useState(false);
  const [acting, setActing] = useState<"resolved" | "dismissed" | null>(null);
  const long = r.details.length > 280 || r.details.split("\n").length > 4;

  return (
    <article className={cn("@container flex flex-col gap-4 py-4", !compact && "@3xl:flex-row @3xl:items-start @3xl:justify-between")}>
      <div className="min-w-0 flex-1">
        <div className="flex flex-wrap items-center gap-2">
          <ReasonChip reason={r.reason} />
          <ReportStatusChip status={r.status} />
          <span className="text-xs text-muted">
            {fmtNode(t.filed, { date: <span className="font-mono">{formatKarachiDate(r.created_at)}</span> })}
          </span>
          <ShortId id={r.id} />
        </div>
        <p className="mt-2 flex flex-wrap items-center gap-x-2 gap-y-1 text-sm">
          <PartyLink user={r.reporter} />
          <ArrowRight className="size-4 shrink-0 text-muted" aria-label={t.reported} />
          <PartyLink user={r.target} />
        </p>
        {r.deal && (
          <p className="mt-1.5 flex flex-wrap items-center gap-2 text-sm">
            <Handshake className="size-4 shrink-0 text-muted" aria-hidden />
            <span className="sr-only">{t.deal}:</span>
            <Link href={`/admin/deals/${r.deal.id}`} className="font-semibold underline-offset-4 hover:underline [overflow-wrap:anywhere]">
              {r.deal.title}
            </Link>
            <DealStatusChip status={r.deal.status} className="h-6" />
          </p>
        )}
        <p
          className={cn(
            "mt-3 max-w-[70ch] whitespace-pre-line text-sm leading-relaxed [overflow-wrap:anywhere]",
            long && !expanded && "line-clamp-4",
          )}
        >
          {r.details}
        </p>
        {long && (
          <button
            type="button"
            onClick={() => setExpanded((v) => !v)}
            aria-expanded={expanded}
            className="mt-1 min-h-10 text-sm font-semibold text-accent-text underline-offset-4 hover:underline"
          >
            {expanded ? t.showLess : t.showMore}
          </button>
        )}
        {r.status !== "open" && (
          <div className="mt-3 max-w-[70ch] rounded-2xl bg-surface-2 px-4 py-3 text-sm">
            {r.resolution_note && (
              <p className="whitespace-pre-line leading-relaxed [overflow-wrap:anywhere]">
                <span className="font-semibold">{t.resolution}: </span>
                {r.resolution_note}
              </p>
            )}
            <p className="mt-1 text-xs text-muted">
              {fmtNode(t.resolvedBy, {
                name: r.resolved_by?.display ?? all.admin.audit.system,
                date: <span className="font-mono">{formatKarachiDate(r.updated_at)}</span>,
              })}
            </p>
          </div>
        )}
      </div>
      {!compact && r.status === "open" && (
        <div className="flex shrink-0 flex-wrap gap-2 @3xl:flex-col @3xl:items-stretch">
          <button type="button" onClick={() => setActing("resolved")} className={buttonClasses("volt", "sm")}>
            <CircleCheck className="size-4" aria-hidden /> {t.resolve}
          </button>
          <button type="button" onClick={() => setActing("dismissed")} className={buttonClasses("outline", "sm")}>
            <CircleX className="size-4" aria-hidden /> {t.dismiss}
          </button>
        </div>
      )}
      {acting && (
        <ResolveReportDialog
          report={r}
          outcome={acting}
          onClose={() => setActing(null)}
          onDone={(message) => {
            setActing(null);
            onDone?.(message);
          }}
        />
      )}
    </article>
  );
}

function ResolveReportDialog({
  report,
  outcome,
  onClose,
  onDone,
}: {
  report: AdminReport;
  outcome: ReportOutcome;
  onClose: () => void;
  onDone: (message: string) => void;
}) {
  const { t: all } = usePrefs();
  const t = all.admin.reports;
  const c = all.admin.common;
  const mutation = useResolveReport();
  const [note, setNote] = useState("");
  const [error, setError] = useState<string | null>(null);
  const resolving = outcome === "resolved";
  const closed = hasCode(mutation.error, "invalid_state");

  function submit() {
    const e = textError(note, LIMITS.noteMin, LIMITS.noteMax, { short: c.noteShort, long: c.noteLong });
    setError(e);
    if (e) return;
    mutation.mutate(
      { id: report.id, body: { status: outcome, note: note.trim() } },
      { onSuccess: () => onDone(t.done[outcome] ?? "") },
    );
  }

  return (
    <AdminDialog
      title={resolving ? t.resolveTitle : t.dismissTitle}
      body={
        <>
          <p>{resolving ? t.resolveBody : t.dismissBody}</p>
          <p className="mt-2 text-sm text-fg">
            {report.reporter.display} → {report.target.display} · {all.report.reasons[report.reason] ?? report.reason}
          </p>
        </>
      }
      icon={resolving ? <CircleCheck className="size-[18px]" aria-hidden /> : <CircleX className="size-[18px]" aria-hidden />}
      confirmLabel={resolving ? t.resolveConfirm : t.dismissConfirm}
      pending={mutation.isPending}
      error={closed ? t.closedMeanwhile : adminProblem(mutation.error, all, ["note"])}
      onClose={onClose}
      onSubmit={submit}
    >
      <TextAreaField
        label={c.noteLabel}
        value={note}
        rows={4}
        onChange={(e) => {
          setNote(e.target.value);
          setError(null);
        }}
        placeholder={t.notePlaceholder}
        hint={c.noteHint}
        error={error ?? fieldErrors(mutation.error).note}
        counter={`${note.trim().length.toLocaleString("en-PK")} / ${LIMITS.noteMax.toLocaleString("en-PK")}`}
        required
      />
    </AdminDialog>
  );
}
