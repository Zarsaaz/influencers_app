"use client";

import { CircleCheck, LoaderCircle, ShieldAlert } from "lucide-react";
import { useEffect, useId, useRef, useState, type FormEvent } from "react";
import { usePrefs } from "@/components/providers";
import { Alert } from "@/components/ui/alert";
import { buttonClasses } from "@/components/ui/button";
import { TextAreaField } from "@/components/ui/field";
import { fmt } from "@/i18n/format";
import { hasCode, fieldErrors, problemMessage } from "@/lib/api/problem";
import type { ReportReason } from "@/lib/api/types";
import { cn } from "@/lib/cn";
import { REPORT_DETAILS_MAX, REPORT_DETAILS_MIN, useCreateReport } from "./api";

const REASONS: ReportReason[] = ["fake_followers", "non_payment", "harassment", "spam", "other"];

export type ReportTarget = {
  /** The account's user id; the button hides itself without one. */
  userId: string | null | undefined;
  /** How the reporter knows them: brand name, display name or @username. */
  name: string;
  /** The deal this is about (deal room only). */
  dealId?: string;
};

/**
 * "Report" for an account the viewer can see (media kit, brand page, deal room). A quiet text button,
 * so it never competes with the page's main action. Opens the report dialog. Never render it on the
 * viewer's own profile.
 */
export function ReportButton({
  target,
  named = false,
  className,
}: {
  target: ReportTarget;
  /** "Report Chai Co." instead of plain "Report" (deal room, where the subject isn't obvious). */
  named?: boolean;
  className?: string;
}) {
  const t = usePrefs().t.report;
  const [open, setOpen] = useState(false);
  if (!target.userId) return null;
  return (
    <>
      <button
        type="button"
        onClick={() => setOpen(true)}
        aria-haspopup="dialog"
        className={cn(
          "inline-flex min-h-10 items-center gap-1.5 rounded-full text-sm font-semibold text-muted underline-offset-4 transition-colors hover:text-danger hover:underline",
          className,
        )}
      >
        <ShieldAlert className="size-4 shrink-0" aria-hidden />
        {named ? fmt(t.buttonNamed, { name: target.name }) : t.button}
      </button>
      {open && <ReportDialog target={{ ...target, userId: target.userId }} onClose={() => setOpen(false)} />}
    </>
  );
}

/**
 * The report form in a native modal `<dialog>` (focus trap, Escape, top layer): a reason, what happened
 * (10 to 2000 characters, counted) and, after sending, a thank-you in place of the form.
 */
function ReportDialog({ target, onClose }: { target: ReportTarget & { userId: string }; onClose: () => void }) {
  const { t: all } = usePrefs();
  const t = all.report;
  const ref = useRef<HTMLDialogElement>(null);
  const titleId = useId();
  const reasonId = useId();
  const mutation = useCreateReport();
  const [reason, setReason] = useState<ReportReason | null>(null);
  const [details, setDetails] = useState("");
  const [errors, setErrors] = useState<{ reason?: string; details?: string }>({});
  const pending = mutation.isPending;
  const vars = { name: target.name };

  useEffect(() => {
    const dialog = ref.current;
    if (dialog && !dialog.open) dialog.showModal();
  }, []);

  function close() {
    if (!pending) onClose();
  }

  function submit(event: FormEvent) {
    event.preventDefault();
    if (pending) return;
    const text = details.trim();
    const next: typeof errors = {};
    if (!reason) next.reason = t.reasonRequired;
    if (text.length < REPORT_DETAILS_MIN) next.details = fmt(t.detailsShort, { min: REPORT_DETAILS_MIN });
    else if (text.length > REPORT_DETAILS_MAX) next.details = fmt(t.detailsLong, { max: REPORT_DETAILS_MAX.toLocaleString("en-PK") });
    setErrors(next);
    if (!reason || Object.keys(next).length) return;
    mutation.mutate(
      { target_user_id: target.userId, deal_id: target.dealId ?? null, reason, details: text },
      { onError: (error) => setErrors(fieldErrors(error)) },
    );
  }

  const error = mutation.error;
  const server = fieldErrors(error);
  const inline = (k: string) => k === "reason" || k === "details";
  const inlineOnly = Object.keys(server).length > 0 && Object.keys(server).every(inline);
  // A problem with the target or the deal ("You can't report yourself") reads best in the API's words.
  const otherFields = Object.entries(server)
    .filter(([k]) => !inline(k))
    .map(([, message]) => message)
    .join(" ");
  const formError = !error
    ? null
    : hasCode(error, "duplicate_report")
      ? fmt(t.duplicate, vars)
      : hasCode(error, "rate_limited")
        ? t.rateLimited
        : inlineOnly
          ? null
          : otherFields || problemMessage(error, all);

  return (
    <dialog
      ref={ref}
      aria-labelledby={titleId}
      onClose={onClose}
      onCancel={(e) => {
        if (pending) e.preventDefault();
      }}
      onClick={(e) => {
        if (e.target === e.currentTarget) close();
      }}
      className="m-auto max-h-[calc(100dvh-2rem)] w-[min(34rem,calc(100vw-2rem))] max-w-none overflow-y-auto rounded-3xl border-2 border-ink bg-surface p-0 text-fg shadow-[6px_6px_0_0_var(--pop-shadow)] backdrop:bg-ink/75"
    >
      {mutation.isSuccess ? (
        <div className="p-6 md:p-7" role="status">
          <span className="grid size-12 place-items-center rounded-full border-2 border-ink bg-volt text-ink" aria-hidden>
            <CircleCheck className="size-6" />
          </span>
          <h2 id={titleId} className="mt-4 font-display text-2xl font-extrabold leading-tight tracking-[-0.03em]">
            {t.doneTitle}
          </h2>
          <p className="mt-2 leading-relaxed text-muted">{t.doneBody}</p>
          <div className="mt-6 flex justify-end">
            <button type="button" onClick={onClose} className={buttonClasses("volt", "md")} autoFocus>
              {t.close}
            </button>
          </div>
        </div>
      ) : (
        <form onSubmit={submit} noValidate className="p-6 md:p-7">
          <h2 id={titleId} className="font-display text-2xl font-extrabold leading-tight tracking-[-0.03em] [overflow-wrap:anywhere]">
            {fmt(t.title, vars)}
          </h2>
          <p className="mt-2 leading-relaxed text-muted">{fmt(t.sub, vars)}</p>
          {target.dealId && (
            <p className="mt-3 rounded-2xl bg-surface-2 px-4 py-3 text-sm leading-relaxed">{t.dealNote}</p>
          )}

          <fieldset className="mt-5" aria-describedby={errors.reason ? `${reasonId}-err` : undefined}>
            <legend className="mb-2 text-sm font-semibold">{t.reasonLabel}</legend>
            <div className="divide-y-2 divide-line overflow-hidden rounded-2xl border-2 border-line">
              {REASONS.map((r) => (
                <label
                  key={r}
                  className={cn(
                    "flex cursor-pointer items-start gap-3 px-4 py-3 transition-colors has-[:focus-visible]:bg-surface-2",
                    reason === r ? "bg-surface-2" : "hover:bg-surface-2/60",
                  )}
                >
                  <input
                    type="radio"
                    name="reason"
                    value={r}
                    checked={reason === r}
                    onChange={() => {
                      setReason(r);
                      setErrors((prev) => ({ ...prev, reason: undefined }));
                    }}
                    className="mt-1 size-4 shrink-0 accent-[var(--fg)]"
                  />
                  <span className="min-w-0">
                    <span className="block font-semibold leading-tight">{t.reasons[r] ?? r}</span>
                    <span className="mt-0.5 block text-sm text-muted">{t.reasonHints[r]}</span>
                  </span>
                </label>
              ))}
            </div>
            {errors.reason && (
              <p id={`${reasonId}-err`} className="mt-1.5 text-sm font-medium text-danger">
                {errors.reason}
              </p>
            )}
          </fieldset>

          <TextAreaField
            className="mt-5"
            label={t.detailsLabel}
            placeholder={t.detailsPlaceholder}
            value={details}
            rows={4}
            onChange={(e) => {
              setDetails(e.target.value);
              setErrors((prev) => ({ ...prev, details: undefined }));
            }}
            error={errors.details}
            hint={t.detailsHint}
            required
            counter={`${details.trim().length.toLocaleString("en-PK")} / ${REPORT_DETAILS_MAX.toLocaleString("en-PK")}`}
          />

          {formError && (
            <Alert className="mt-5" tone={hasCode(error, "duplicate_report") ? "info" : "error"}>
              {formError}
            </Alert>
          )}

          <div className="mt-6 flex flex-col-reverse gap-3 sm:flex-row sm:justify-end">
            <button type="button" onClick={close} disabled={pending} className={buttonClasses("ghost", "md")}>
              {t.cancel}
            </button>
            <button
              type="submit"
              disabled={pending}
              className={buttonClasses("outline", "md", "border-danger text-danger dark:border-danger")}
            >
              {pending ? <LoaderCircle className="size-[18px] animate-spin" aria-hidden /> : <ShieldAlert className="size-[18px]" aria-hidden />}
              {pending ? t.sending : t.submit}
            </button>
          </div>
        </form>
      )}
    </dialog>
  );
}
