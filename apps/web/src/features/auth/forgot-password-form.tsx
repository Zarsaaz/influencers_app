"use client";

import { useMutation } from "@tanstack/react-query";
import { Mail, MailCheck } from "lucide-react";
import Link from "next/link";
import { useState, type FormEvent } from "react";
import { useCopy } from "@/components/providers";
import { Alert } from "@/components/ui/alert";
import { TextField } from "@/components/ui/field";
import { api, unwrap } from "@/lib/api/client";
import { fieldErrors, formError } from "@/lib/api/problem";
import { fmt } from "@/i18n/format";
import { AuthCard, authLinkClass } from "./auth-card";
import { SubmitButton } from "./submit-button";
import { formValue, isEmail } from "./validate";

export function ForgotPasswordForm() {
  const all = useCopy();
  const t = all.auth.forgot;
  const [error, setError] = useState<string | undefined>();

  // Always 202, whether or not the account exists, so the form can't be used to probe emails.
  const forgot = useMutation({
    mutationFn: (email: string) => unwrap(api.POST("/api/v1/auth/forgot-password", { body: { email } })).then(() => email),
    onError: (err) => setError(fieldErrors(err).email),
  });

  function onSubmit(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    const email = formValue(new FormData(e.currentTarget), "email").trim();
    if (!isEmail(email)) return setError(all.field.email);
    setError(undefined);
    forgot.mutate(email);
  }

  const back = (
    <Link href="/signin" className={authLinkClass}>
      {t.backToSignin}
    </Link>
  );

  if (forgot.isSuccess) {
    return (
      <AuthCard title={t.sentTitle} footer={back}>
        <div className="flex gap-4">
          <span className="grid size-12 shrink-0 place-items-center rounded-full border-2 border-ink bg-volt text-ink" aria-hidden>
            <MailCheck className="size-6" />
          </span>
          <p className="leading-relaxed text-muted" role="status">
            {fmt(t.sentBody, { email: forgot.data })}
          </p>
        </div>
        <button
          type="button"
          onClick={() => forgot.reset()}
          className="mt-6 text-sm font-semibold underline decoration-2 underline-offset-4 hover:text-accent-text"
        >
          {t.again}
        </button>
      </AuthCard>
    );
  }

  const formMessage = formError(forgot.error, ["email"], all);

  return (
    <AuthCard title={t.title} sub={t.sub} footer={back}>
      <form noValidate onSubmit={onSubmit} className="space-y-4">
        <TextField
          name="email"
          type="email"
          inputMode="email"
          autoComplete="email"
          label={all.common.email}
          icon={<Mail />}
          error={error}
          required
        />
        {formMessage && <Alert tone="error">{formMessage}</Alert>}
        <SubmitButton pending={forgot.isPending} label={t.submit} pendingLabel={t.submitting} />
      </form>
    </AuthCard>
  );
}
