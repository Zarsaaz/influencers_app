"use client";

import { useMutation } from "@tanstack/react-query";
import { KeyRound, Mail } from "lucide-react";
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
  const t = useCopy().auth.signin;
  if (code === "ig_personal_account") {
    return (
      <Alert
        tone="info"
        title={t.igPersonalTitle}
        className="mb-6"
        action={<InstagramButton label={t.igPersonalCta} next={safeNext(next) ?? "/creator"} />}
      >
        {t.igPersonalBody}
      </Alert>
    );
  }
  return (
    <Alert tone="error" className="mb-6">
      {t.queryErrors[code] ?? t.queryErrorGeneric}
    </Alert>
  );
}
