"use client";

import { useMutation } from "@tanstack/react-query";
import { CircleCheck, KeyRound } from "lucide-react";
import Link from "next/link";
import { useState, type FormEvent } from "react";
import { useCopy } from "@/components/providers";
import { Alert } from "@/components/ui/alert";
import { buttonClasses } from "@/components/ui/button";
import { TextField } from "@/components/ui/field";
import { api, unwrap } from "@/lib/api/client";
import { fieldErrors, formError, hasCode } from "@/lib/api/problem";
import { AuthCard, authLinkClass } from "./auth-card";
import { SubmitButton } from "./submit-button";
import { formValue, isPasswordLength, PASSWORD_MAX } from "./validate";

type Errors = Partial<Record<"password" | "confirm", string>>;

export function ResetPasswordForm({ token }: { token: string | null }) {
  const all = useCopy();
  const t = all.auth.reset;
  const [errors, setErrors] = useState<Errors>({});

  const reset = useMutation({
    mutationFn: (password: string) =>
      unwrap(api.POST("/api/v1/auth/reset-password", { body: { token: token ?? "", password } })),
    onError: (err) => setErrors({ password: fieldErrors(err).password }),
  });

  const requestNew = (
    <Link href="/forgot-password" className={buttonClasses("volt", "md", "w-full")}>
      {t.requestNew}
    </Link>
  );

  if (!token) {
    return (
      <AuthCard title={t.missingTitle} sub={t.missingBody}>
        {requestNew}
      </AuthCard>
    );
  }

  if (reset.isSuccess) {
    return (
      <AuthCard title={t.successTitle}>
        <div className="flex gap-4">
          <span className="grid size-12 shrink-0 place-items-center rounded-full border-2 border-ink bg-volt text-ink" aria-hidden>
            <CircleCheck className="size-6" />
          </span>
          <p className="leading-relaxed text-muted" role="status">
            {t.successBody}
          </p>
        </div>
        <Link href="/signin" className={buttonClasses("volt", "md", "mt-7 w-full")}>
          {t.goSignin}
        </Link>
      </AuthCard>
    );
  }

  function onSubmit(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    const form = new FormData(e.currentTarget);
    const password = formValue(form, "password");
    const confirm = formValue(form, "confirm");
    const found: Errors = {};
    if (!isPasswordLength(password)) found.password = all.field.passwordLength;
    else if (password !== confirm) found.confirm = all.field.passwordMatch;
    setErrors(found);
    if (Object.keys(found).length) return reset.reset();
    reset.mutate(password);
  }

  const expired = hasCode(reset.error, "invalid_token");
  const formMessage = formError(reset.error, ["password"], all);

  return (
    <AuthCard
      title={t.title}
      sub={t.sub}
      footer={
        <Link href="/signin" className={authLinkClass}>
          {all.auth.forgot.backToSignin}
        </Link>
      }
    >
      <form noValidate onSubmit={onSubmit} className="space-y-4">
        <TextField
          name="password"
          autoComplete="new-password"
          label={t.password}
          icon={<KeyRound />}
          error={errors.password}
          hint={all.auth.signup.passwordHint}
          maxLength={PASSWORD_MAX}
          revealable
          required
        />
        <TextField
          name="confirm"
          autoComplete="new-password"
          label={t.confirm}
          icon={<KeyRound />}
          error={errors.confirm}
          maxLength={PASSWORD_MAX}
          revealable
          required
        />
        {formMessage && (
          <Alert
            tone="error"
            action={
              expired ? (
                <Link href="/forgot-password" className="font-semibold underline decoration-2 underline-offset-4">
                  {t.requestNew}
                </Link>
              ) : undefined
            }
          >
            {formMessage}
          </Alert>
        )}
        <SubmitButton pending={reset.isPending} label={t.submit} pendingLabel={t.submitting} />
      </form>
    </AuthCard>
  );
}
