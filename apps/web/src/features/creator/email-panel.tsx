"use client";

import { Mail, MailCheck } from "lucide-react";
import { useState, type FormEvent } from "react";
import { useMe } from "@/components/app/me-context";
import { Panel } from "@/components/app/page-parts";
import { useCopy } from "@/components/providers";
import { Alert } from "@/components/ui/alert";
import { buttonClasses } from "@/components/ui/button";
import { TextField } from "@/components/ui/field";
import { isEmail } from "@/features/auth/validate";
import { useResendVerification } from "@/features/auth/use-resend-verification";
import { fmt } from "@/i18n/format";
import { fieldErrors, hasCode, problemMessage } from "@/lib/api/problem";
import { cn } from "@/lib/cn";
import { useAddEmail } from "./api";

/** /creator/profile: add an email, see whether it's verified, resend the link, or change it. */
export function EmailPanel() {
  const me = useMe();
  const all = useCopy();
  const t = all.profilePage;
  const current = me.user.email;
  const verified = Boolean(me.user.email_verified_at);
  const [editing, setEditing] = useState(!current);
  const [value, setValue] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [sentTo, setSentTo] = useState<string | null>(null);
  const add = useAddEmail();
  const resend = useResendVerification();

  function onSubmit(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    const email = value.trim().toLowerCase();
    if (!isEmail(email)) return setError(all.field.email);
    setError(null);
    add.mutate(email, {
      onSuccess: () => {
        setSentTo(email);
        setEditing(false);
        setValue("");
        resend.reset();
      },
      onError: (err) =>
        setError(
          hasCode(err, "email_taken")
            ? all.profileForm.errors.emailTaken
            : (fieldErrors(err).email ?? problemMessage(err, all)),
        ),
    });
  }

  return (
    <Panel title={t.emailTitle}>
      {current && !editing && (
        <div className="flex flex-wrap items-center gap-2">
          <MailCheck className="size-[18px] shrink-0 text-muted" aria-hidden />
          <span className="min-w-0 break-all font-semibold">{current}</span>
          <span
            className={cn(
              "rounded-full border-2 border-ink px-2 py-0.5 text-xs font-semibold text-ink",
              verified ? "bg-volt" : "bg-chai",
            )}
          >
            {verified ? t.verified : t.unverified}
          </span>
        </div>
      )}

      {!current && !editing && <p className="text-sm text-muted">{t.emailNone}</p>}

      {sentTo && !editing && (
        <Alert tone="success" className="mt-4">
          {fmt(t.emailSent, { email: sentTo })}
        </Alert>
      )}

      {editing ? (
        <form noValidate onSubmit={onSubmit} className="space-y-3">
          {!current && <p className="text-sm text-muted">{t.emailNone}</p>}
          <TextField
            label={all.common.email}
            type="email"
            inputMode="email"
            autoComplete="email"
            icon={<Mail />}
            value={value}
            onChange={(e) => setValue(e.target.value)}
            error={error ?? undefined}
            required
          />
          <div className="flex flex-wrap gap-3">
            <button type="submit" disabled={add.isPending} className={buttonClasses("volt", "sm")}>
              {add.isPending ? t.emailSaving : t.emailSave}
            </button>
            {current && (
              <button
                type="button"
                onClick={() => {
                  setEditing(false);
                  setError(null);
                }}
                className={buttonClasses("ghost", "sm")}
              >
                {t.emailCancel}
              </button>
            )}
          </div>
        </form>
      ) : (
        <div className="mt-4 flex flex-wrap items-center gap-3">
          {current && !verified && !sentTo && (
            <button
              type="button"
              onClick={() => resend.mutate()}
              disabled={resend.isPending || resend.isSuccess}
              className={buttonClasses("outline", "sm")}
            >
              {resend.isPending ? all.dashboard.verifySending : t.emailResend}
            </button>
          )}
          <button type="button" onClick={() => setEditing(true)} className={buttonClasses("ghost", "sm")}>
            {current ? t.emailChange : t.emailAdd}
          </button>
        </div>
      )}

      <p aria-live="polite" className="mt-2 text-sm">
        {resend.isSuccess && <span className="text-muted">{t.emailResent}</span>}
        {resend.isError && <span className="font-medium text-danger">{problemMessage(resend.error, all)}</span>}
      </p>
    </Panel>
  );
}

/** Dashboard note while a creator's email waits for confirmation (offer alerts need it). */
export function VerifyEmailNote() {
  const me = useMe();
  const all = useCopy();
  const t = all.dashboard;
  const resend = useResendVerification();
  if (!me.user.email || me.user.email_verified_at) return null;

  return (
    <Alert
      tone="info"
      title={t.verifyTitle}
      className="mb-6"
      action={
        resend.isSuccess ? (
          <p className="font-semibold">{t.verifySent}</p>
        ) : (
          <button
            type="button"
            onClick={() => resend.mutate()}
            disabled={resend.isPending}
            className={buttonClasses("outline", "sm")}
          >
            {resend.isPending ? t.verifySending : t.verifyResend}
          </button>
        )
      }
    >
      {fmt(t.verifyBody, { email: me.user.email })}
      {resend.isError && <span className="mt-1 block font-semibold text-danger">{problemMessage(resend.error, all)}</span>}
    </Alert>
  );
}
