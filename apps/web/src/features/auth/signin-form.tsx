"use client";

import { useMutation } from "@tanstack/react-query";
import { KeyRound, Mail, Smartphone } from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useState, type FormEvent } from "react";
import { useCopy } from "@/components/providers";
import { Alert } from "@/components/ui/alert";
import { TextField } from "@/components/ui/field";
import { api, unwrap } from "@/lib/api/client";
import { fieldErrors, formError } from "@/lib/api/problem";
import { roleHome, safeNext } from "@/lib/auth/routes";
import { AuthCard, authLinkClass } from "./auth-card";
import { InstagramButton } from "./instagram-button";
import { SubmitButton } from "./submit-button";
import { formValue, isEmail } from "./validate";

type Errors = Partial<Record<"email" | "password", string>>;

export function SigninForm({ next, error }: { next: string | null; error: string | null }) {
  const all = useCopy();
  const t = all.auth.signin;
  const [errors, setErrors] = useState<Errors>({});
  const router = useRouter();

  const signin = useMutation({
    mutationFn: (body: { email: string; password: string }) => unwrap(api.POST("/api/v1/auth/signin", { body })),
    // Server layouts read the fresh session cookie on this navigation. Start the app at the top
    // (a phone keyboard often leaves the form scrolled, which would hide the shell's banner).
    onSuccess: (me) => {
      window.scrollTo(0, 0);
      router.replace(safeNext(next) ?? roleHome(me.user.role));
    },
    onError: (err) => setErrors(fieldErrors(err)),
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

  const formMessage = formError(signin.error, ["email", "password"], all);

  // A creator bounced for having a personal Instagram: the whole card explains how to fix it.
  if (error === "ig_personal_account") return <PersonalAccountExplainer next={next} />;

  return (
    <AuthCard
      title={t.title}
      sub={t.sub}
      footer={
        <>
          {t.noAccount}{" "}
          <Link href="/signup" className={authLinkClass}>
            {t.signupLink}
          </Link>
        </>
      }
    >
      {error && <QueryError code={error} next={next} />}

      <form noValidate onSubmit={onSubmit} className="space-y-4">
        <TextField
          name="email"
          type="email"
          autoComplete="email"
          inputMode="email"
          label={all.common.email}
          icon={<Mail />}
          error={errors.email}
          required
        />
        <div>
          <TextField
            name="password"
            autoComplete="current-password"
            label={all.common.password}
            icon={<KeyRound />}
            error={errors.password}
            revealable
            required
          />
          <p className="mt-2 text-right text-sm">
            <Link href="/forgot-password" className={authLinkClass}>
              {t.forgot}
            </Link>
          </p>
        </div>

        {formMessage && <Alert tone="error">{formMessage}</Alert>}

        <SubmitButton pending={signin.isPending || signin.isSuccess} label={t.submit} pendingLabel={t.submitting} />
      </form>

      <div className="mt-7 rounded-2xl bg-surface-2 p-4">
        <p className="font-semibold">{t.creatorTitle}</p>
        <p className="mt-1 text-sm leading-relaxed text-muted">{t.creatorBody}</p>
        <InstagramButton label={t.creatorCta} next={safeNext(next) ?? "/creator"} variant="outline" className="mt-4" />
      </div>
    </AuthCard>
  );
}

/** Messages for `?error=` codes (mostly from the Instagram callback in C2). */
function QueryError({ code, next }: { code: string; next: string | null }) {
  const all = useCopy();
  const t = all.auth.signin;
  // Instagram hiccups (expired state, cancelled, no answer) get a one-tap retry of the same flow.
  const retry = code.startsWith("ig_");
  return (
    <Alert
      tone="error"
      className="mb-6"
      action={
        retry ? (
          <InstagramButton label={all.common.retry} next={safeNext(next) ?? "/creator"} variant="outline" />
        ) : undefined
      }
    >
      {t.queryErrors[code] ?? t.queryErrorGeneric}
    </Alert>
  );
}

/**
 * `?error=ig_personal_account`: why a professional account is needed, the three taps to switch for
 * free, and a way straight back into the Instagram flow. Brands still get a link to the email form.
 */
function PersonalAccountExplainer({ next }: { next: string | null }) {
  const t = useCopy().auth.signin;
  return (
    <AuthCard
      title={t.igPersonalTitle}
      sub={t.igPersonalBody}
      footer={
        <>
          {t.igPersonalBrandNote}{" "}
          <Link href="/signin" className={authLinkClass}>
            {t.igPersonalBrandLink}
          </Link>
        </>
      }
    >
      <section
        aria-labelledby="ig-steps-title"
        className="rounded-3xl border-2 border-ink bg-lilac p-5 text-ink shadow-[4px_4px_0_0_var(--pop-shadow)]"
      >
        <h2 id="ig-steps-title" className="flex items-center gap-2 font-display text-lg font-bold tracking-tight">
          <Smartphone className="size-5 shrink-0" aria-hidden /> {t.igPersonalStepsTitle}
        </h2>
        <ol className="mt-4 space-y-3.5">
          {t.igPersonalSteps.map((step, i) => (
            <li key={step} className="flex gap-3 text-sm leading-relaxed">
              <span className="grid size-7 shrink-0 place-items-center rounded-full border-2 border-ink bg-cream font-mono text-xs font-semibold">
                {i + 1}
              </span>
              <span className="pt-0.5">{step}</span>
            </li>
          ))}
        </ol>
      </section>
      <InstagramButton label={t.igPersonalCta} next={safeNext(next) ?? "/creator"} className="mt-6" />
      <p className="mt-3 text-center text-sm text-muted">{t.igPersonalNote}</p>
    </AuthCard>
  );
}
