"use client";

import { LoaderCircle } from "lucide-react";
import { useRouter } from "next/navigation";
import { useEffect, useId, useRef, useState, type FormEvent } from "react";
import { usePrefs } from "@/components/providers";
import { Alert } from "@/components/ui/alert";
import { buttonClasses } from "@/components/ui/button";
import { TextAreaField, TextField } from "@/components/ui/field";
import { fmt } from "@/i18n/format";
import { ApiError } from "@/lib/api/client";
import { problemMessage } from "@/lib/api/problem";
import type { DealAction } from "@/lib/api/types";
import { cn } from "@/lib/cn";
import { DEAL_ACTIONS, type ActionBody } from "./actions";
import { useDealAction } from "./api";

/** Button look per action tone: volt for the main move, outline otherwise, ink-on-chai for "closes for good". */
export function actionButtonClasses(action: DealAction, size: "sm" | "md" = "md", className?: string) {
  const tone = DEAL_ACTIONS[action]?.tone ?? "neutral";
  if (tone === "primary") return buttonClasses("volt", size, className);
  if (tone === "danger") return buttonClasses("outline", size, cn("border-danger text-danger dark:border-danger", className));
  return buttonClasses("outline", size, className);
}

/**
 * Confirmation for a deal action, in a native modal `<dialog>` (focus trap, Escape and the top layer
 * for free). Used only for actions that close or commit the deal, with an optional reason field.
 */
export function ActionDialog({
  action,
  name,
  open,
  pending,
  error,
  onClose,
  onConfirm,
}: {
  action: DealAction;
  /** The other party, for the copy. */
  name: string;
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
  const copy = t.dialogs[action] ?? { title: t.actions[action] ?? action, body: "", field: "", placeholder: "", confirm: t.actions[action] ?? action };
  const [value, setValue] = useState("");
  const [fieldError, setFieldError] = useState<string | null>(null);

  useEffect(() => {
    const dialog = ref.current;
    if (!dialog) return;
    if (open && !dialog.open) dialog.showModal();
    if (!open && dialog.open) dialog.close();
  }, [open]);

  function submit(event: FormEvent) {
    event.preventDefault();
    if (pending) return;
    const text = value.trim();
    if (field?.required && !text) return setFieldError(t.reasonRequired);
    if (field && text.length > field.max) return setFieldError(fmt(t.reasonLong, { max: field.max }));
    setFieldError(null);
    onConfirm(field && text ? { [field.name]: text } : {});
  }

  const apiError = error && !(error instanceof ApiError && error.code === "invalid_state") ? problemMessage(error, all) : null;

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
          {copy.title}
        </h2>
        {copy.body && <p className="mt-2 leading-relaxed text-muted">{fmt(copy.body, { name })}</p>}

        {field && (
          <div className="mt-5">
            {field.type === "url" ? (
              <TextField
                label={copy.field}
                type="url"
                value={value}
                onChange={(e) => {
                  setValue(e.target.value);
                  setFieldError(null);
                }}
                placeholder={fmt(copy.placeholder, { name })}
                error={fieldError ?? undefined}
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
                }}
                placeholder={fmt(copy.placeholder, { name })}
                error={fieldError ?? undefined}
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
          <button type="submit" disabled={pending} className={actionButtonClasses(action, "md")}>
            {pending && <LoaderCircle className="size-[18px] animate-spin" aria-hidden />}
            {copy.confirm}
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
export function useActionRunner(dealId: string, name: string, onDone?: (action: DealAction) => void) {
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
      name={name}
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
}: {
  action: DealAction;
  onClick: () => void;
  pending: boolean;
  disabled?: boolean;
  size?: "sm" | "md";
  className?: string;
  label?: string;
}) {
  const t = usePrefs().t.deal;
  const config = DEAL_ACTIONS[action];
  const Icon = config?.icon;
  return (
    <button type="button" onClick={onClick} disabled={disabled || pending} className={actionButtonClasses(action, size, className)}>
      {pending ? (
        <LoaderCircle className="size-4 animate-spin" aria-hidden />
      ) : (
        Icon && <Icon className="size-4" aria-hidden />
      )}
      {label ?? t.actions[action] ?? action}
    </button>
  );
}

/** Inline Accept / Decline on an offered deal in the creator's lists. Accepting opens the deal room. */
export function QuickReply({ dealId, brandName, className }: { dealId: string; brandName: string; className?: string }) {
  const { t: all } = usePrefs();
  const router = useRouter();
  const runner = useActionRunner(dealId, brandName, (action) => {
    if (action === "accept") router.push(`/creator/deals/${dealId}`);
  });
  const busy = runner.pendingAction !== null || runner.succeeded === "accept";

  return (
    <div className={cn("relative z-10", className)}>
      <div className="flex flex-wrap justify-[inherit] gap-2">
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
