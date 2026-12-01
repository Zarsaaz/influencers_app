"use client";

import { useMutation } from "@tanstack/react-query";
import { BadgeCheck, KeyRound, Mail, Megaphone, Store } from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useState, type FormEvent, type ReactNode } from "react";
import { useCopy } from "@/components/providers";
import { Alert } from "@/components/ui/alert";
import { TextField } from "@/components/ui/field";
import { api, unwrap } from "@/lib/api/client";
import { fieldErrors, formError, hasCode } from "@/lib/api/problem";
import { cn } from "@/lib/cn";
import { roleHome, safeNext, signinUrl } from "@/lib/auth/routes";
import { AuthCard, authLinkClass } from "./auth-card";
import { InstagramButton } from "./instagram-button";
import { SubmitButton } from "./submit-button";
import { formValue, isEmail, isPasswordLength } from "./validate";

export type SignupRole = "brand" | "creator";
type Field = "brand_name" | "email" | "password";
const FIELDS: readonly Field[] = ["brand_name", "email", "password"];

export function SignupForm({ initialRole, next }: { initialRole: SignupRole | null; next: string | null }) {
  const all = useCopy();
  const t = all.auth.signup;
  const [role, setRole] = useState<SignupRole | null>(initialRole);

  function pick(r: SignupRole) {
    setRole(r);
    // Keep the choice in the URL (refresh/back) without a server round trip.
    const url = new URL(window.location.href);
    url.searchParams.set("role", r);
    window.history.replaceState(null, "", url);
  }

  return (
    <AuthCard
      title={t.title}
      sub={t.sub}
      footer={
        <>
          {t.haveAccount}{" "}
          <Link href={signinUrl(next)} className={authLinkClass}>
            {t.signinLink}
          </Link>
        </>
      }
    >
      <fieldset>
        <legend className="mb-2 text-sm font-semibold">{t.roleLabel}</legend>
        <div className="grid grid-cols-2 gap-3">
          <RoleOption
            value="creator"
            checked={role === "creator"}
            onPick={pick}
            icon={<BadgeCheck />}
            title={t.creator}
            hint={t.creatorHint}
          />
          <RoleOption
            value="brand"
            checked={role === "brand"}
            onPick={pick}
            icon={<Megaphone />}
            title={t.brand}
            hint={t.brandHint}
          />
        </div>
      </fieldset>

      {role === "brand" && <BrandSignup next={next} />}
      {role === "creator" && (
        <div className="mt-6 rounded-2xl bg-surface-2 p-4">
          <p className="font-semibold">{t.creatorTitle}</p>
          <p className="mt-1 text-sm leading-relaxed text-muted">{t.creatorBody}</p>
          <p className="mt-3 text-sm font-medium">{t.creatorNeeds}</p>
          <InstagramButton label={t.creatorCta} next={safeNext(next) ?? "/creator"} className="mt-4" />
        </div>
      )}
    </AuthCard>
  );
}

/** A big radio card. Real <input type="radio"> so arrow keys and screen readers just work. */
function RoleOption({
  value,
  checked,
  onPick,
  icon,
  title,
  hint,
}: {
  value: SignupRole;
  checked: boolean;
  onPick: (r: SignupRole) => void;
  icon: ReactNode;
  title: string;
  hint: string;
}) {
  return (
    <label
      className={cn(
        "relative flex cursor-pointer flex-col gap-1 rounded-2xl border-2 p-4 transition-[background-color,border-color,box-shadow] duration-150",
        "has-[:focus-visible]:outline has-[:focus-visible]:outline-3 has-[:focus-visible]:outline-offset-2 has-[:focus-visible]:outline-[var(--focus)]",
        checked
          ? "border-ink bg-volt text-ink shadow-[3px_3px_0_0_var(--pop-shadow)]"
          : "border-line bg-bg hover:bg-surface-2",
      )}
    >
      <input
        type="radio"
        name="role"
        value={value}
        checked={checked}
        onChange={() => onPick(value)}
        className="sr-only"
      />
      <span className={cn("[&>svg]:size-5", checked ? "text-ink" : "text-accent-text")} aria-hidden>
        {icon}
      </span>
      <span className="font-display text-lg font-bold tracking-tight">{title}</span>
      <span className={cn("text-sm leading-snug", checked ? "text-ink" : "text-muted")}>{hint}</span>
    </label>
  );
}

function BrandSignup({ next }: { next: string | null }) {
  const all = useCopy();
  const t = all.auth.signup;
  const [errors, setErrors] = useState<Partial<Record<Field, string>>>({});
  const router = useRouter();

  const signup = useMutation({
    mutationFn: (body: { email: string; password: string; brand_name: string }) =>
      unwrap(api.POST("/api/v1/auth/brand/signup", { body })),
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
    const body = {
      brand_name: formValue(form, "brand_name").trim(),
      email: formValue(form, "email").trim(),
      password: formValue(form, "password"),
    };
    const found: Partial<Record<Field, string>> = {};
    if (body.brand_name.length < 2 || body.brand_name.length > 80) found.brand_name = all.field.brandName;
    if (!isEmail(body.email)) found.email = all.field.email;
    if (!isPasswordLength(body.password)) found.password = all.field.passwordLength;
    setErrors(found);
    if (Object.keys(found).length) return signup.reset();
    signup.mutate(body);
  }

  const formMessage = formError(signup.error, FIELDS, all);

  return (
    <form noValidate onSubmit={onSubmit} className="mt-6 space-y-4">
      <TextField
        name="brand_name"
        autoComplete="organization"
        label={t.brandName}
        icon={<Store />}
        error={errors.brand_name}
        maxLength={80}
        required
      />
      <TextField
        name="email"
        type="email"
        inputMode="email"
        autoComplete="email"
        label={t.email}
        icon={<Mail />}
        error={errors.email}
        required
      />
      <TextField
        name="password"
        autoComplete="new-password"
        label={all.common.password}
        icon={<KeyRound />}
        error={errors.password}
        hint={t.passwordHint}
        maxLength={128}
        revealable
        required
      />

      {formMessage && (
        <Alert
          tone="error"
          action={
            hasCode(signup.error, "email_taken") ? (
              <Link href="/signin" className="font-semibold underline decoration-2 underline-offset-4">
                {t.signinLink}
              </Link>
            ) : undefined
          }
        >
          {formMessage}
        </Alert>
      )}

      <SubmitButton pending={signup.isPending || signup.isSuccess} label={t.submit} pendingLabel={t.submitting} />
      <p className="text-center text-xs leading-relaxed text-muted">{t.terms}</p>
    </form>
  );
}
