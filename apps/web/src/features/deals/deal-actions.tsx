"use client";

import { LoaderCircle, TriangleAlert } from "lucide-react";
import { useRouter } from "next/navigation";
import { createElement, useId, useRef, useState, type FormEvent } from "react";
import { usePrefs } from "@/components/providers";
import { Alert } from "@/components/ui/alert";
import { buttonClasses } from "@/components/ui/button";
import { TextAreaField, TextField } from "@/components/ui/field";
import { announce } from "@/components/ui/announce";
import { useModalDialog } from "@/components/ui/use-modal-dialog";
import { fmt } from "@/i18n/format";
import { ApiError } from "@/lib/api/client";
import { fieldErrors, problemMessage } from "@/lib/api/problem";
import type { DealAction } from "@/lib/api/types";
import { cn } from "@/lib/cn";
import { DEAL_ACTIONS, actionIcon, pickCopy, type ActionBody, type VariantDeal } from "./actions";
import { useDealAction } from "./api";

/**
 * Button look per action tone: volt for the main move, outline otherwise, danger-outlined for
 * "closes for good", and a plain text button for the quiet escape hatch (dispute).
 */
export function actionButtonClasses(action: DealAction, size: "sm" | "md" = "md", className?: string) {
  const tone = DEAL_ACTIONS[action]?.tone ?? "neutral";
  if (tone === "primary") return buttonClasses("volt", size, className);
  if (tone === "danger") return buttonClasses("outline", size, cn("border-danger text-danger dark:border-danger", className));
  if (tone === "quiet") return buttonClasses("ghost", size, cn("text-muted hover:text-danger", className));
  return buttonClasses("outline", size, className);
}

/**
 * What the dialogs and buttons of one deal may say: the other party, and for delivery and payment
 * the pay ("Rs 15,000 + product") and the payment due date. `deal` picks copy variants (barter,
 * a resubmission after "Request changes").
 */
export type ActionContext = { name: string; amount?: string; due?: string; deal?: VariantDeal };

/** The confirm button in the dialog: danger for "closes for good" and for the quiet dispute. */
function confirmButtonClasses(action: DealAction) {
  const tone = DEAL_ACTIONS[action]?.tone ?? "neutral";
  if (tone === "quiet") return buttonClasses("outline", "md", "border-danger text-danger dark:border-danger");
  return actionButtonClasses(action, "md");
}

/**
 * Confirmation for a deal action, in a native modal `<dialog>` (focus trap, Escape and the top layer
 * for free). Used only for actions that close or commit the deal, with an optional reason field.
 */
export function ActionDialog({
  action,
  context,
  open,
  pending,
  error,
  onClose,
  onConfirm,
}: {
  action: DealAction;
  context: ActionContext;
  open: boolean;
  pending: boolean;
  error: unknown;
  onClose: () => void;
  onConfirm: (body: ActionBody) => void;
}) {
  const { t: all } = usePrefs();
  const t = all.deal;
  const ref = useRef<HTMLDialogElement>(null);
  const titleId = useId();
  const field = DEAL_ACTIONS[action]?.confirm?.field;
  const label = pickCopy(t.actions, action, context.deal) ?? action;
  const copy = pickCopy(t.dialogs, action, context.deal) ?? { title: label, body: "", field: "", placeholder: "", confirm: label };
  const vars = { name: context.name, amount: context.amount ?? "", due: context.due ?? "" };
  const [value, setValue] = useState("");
  const [fieldError, setFieldError] = useState<string | null>(null);
  // The API error the user has typed past (it no longer describes what is in the field).
  const [editedPast, setEditedPast] = useState<unknown>(null);

  useModalDialog(ref, open);

  function submit(event: FormEvent) {
    event.preventDefault();
    if (pending) return;
    const text = value.trim();
    if (field?.required && !text) return setFieldError((field.type === "url" && t.fieldErrors.postUrlMissing) || t.reasonRequired);
    if (field && text.length > field.max) return setFieldError(fmt(t.reasonLong, { max: field.max }));
    const invalid = field && text ? field.validate?.(text) : null;
    if (invalid) return setFieldError(t.fieldErrors[invalid] ?? t.reasonRequired);
    setFieldError(null);
    onConfirm(field && text ? { [field.name]: text } : {});
  }

  // A field error from the API shows under the field (our wording for the link); the rest above the buttons.
  const fieldProblem = field ? fieldErrors(error)[field.name] : undefined;
  const serverField = error !== editedPast ? fieldProblem : undefined;
  const shownFieldError = fieldError ?? (serverField ? (field?.type === "url" ? (t.fieldErrors.postUrl ?? serverField) : serverField) : null);
  const actionError = error instanceof ApiError ? t.actionErrors[action]?.[error.code] : undefined;
  const apiError =
    error && !fieldProblem && !(error instanceof ApiError && error.code === "invalid_state")
      ? (actionError ?? problemMessage(error, all))
      : null;

  return (
    <dialog
      ref={ref}
      aria-labelledby={titleId}
      onClose={onClose}
      onCancel={(e) => {
        // Escape must not close it mid-request: the result still has to land somewhere.
        if (pending) e.preventDefault();
      }}
      onClick={(e) => {
        // A click on the backdrop (the dialog element itself, outside the panel) closes it.
        if (e.target === e.currentTarget && !pending) onClose();
      }}
      className="m-auto w-[min(32rem,calc(100vw-2rem))] max-w-none rounded-3xl border-2 border-ink bg-surface p-0 text-fg shadow-[6px_6px_0_0_var(--pop-shadow)] backdrop:bg-ink/75"
    >
      <form onSubmit={submit} noValidate className="p-6 md:p-7">
        <h2 id={titleId} className="font-display text-2xl font-extrabold leading-tight tracking-[-0.03em]">
          {fmt(copy.title, vars)}
        </h2>
        {copy.body && <p className="mt-2 leading-relaxed text-muted">{fmt(copy.body, vars)}</p>}
        {copy.warning && (
          <p className="mt-4 flex gap-3 rounded-2xl border-2 border-ink bg-chai px-4 py-3 text-sm font-medium leading-relaxed text-ink">
            <TriangleAlert className="mt-0.5 size-[18px] shrink-0" aria-hidden />
            {fmt(copy.warning, vars)}
          </p>
        )}

        {field && (
          <div className="mt-5">
            {field.type === "url" || field.type === "line" ? (
              <TextField
                label={copy.field}
                type={field.type === "url" ? "url" : "text"}
                inputMode={field.type === "url" ? "url" : undefined}
                autoComplete="off"
                spellCheck={false}
                value={value}
                maxLength={field.max}
                onChange={(e) => {
                  setValue(e.target.value);
                  setFieldError(null);
                  setEditedPast(error);
                }}
                placeholder={fmt(copy.placeholder, vars)}
                hint={copy.hint ? fmt(copy.hint, vars) : undefined}
                error={shownFieldError ?? undefined}
                required={field.required}
              />
            ) : (
              <TextAreaField
                label={copy.field}
                value={value}
                rows={3}
                onChange={(e) => {
                  setValue(e.target.value);
                  setFieldError(null);
                  setEditedPast(error);
                }}
                placeholder={fmt(copy.placeholder, vars)}
                hint={copy.hint ? fmt(copy.hint, vars) : undefined}
                error={shownFieldError ?? undefined}
                required={field.required}
                counter={`${value.trim().length} / ${field.max}`}
              />
            )}
          </div>
        )}

        {apiError && (
          <Alert className="mt-5" tone="error">
            {apiError}
          </Alert>
        )}

        <div className="mt-6 flex flex-col-reverse gap-3 sm:flex-row sm:justify-end">
          <button type="button" onClick={onClose} disabled={pending} className={buttonClasses("ghost", "md")}>
            {t.keep}
          </button>
          <button type="submit" disabled={pending} className={confirmButtonClasses(action)}>
            {pending && <LoaderCircle className="size-[18px] animate-spin" aria-hidden />}
            {fmt(copy.confirm, vars)}
          </button>
        </div>
      </form>
    </dialog>
  );
}

/**
 * Runs deal actions for one deal: a button per action, the confirm dialog where the config asks
 * for one, and the 409 `invalid_state` notice (the deal is refetched by the mutation).
 */
export function useActionRunner(dealId: string, context: ActionContext, onDone?: (action: DealAction) => void) {
  const mutation = useDealAction(dealId);
  const [dialog, setDialog] = useState<DealAction | null>(null);
  const [lastAction, setLastAction] = useState<DealAction | null>(null);

  function run(action: DealAction, body: ActionBody = {}) {
    setLastAction(action);
    mutation.mutate(
      { action, body },
      {
        onSuccess: () => {
          setDialog(null);
          onDone?.(action);
        },
        onError: (error) => {
          if (error instanceof ApiError && error.code === "invalid_state") setDialog(null);
        },
      },
    );
  }

  function start(action: DealAction) {
    mutation.reset();
    if (DEAL_ACTIONS[action]?.confirm) setDialog(action);
    else run(action);
  }

  const dialogNode = dialog ? (
    <ActionDialog
      key={dialog}
      action={dialog}
      context={context}
      open
      pending={mutation.isPending}
      error={mutation.error}
      onClose={() => {
        if (!mutation.isPending) setDialog(null);
      }}
      onConfirm={(body) => run(dialog, body)}
    />
  ) : null;

  const invalidState = mutation.error instanceof ApiError && mutation.error.code === "invalid_state";
  // Errors of actions without a dialog (accept) show next to the buttons; dialog errors show inside it.
  const inlineError = !dialog && mutation.isError && !invalidState ? mutation.error : null;

  return {
    start,
    pendingAction: mutation.isPending ? lastAction : null,
    succeeded: mutation.isSuccess ? lastAction : null,
    invalidState,
    inlineError,
    dialogNode,
  };
}

/** One action button (label and icon from the config and copy). */
export function ActionButton({
  action,
  onClick,
  pending,
  disabled,
  size = "md",
  className,
  label,
  deal,
}: {
  action: DealAction;
  onClick: () => void;
  pending: boolean;
  disabled?: boolean;
  size?: "sm" | "md";
  className?: string;
  label?: string;
  /** Picks the copy and icon variant (barter, resubmission). */
  deal?: VariantDeal;
}) {
  const t = usePrefs().t.deal;
  const icon = actionIcon(action, deal);
  return (
    <button type="button" onClick={onClick} disabled={disabled || pending} className={actionButtonClasses(action, size, className)}>
      {pending ? (
        <LoaderCircle className="size-4 animate-spin" aria-hidden />
      ) : (
        icon && createElement(icon, { className: "size-4", "aria-hidden": true })
      )}
      {label ?? pickCopy(t.actions, action, deal) ?? action}
    </button>
  );
}

/** Inline Accept / Decline on an offered deal in the creator's lists. Accepting opens the deal room. */
export function QuickReply({ dealId, brandName, className }: { dealId: string; brandName: string; className?: string }) {
  const { t: all } = usePrefs();
  const router = useRouter();
  const runner = useActionRunner(dealId, { name: brandName }, (action) => {
    if (action === "accept") router.push(`/creator/deals/${dealId}`);
    // A declined offer leaves the list (and this component) at once: say so from outside it.
    else announce(all.deal.done[action] ?? "");
  });
  const busy = runner.pendingAction !== null || runner.succeeded === "accept";

  return (
    <div className={cn("relative z-10", className)}>
      {/* Every row has the same two buttons: the group name says whose offer they answer. */}
      <div role="group" aria-label={fmt(all.dealList.replyTo, { name: brandName })} className="flex flex-wrap justify-[inherit] gap-2">
        <ActionButton
          action="accept"
          size="sm"
          label={all.dealList.accept}
          pending={runner.pendingAction === "accept" || runner.succeeded === "accept"}
          disabled={busy}
          onClick={() => runner.start("accept")}
        />
        <ActionButton
          action="decline"
          size="sm"
          label={all.dealList.decline}
          pending={runner.pendingAction === "decline"}
          disabled={busy}
          onClick={() => runner.start("decline")}
        />
      </div>
      <div aria-live="polite">
        {runner.invalidState && <p className="mt-2 text-sm font-medium text-danger">{all.deal.invalidState}</p>}
        {runner.inlineError !== null && (
          <p className="mt-2 text-sm font-medium text-danger">{problemMessage(runner.inlineError, all)}</p>
        )}
      </div>
      {runner.dialogNode}
    </div>
  );
}
