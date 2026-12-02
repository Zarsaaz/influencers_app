"use client";

import { useMutation, useQueryClient } from "@tanstack/react-query";
import { CircleCheck, CircleMinus, KeyRound, LoaderCircle, TriangleAlert } from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useId, useRef, useState, type FormEvent } from "react";
import { useMe } from "@/components/app/me-context";
import { usePrefs } from "@/components/providers";
import { Alert } from "@/components/ui/alert";
import { buttonClasses } from "@/components/ui/button";
import { TextField } from "@/components/ui/field";
import { useModalDialog } from "@/components/ui/use-modal-dialog";
import { api, unwrap } from "@/lib/api/client";
import { fieldErrors, formError, hasCode } from "@/lib/api/problem";
import { cn } from "@/lib/cn";

/** Where the deleted user lands: signed out, on the homepage, with a short confirmation. */
export const DELETED_HREF = "/?deleted=1";

const dangerButton = (size: "sm" | "md", className?: string) =>
  buttonClasses("outline", size, cn("border-danger text-danger dark:border-danger", className));

/**
 * Settings → Delete account (SPEC §9 `DELETE /me`): what goes and what stays, then a confirmation
 * dialog. Brands re-enter their password; everyone types DELETE. Open deals (409 `active_deals`)
 * point to the deals list; success signs out (the API clears the cookie) and leaves for the homepage.
 */
export function DeleteAccount() {
  const me = useMe();
  const { t } = usePrefs();
  const s = t.pages.settings.deletion;
  const [open, setOpen] = useState(false);
  const role = me.user.role;
  const gone = role === "brand" ? s.goneBrand : s.goneCreator;

  return (
    <section aria-labelledby="delete-account-title" className="box @container rounded-3xl p-5 md:p-6">
      <h2 id="delete-account-title" className="font-display text-lg font-bold tracking-tight text-danger">
        {s.title}
      </h2>
      <p className="mt-1 text-sm leading-relaxed text-muted">{s.sub}</p>

      {/* Side by side only when the panel itself is wide (it shares the row with others on big screens). */}
      <div className="mt-5 grid gap-5 @lg:grid-cols-2">
        <div>
          <h3 className="text-sm font-semibold">{s.goneTitle}</h3>
          <ul className="mt-2 space-y-2 text-sm leading-relaxed">
            {gone.map((item) => (
              <li key={item} className="flex gap-2">
                <CircleMinus className="mt-0.5 size-4 shrink-0 text-danger" aria-hidden />
                <span>{item}</span>
              </li>
            ))}
          </ul>
        </div>
        <div>
          <h3 className="text-sm font-semibold">{s.keptTitle}</h3>
          <ul className="mt-2 space-y-2 text-sm leading-relaxed">
            {s.kept.map((item) => (
              <li key={item} className="flex gap-2">
                <CircleCheck className="mt-0.5 size-4 shrink-0 text-accent-text" aria-hidden />
                <span>{item}</span>
              </li>
            ))}
          </ul>
        </div>
      </div>

      <p className="mt-5 text-sm text-muted">
        {s.openDealsNote}{" "}
        <Link href="/data-deletion" className="font-semibold text-fg underline decoration-2 underline-offset-4 hover:text-accent-text">
          {s.moreLink}
        </Link>
      </p>
      <button type="button" onClick={() => setOpen(true)} className={dangerButton("sm", "mt-5")}>
        {s.start}
      </button>

      {open && <DeleteDialog role={role} onClose={() => setOpen(false)} />}
    </section>
  );
}

function DeleteDialog({ role, onClose }: { role: string; onClose: () => void }) {
  const { t } = usePrefs();
  const s = t.pages.settings.deletion;
  const ref = useRef<HTMLDialogElement>(null);
  const titleId = useId();
  const bodyId = useId();
  const needsPassword = role === "brand";
  const queryClient = useQueryClient();
  const router = useRouter();
  const [errors, setErrors] = useState<Partial<Record<"password" | "confirm", string>>>({});

  const remove = useMutation({
    mutationFn: (body: { password?: string; confirm: string }) => unwrap(api.DELETE("/api/v1/me", { body })),
    // The API cleared the cookie: drop every cached query, then land on the homepage (signed out).
    onSuccess: () => {
      queryClient.clear();
      router.replace(DELETED_HREF);
    },
    onError: (error) => setErrors(fieldErrors(error)),
  });
  const pending = remove.isPending || remove.isSuccess;

  useModalDialog(ref, true, onClose);

  function close() {
    if (!pending) onClose();
  }

  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (pending) return;
    const form = new FormData(event.currentTarget);
    const password = String(form.get("password") ?? "");
    const confirm = String(form.get("confirm") ?? "").trim();
    const found: typeof errors = {};
    if (needsPassword && !password) found.password = t.field.required;
    if (confirm !== s.confirmWord) found.confirm = s.confirmMismatch;
    setErrors(found);
    if (Object.keys(found).length) return remove.reset();
    remove.mutate(needsPassword ? { password, confirm } : { confirm });
  }

  const activeDeals = hasCode(remove.error, "active_deals");
  const message = activeDeals ? null : formError(remove.error, ["password", "confirm"], t);
  const dealsHref = role === "brand" ? "/brand/deals" : "/creator/offers";

  return (
    <dialog
      ref={ref}
      aria-labelledby={titleId}
      aria-describedby={bodyId}
      onCancel={(e) => {
        if (pending) e.preventDefault();
      }}
      onClick={(e) => {
        if (e.target === e.currentTarget) close();
      }}
      className="m-auto max-h-[calc(100dvh-2rem)] w-[min(32rem,calc(100vw-2rem))] max-w-none overflow-y-auto rounded-3xl border-2 border-ink bg-surface p-0 text-fg shadow-[6px_6px_0_0_var(--pop-shadow)] backdrop:bg-ink/75"
    >
      <form onSubmit={submit} noValidate className="p-6 md:p-7">
        <h2 id={titleId} className="font-display text-2xl font-extrabold leading-tight tracking-[-0.03em]">
          {s.dialogTitle}
        </h2>
        <p id={bodyId} className="mt-4 flex gap-3 rounded-2xl border-2 border-ink bg-chai px-4 py-3 text-sm font-medium leading-relaxed text-ink">
          <TriangleAlert className="mt-0.5 size-[18px] shrink-0" aria-hidden />
          {s.dialogBody}
        </p>

        <div className="mt-5 space-y-4">
          {needsPassword && (
            <TextField
              name="password"
              autoComplete="current-password"
              label={s.password}
              icon={<KeyRound />}
              error={errors.password}
              revealable
              required
              disabled={pending}
            />
          )}
          <TextField
            name="confirm"
            label={s.confirmLabel}
            hint={s.confirmHint}
            error={errors.confirm}
            autoComplete="off"
            autoCapitalize="characters"
            spellCheck={false}
            required
            disabled={pending}
          />
        </div>

        {activeDeals && (
          <Alert
            className="mt-5"
            title={s.openDealsTitle}
            action={
              <Link href={dealsHref} className={buttonClasses("outline", "sm", "border-ink text-ink dark:border-ink")}>
                {s.openDealsLink}
              </Link>
            }
          >
            {s.openDealsBody}
          </Alert>
        )}
        {message && (
          <Alert className="mt-5" tone="error">
            {message}
          </Alert>
        )}

        <div className="mt-6 flex flex-col-reverse gap-3 sm:flex-row sm:justify-end">
          <button type="button" onClick={close} disabled={pending} className={buttonClasses("ghost", "md")}>
            {s.cancel}
          </button>
          <button type="submit" disabled={pending} className={dangerButton("md")}>
            {pending && <LoaderCircle className="size-[18px] animate-spin" aria-hidden />}
            {pending ? s.submitting : s.submit}
          </button>
        </div>
      </form>
    </dialog>
  );
}
