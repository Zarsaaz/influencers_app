"use client";

import { useMutation } from "@tanstack/react-query";
import { KeyRound, Mail, ShieldCheck } from "lucide-react";
import { useRouter } from "next/navigation";
import { useState, type FormEvent } from "react";
import { LangSwitch, ThemeToggle } from "@/components/layout/prefs-controls";
import { Logo } from "@/components/layout/logo";
import { useCopy } from "@/components/providers";
import { Alert } from "@/components/ui/alert";
import { TextField } from "@/components/ui/field";
import { SubmitButton } from "@/features/auth/submit-button";
import { formValue, isEmail } from "@/features/auth/validate";
import { fmt } from "@/i18n/format";
import { ApiError } from "@/lib/api/client";
import { problemMessage } from "@/lib/api/problem";
import { signInOwner } from "./api";

type Errors = Partial<Record<"email" | "password", string>>;

/**
 * /owner/signin: email + password for the platform owner. Every wrong pair gets the same generic
 * line (the API never says which half was wrong); too many tries get the wait time when we know it.
 */
export function OwnerSigninForm({ expired }: { expired: boolean }) {
  const all = useCopy();
  const t = all.owner.signin;
  const router = useRouter();
  const [errors, setErrors] = useState<Errors>({});

  const signin = useMutation({
    mutationFn: signInOwner,
    onSuccess: () => {
      window.scrollTo(0, 0);
      router.replace("/owner");
    },
  });

  function onSubmit(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    const form = new FormData(e.currentTarget);
    const email = formValue(form, "email").trim();
    const password = formValue(form, "password");
    const found: Errors = {};
    if (!isEmail(email)) found.email = all.field.email;
    if (!password) found.password = all.field.required;
    setErrors(found);
    if (Object.keys(found).length) return signin.reset();
    signin.mutate({ email, password });
  }

  const error = signin.error;
  const message = !error
    ? null
    : error instanceof ApiError && (error.status === 401 || error.status === 422 || error.code === "validation_failed")
      ? t.invalid
      : error instanceof ApiError && error.status === 429
        ? error.retryAfter
          ? fmt(t.rateLimitedFor, { minutes: Math.max(1, Math.ceil(error.retryAfter / 60)) })
          : t.rateLimited
        : problemMessage(error, all);

  return (
    <div className="flex min-h-dvh flex-col">
      <header className="flex h-16 items-center gap-2 px-4 md:px-8">
        <span className="text-xl md:text-2xl">
          <Logo />
        </span>
        <div className="ml-auto flex items-center gap-1 sm:gap-2">
          <LangSwitch pillId="lang-pill-owner-signin" />
          <ThemeToggle />
        </div>
      </header>
      <main id="main" tabIndex={-1} className="outline-none flex flex-1 justify-center px-4 pb-16 pt-4 md:items-center md:pb-24 md:pt-0">
        <div className="w-full max-w-md">
          <section className="box p-6 md:p-8">
            <span className="inline-flex h-8 items-center gap-1.5 rounded-full border-2 border-ink bg-lilac px-3 text-xs font-bold text-ink">
              <ShieldCheck className="size-4" aria-hidden /> {t.badge}
            </span>
            <h1 className="mt-4 font-display text-3xl font-extrabold leading-[1.05] tracking-[-0.04em] md:text-4xl">
              {t.title}
            </h1>
            <p className="mt-2 leading-relaxed text-muted">{t.sub}</p>

            {expired && !error && (
              <Alert tone="info" className="mt-6">
                {t.expired}
              </Alert>
            )}

            <form noValidate onSubmit={onSubmit} className="mt-7 space-y-4">
              <TextField
                name="email"
                type="email"
                autoComplete="username"
                inputMode="email"
                label={all.common.email}
                icon={<Mail />}
                error={errors.email}
                required
              />
              <TextField
                name="password"
                autoComplete="current-password"
                label={all.common.password}
                icon={<KeyRound />}
                error={errors.password}
                revealable
                required
              />
              {message && <Alert tone="error">{message}</Alert>}
              <SubmitButton pending={signin.isPending || signin.isSuccess} label={t.submit} pendingLabel={t.submitting} />
            </form>
          </section>
        </div>
      </main>
    </div>
  );
}
