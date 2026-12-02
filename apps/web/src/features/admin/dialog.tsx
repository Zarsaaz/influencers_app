"use client";

import { CircleCheck, LoaderCircle, TriangleAlert } from "lucide-react";
import { useEffect, useId, useRef, type FormEvent, type ReactNode } from "react";
import { usePrefs } from "@/components/providers";
import { Alert } from "@/components/ui/alert";
import { buttonClasses } from "@/components/ui/button";
import { cn } from "@/lib/cn";

/**
 * The admin confirm dialog: a native modal `<dialog>` (focus trap, Escape, top layer) with a title,
 * what will happen, optional fields and one confirm button. `danger` paints the confirm red-outlined
 * and adds the warning strip; `done` swaps the form for a result line and a Close button, so the
 * admin sees the server's answer (a new balance, a new status) before going back.
 */
export function AdminDialog({
  title,
  body,
  warning,
  tone = "primary",
  confirmLabel,
  icon,
  pending,
  error,
  done,
  onClose,
  onSubmit,
  children,
}: {
  title: string;
  body?: ReactNode;
  warning?: string;
  tone?: "primary" | "danger";
  confirmLabel: string;
  icon?: ReactNode;
  pending: boolean;
  /** Form-level message (already localized), shown above the buttons. */
  error?: string | null;
  /** Shown instead of the form once the action went through. */
  done?: string | null;
  onClose: () => void;
  onSubmit: () => void;
  children?: ReactNode;
}) {
  const t = usePrefs().t.admin;
  const ref = useRef<HTMLDialogElement>(null);
  const titleId = useId();

  useEffect(() => {
    const dialog = ref.current;
    if (dialog && !dialog.open) dialog.showModal();
  }, []);

  function close() {
    if (!pending) onClose();
  }

  function submit(event: FormEvent) {
    event.preventDefault();
    if (!pending) onSubmit();
  }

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
      className="m-auto max-h-[calc(100dvh-2rem)] w-[min(32rem,calc(100vw-2rem))] max-w-none overflow-y-auto rounded-3xl border-2 border-ink bg-surface p-0 text-fg shadow-[6px_6px_0_0_var(--pop-shadow)] backdrop:bg-ink/75"
    >
      {done ? (
        <div className="p-6 md:p-7" role="status">
          <span className="grid size-12 place-items-center rounded-full border-2 border-ink bg-volt text-ink" aria-hidden>
            <CircleCheck className="size-6" />
          </span>
          <h2 id={titleId} className="mt-4 font-display text-xl font-extrabold leading-tight tracking-[-0.03em] [overflow-wrap:anywhere]">
            {done}
          </h2>
          <div className="mt-6 flex justify-end">
            <button type="button" onClick={onClose} className={buttonClasses("volt", "md")} autoFocus>
              {t.dialogs.close}
            </button>
          </div>
        </div>
      ) : (
        <form onSubmit={submit} noValidate className="p-6 md:p-7">
          <h2 id={titleId} className="font-display text-2xl font-extrabold leading-tight tracking-[-0.03em] [overflow-wrap:anywhere]">
            {title}
          </h2>
          {body && <div className="mt-2 leading-relaxed text-muted">{body}</div>}
          {warning && (
            <p className="mt-4 flex gap-3 rounded-2xl border-2 border-ink bg-chai px-4 py-3 text-sm font-medium leading-relaxed text-ink">
              <TriangleAlert className="mt-0.5 size-[18px] shrink-0" aria-hidden />
              {warning}
            </p>
          )}
          {children && <div className="mt-5 space-y-5">{children}</div>}
          {error && (
            <Alert className="mt-5" tone="error">
              {error}
            </Alert>
          )}
          <div className="mt-6 flex flex-col-reverse gap-3 sm:flex-row sm:justify-end">
            <button type="button" onClick={close} disabled={pending} className={buttonClasses("ghost", "md")}>
              {t.common.cancel}
            </button>
            <button
              type="submit"
              disabled={pending}
              className={
                tone === "danger"
                  ? buttonClasses("outline", "md", "border-danger text-danger dark:border-danger")
                  : buttonClasses("volt", "md")
              }
            >
              {pending ? <LoaderCircle className="size-[18px] animate-spin" aria-hidden /> : icon}
              {pending ? t.common.saving : confirmLabel}
            </button>
          </div>
        </form>
      )}
    </dialog>
  );
}

/** A line of text for "what this changes" lists inside dialogs. */
export function DialogFact({ label, children, className }: { label: string; children: ReactNode; className?: string }) {
  return (
    <div className={cn("flex items-baseline justify-between gap-3 rounded-2xl bg-surface-2 px-4 py-3 text-sm", className)}>
      <span className="text-muted">{label}</span>
      <span className="font-semibold">{children}</span>
    </div>
  );
}
