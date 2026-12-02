"use client";

import { ArrowLeft, Gavel, MessagesSquare, SearchX, Store, UserRound } from "lucide-react";
import Link from "next/link";
import { useSearchParams } from "next/navigation";
import { useId, useState, type ReactNode } from "react";
import { EmptyState, Panel } from "@/components/app/page-parts";
import { usePrefs } from "@/components/providers";
import { buttonClasses } from "@/components/ui/button";
import { TextAreaField } from "@/components/ui/field";
import { useOptions } from "@/features/creator/api";
import { Details, Timeline } from "@/features/deals/deal-room";
import { DealStatusChip } from "@/features/deals/labels";
import { PostCard } from "@/features/deals/post-card";
import { fmt } from "@/i18n/format";
import { fmtNode } from "@/i18n/format-node";
import { ApiError } from "@/lib/api/client";
import { fieldErrors } from "@/lib/api/problem";
import type { AdminDealDetail, DisputeOutcome } from "@/lib/api/types";
import { cn } from "@/lib/cn";
import { formatCount, formatKarachiDate } from "@/lib/numbers";
import { useAdminDeal, useResolveDispute } from "./api";
import { AdminDialog } from "./dialog";
import { LoadError, ShortId, SkeletonRows, isUuid, useToast, userHref } from "./parts";
import { ReportItem } from "./reports";
import { LIMITS, adminProblem, textError } from "./user-actions";

/** How an admin closes a dispute (`POST /admin/deals/{id}/resolve` `status`). */
type Outcome = DisputeOutcome;
const OUTCOMES: Outcome[] = ["completed", "cancelled"];

/** Back to the list this deal was opened from: Disputes (`?from=disputes`) or Deals. */
function BackLink() {
  const { t: all } = usePrefs();
  const fromDisputes = useSearchParams().get("from") === "disputes";
  return (
    <Link
      href={fromDisputes ? "/admin/disputes" : "/admin/deals"}
      className="tap-target relative mb-5 inline-flex h-10 items-center gap-2 rounded-full pr-3 text-sm font-semibold text-muted transition-colors hover:text-fg"
    >
      <ArrowLeft className="size-4" aria-hidden /> {fromDisputes ? all.appNav.disputes : all.admin.deal.back}
    </Link>
  );
}

/**
 * /admin/deals/[id] (`GET /admin/deals/{id}`): the deal read-only, built from the deal room's own
 * details and timeline, the reports filed about it, and for a disputed deal the dispute and its
 * "Resolve dispute" (completed or cancelled, with a note both sides see).
 */
export function AdminDealView({ id }: { id: string }) {
  const valid = isUuid(id);
  const query = useAdminDeal(id, valid);
  const notFound = !valid || (query.error instanceof ApiError && (query.error.status === 404 || query.error.status === 422));
  const { t: all } = usePrefs();
  const c = all.admin.common;
  const t = all.admin.deal;

  if (notFound) {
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
              <Link href="/admin/deals" className={buttonClasses("volt", "sm")}>
                {t.back}
              </Link>
            }
          />
        </Panel>
      </>
    );
  }
  if (query.isPending) {
    return (
      <>
        <BackLink />
        <h1 className="sr-only">{all.admin.deals.title}</h1>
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
        <h1 className="sr-only">{all.admin.deals.title}</h1>
        <LoadError onRetry={() => query.refetch()} />
      </>
    );
  }
  return <DealDetail detail={query.data} />;
}

function Party({ icon, label, href, name, sub }: { icon: ReactNode; label: string; href: string; name: string; sub?: string | null }) {
  return (
    <div className="flex min-w-0 items-start gap-3 rounded-2xl bg-surface-2 px-4 py-3">
      <span className="mt-0.5 text-muted [&>svg]:size-[18px]" aria-hidden>
        {icon}
      </span>
      <div className="min-w-0">
        <p className="text-xs font-medium text-muted">{label}</p>
        <Link href={href} className="font-semibold underline-offset-4 hover:underline [overflow-wrap:anywhere]">
          {name}
        </Link>
        {sub && <p className="truncate text-xs text-muted">{sub}</p>}
      </div>
    </div>
  );
}

function DealDetail({ detail }: { detail: AdminDealDetail }) {
  const { t: all } = usePrefs();
  const t = all.admin.deal;
  const deal = detail.deal;
  const options = useOptions(null);
  const toast = useToast();
  const [resolving, setResolving] = useState(false);
  const disputed = deal.status === "disputed";

  return (
    <>
      <BackLink />

      <header className="box @container rounded-[32px] p-5 md:p-7">
        <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
          <DealStatusChip status={deal.status} />
          <ShortId id={deal.id} />
        </div>
        <h1 className="mt-3 font-display text-3xl font-extrabold leading-[1.05] tracking-[-0.04em] [overflow-wrap:anywhere] md:text-4xl">
          {deal.title}
        </h1>
        <p className="mt-2 text-sm text-muted">{t.readOnly}</p>

        <div className="mt-5 grid gap-3 @xl:grid-cols-3">
          <Party
            icon={<Store />}
            label={t.brand}
            href={userHref(deal.brand.id)}
            name={deal.brand.brand_name}
            sub={deal.brand.instagram_handle ? `@${deal.brand.instagram_handle}` : null}
          />
          <Party
            icon={<UserRound />}
            label={t.creator}
            href={userHref(deal.creator.id)}
            name={deal.creator.display_name}
            sub={deal.creator.username ? `@${deal.creator.username}` : null}
          />
          <div className="flex min-w-0 items-start gap-3 rounded-2xl bg-surface-2 px-4 py-3">
            <MessagesSquare className="mt-0.5 size-[18px] text-muted" aria-hidden />
            <div>
              <p className="text-xs font-medium text-muted">{t.messages}</p>
              <p className="font-mono text-lg font-semibold tabular-nums">{formatCount(detail.messages_count)}</p>
            </div>
          </div>
        </div>

        {disputed && (
          <section
            aria-labelledby="dispute-title"
            className="mt-5 flex flex-col gap-4 rounded-2xl border-2 border-ink bg-pink p-4 text-ink @2xl:flex-row @2xl:items-start @2xl:justify-between"
          >
            <div className="flex min-w-0 gap-3">
              <span className="grid size-9 shrink-0 place-items-center rounded-full border-2 border-ink bg-cream" aria-hidden>
                <Gavel className="size-[18px]" />
              </span>
              <div className="min-w-0 text-sm leading-relaxed">
                <h2 id="dispute-title" className="font-display text-base font-bold leading-tight tracking-tight">
                  {t.disputeTitle}
                </h2>
                {deal.disputed_at && (
                  <p className="mt-0.5">
                    {fmtNode(t.disputeBy, { date: <span className="font-mono">{formatKarachiDate(deal.disputed_at)}</span> })}
                  </p>
                )}
                <p className="mt-1 max-w-[65ch] whitespace-pre-line font-medium [overflow-wrap:anywhere]">
                  {deal.dispute_reason || t.disputeNone}
                </p>
              </div>
            </div>
            {detail.can_resolve && (
              <button
                type="button"
                onClick={() => setResolving(true)}
                className="inline-flex h-12 shrink-0 items-center justify-center gap-2 self-start rounded-full border-2 border-ink bg-ink px-5 font-display font-bold tracking-tight text-cream transition-transform duration-150 hover:-translate-y-0.5"
              >
                <Gavel className="size-[18px]" aria-hidden /> {t.resolve}
              </button>
            )}
          </section>
        )}
      </header>

      <div className="mt-6 grid gap-6 xl:grid-cols-[minmax(0,1fr)_24rem] xl:items-start">
        <div className="flex min-w-0 flex-col gap-6">
          <PostCard deal={deal} />
          <Details deal={deal} options={options.data} />
        </div>
        <div className="flex min-w-0 flex-col gap-6">
          <Panel title={t.reportsTitle}>
            {detail.reports.length === 0 ? (
              <p className="text-sm text-muted">{t.reportsNone}</p>
            ) : (
              <ul className="-my-4 divide-y-2 divide-line">
                {detail.reports.map((r) => (
                  <li key={r.id}>
                    <ReportItem report={r} onDone={toast.show} />
                  </li>
                ))}
              </ul>
            )}
          </Panel>
          <Timeline deal={deal} />
        </div>
      </div>

      {resolving && (
        <ResolveDisputeDialog
          deal={{ id: deal.id, title: deal.title }}
          onClose={() => setResolving(false)}
          onDone={(message) => {
            setResolving(false);
            toast.show(message);
          }}
        />
      )}
      {toast.node}
    </>
  );
}

/** "Resolve dispute": completed or cancelled, with a note both sides see. Used by the deal page and the Disputes queue. */
export function ResolveDisputeDialog({
  deal,
  onClose,
  onDone,
}: {
  deal: { id: string; title: string };
  onClose: () => void;
  onDone: (message: string) => void;
}) {
  const { t: all } = usePrefs();
  const t = all.admin.deal;
  const c = all.admin.common;
  const mutation = useResolveDispute(deal.id);
  const groupId = useId();
  const [outcome, setOutcome] = useState<Outcome | null>(null);
  const [note, setNote] = useState("");
  const [errors, setErrors] = useState<{ outcome?: string; note?: string }>({});
  const server = fieldErrors(mutation.error);

  function submit() {
    const next: typeof errors = {};
    if (!outcome) next.outcome = t.outcomeRequired;
    const n = textError(note, LIMITS.noteMin, LIMITS.noteMax, { short: c.noteShort, long: c.noteLong });
    if (n) next.note = n;
    setErrors(next);
    if (!outcome || Object.keys(next).length) return;
    mutation.mutate(
      { status: outcome, note: note.trim() },
      { onSuccess: () => onDone(fmt(t.resolved, { status: (all.deal.statuses[outcome] ?? outcome).toLowerCase() })) },
    );
  }

  return (
    <AdminDialog
      title={fmt(t.resolveTitle, { title: deal.title })}
      body={t.resolveBody}
      tone="danger"
      icon={<Gavel className="size-[18px]" aria-hidden />}
      confirmLabel={t.resolveConfirm}
      pending={mutation.isPending}
      error={adminProblem(mutation.error, all, ["status", "note"])}
      onClose={onClose}
      onSubmit={submit}
    >
      <fieldset aria-describedby={errors.outcome || server.status ? `${groupId}-err` : undefined}>
        <legend className="mb-2 text-sm font-semibold">{t.outcomeLabel}</legend>
        <div className="grid gap-2 sm:grid-cols-2">
          {OUTCOMES.map((o) => (
            <label
              key={o}
              className={cn(
                "flex cursor-pointer items-start gap-3 rounded-2xl border-2 px-4 py-3 transition-colors has-[:focus-visible]:shadow-[3px_3px_0_0_var(--focus)]",
                outcome === o ? "border-fg bg-surface-2" : "border-line hover:border-fg/50",
              )}
            >
              <input
                type="radio"
                name="outcome"
                value={o}
                checked={outcome === o}
                onChange={() => {
                  setOutcome(o);
                  setErrors((p) => ({ ...p, outcome: undefined }));
                }}
                className="mt-1 size-4 shrink-0 accent-[var(--fg)]"
              />
              <span className="min-w-0">
                <span className="flex items-center gap-2 font-semibold leading-tight">
                  <DealStatusChip status={o} className="h-6" />
                </span>
                <span className="mt-1 block text-sm text-muted">{t.outcomes[o].hint}</span>
              </span>
            </label>
          ))}
        </div>
        {(errors.outcome || server.status) && (
          <p id={`${groupId}-err`} className="mt-1.5 text-sm font-medium text-danger">
            {errors.outcome ?? server.status}
          </p>
        )}
      </fieldset>
      <TextAreaField
        label={c.noteLabel}
        value={note}
        rows={4}
        onChange={(e) => {
          setNote(e.target.value);
          setErrors((p) => ({ ...p, note: undefined }));
        }}
        placeholder={t.notePlaceholder}
        hint={t.noteHint}
        error={errors.note ?? server.note}
        counter={`${note.trim().length.toLocaleString("en-PK")} / ${LIMITS.noteMax.toLocaleString("en-PK")}`}
        required
      />
    </AdminDialog>
  );
}
