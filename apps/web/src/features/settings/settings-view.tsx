"use client";

import { useMutation } from "@tanstack/react-query";
import { KeyRound } from "lucide-react";
import { motion } from "motion/react";
import Link from "next/link";
import { useRef, useState, type FormEvent, type KeyboardEvent, type ReactNode } from "react";
import { useMe } from "@/components/app/me-context";
import { PageHeader, Panel } from "@/components/app/page-parts";
import { usePrefs } from "@/components/providers";
import { Alert } from "@/components/ui/alert";
import { buttonClasses } from "@/components/ui/button";
import { TextField } from "@/components/ui/field";
import { formValue, isPasswordLength, PASSWORD_MAX } from "@/features/auth/validate";
import { api, unwrap } from "@/lib/api/client";
import { fieldErrors, formError } from "@/lib/api/problem";
import { cn } from "@/lib/cn";
import type { Lang, Theme } from "@/lib/site";
import { DeleteAccount } from "./delete-account";

export function SettingsView() {
  const me = useMe();
  const { t } = usePrefs();
  const s = t.pages.settings;
  const verified = Boolean(me.user.email_verified_at);
  // Creators sign in with Instagram and have no password to change.
  const hasPassword = me.user.role !== "creator";

  const canDelete = me.user.role !== "admin";
  const groups = 1 + Number(hasPassword) + Number(canDelete);

  return (
    <>
      <PageHeader title={s.title} sub={s.sub} />
      {/*
        Sized by the room beside the sidebar: one column when narrow, then two (who-you-are and looks
        on the left, password and deletion stacked on the right), then, with all three groups, a row of three.
      */}
      <div className="@container">
        <div
          className={cn(
            "grid gap-6 @3xl:grid-cols-2 @3xl:items-start",
            groups === 3 && "@min-[84rem]:grid-cols-3",
          )}
        >
          <div className={cn("flex min-w-0 flex-col gap-6", groups === 3 && "@3xl:row-span-2 @min-[84rem]:row-span-1")}>
            <Panel title={s.accountTitle}>
              <dl className="divide-y-[length:var(--box-border)] divide-line text-sm">
                <div className="flex flex-wrap items-center justify-between gap-2 pb-3">
                  <dt className="text-muted">{s.email}</dt>
                  <dd className="flex min-w-0 items-center gap-2 font-semibold">
                    <span className="truncate">{me.user.email ?? s.noEmail}</span>
                    {me.user.email && (
                      <span
                        className={cn(
                          "rounded-full border-2 px-2 py-0.5 text-xs font-semibold",
                          verified ? "border-ink bg-volt text-ink" : "border-ink bg-chai text-ink",
                        )}
                      >
                        {verified ? s.verified : s.unverified}
                      </span>
                    )}
                  </dd>
                </div>
                <div className="flex items-center justify-between gap-2 pt-3">
                  <dt className="text-muted">{s.role}</dt>
                  <dd className="font-semibold">{t.shell.roles[me.user.role] ?? me.user.role}</dd>
                </div>
              </dl>
              {/* Creators add or change their email next to their profile (it drives offer alerts). */}
              {me.user.role === "creator" && (
                <p className="mt-4 text-sm text-muted">
                  {s.creatorEmailNote}{" "}
                  <Link href="/creator/profile" className="font-semibold text-fg underline decoration-2 underline-offset-4 hover:text-accent-text">
                    {s.creatorEmailLink}
                  </Link>
                </p>
              )}
            </Panel>

            <Panel title={s.appearanceTitle}>
              <div className="space-y-5">
                <PrefRow label={s.themeLabel}>
                  <Segmented<Theme>
                    name="theme"
                    options={[
                      { id: "dark", label: t.shell.dark },
                      { id: "light", label: t.shell.light },
                    ]}
                  />
                </PrefRow>
                <PrefRow label={s.languageLabel}>
                  <Segmented<Lang>
                    name="lang"
                    options={[
                      { id: "en", label: s.english },
                      { id: "ur", label: s.urdu },
                    ]}
                  />
                </PrefRow>
              </div>
            </Panel>
          </div>

          {hasPassword && (
            <div className="min-w-0">
              <ChangePassword />
            </div>
          )}
          {/* Admins are removed by another admin, not from here. */}
          {canDelete && (
            <div className="min-w-0">
              <DeleteAccount />
            </div>
          )}
        </div>
      </div>
    </>
  );
}

function ChangePassword() {
  const { t } = usePrefs();
  const s = t.pages.settings;
  const formRef = useRef<HTMLFormElement>(null);
  const [errors, setErrors] = useState<Partial<Record<"current_password" | "new_password", string>>>({});

  const change = useMutation({
    mutationFn: (body: { current_password: string; new_password: string }) =>
      unwrap(api.POST("/api/v1/me/password", { body })),
    onSuccess: () => formRef.current?.reset(),
    onError: (err) => setErrors(fieldErrors(err)),
  });

  function onSubmit(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    const form = new FormData(e.currentTarget);
    const body = { current_password: formValue(form, "current_password"), new_password: formValue(form, "new_password") };
    const found: typeof errors = {};
    if (!body.current_password) found.current_password = t.field.required;
    if (!isPasswordLength(body.new_password)) found.new_password = t.field.passwordLength;
    setErrors(found);
    if (Object.keys(found).length) return change.reset();
    change.mutate(body);
  }

  const formMessage = formError(change.error, ["current_password", "new_password"], t);

  return (
    <Panel title={s.passwordTitle}>
      <p className="-mt-2 mb-5 text-sm text-muted">{s.passwordSub}</p>
      <form ref={formRef} noValidate onSubmit={onSubmit} className="space-y-4">
        <TextField
          name="current_password"
          autoComplete="current-password"
          label={s.current}
          icon={<KeyRound />}
          error={errors.current_password}
          revealable
          required
        />
        <TextField
          name="new_password"
          autoComplete="new-password"
          label={s.next}
          icon={<KeyRound />}
          error={errors.new_password}
          hint={t.auth.signup.passwordHint}
          maxLength={PASSWORD_MAX}
          revealable
          required
        />
        {formMessage && <Alert tone="error">{formMessage}</Alert>}
        {change.isSuccess && <Alert tone="success">{s.success}</Alert>}
        <button type="submit" disabled={change.isPending} className={buttonClasses("volt", "sm")}>
          {change.isPending ? s.submitting : s.submit}
        </button>
      </form>
    </Panel>
  );
}

function PrefRow({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="flex flex-wrap items-center justify-between gap-3">
      <span className="text-sm font-semibold">{label}</span>
      {children}
    </div>
  );
}

/** Two-option radio group bound to the theme or language preference. */
function Segmented<T extends Theme | Lang>({ name, options }: { name: "theme" | "lang"; options: { id: T; label: string }[] }) {
  const prefs = usePrefs();
  const value = name === "theme" ? prefs.theme : prefs.lang;
  const set = (v: T) => (name === "theme" ? prefs.setTheme(v as Theme) : prefs.setLang(v as Lang));
  const label = name === "theme" ? prefs.t.pages.settings.themeLabel : prefs.t.pages.settings.languageLabel;
  const refs = useRef<(HTMLButtonElement | null)[]>([]);

  // A radio group is one tab stop; arrow keys move and select (WAI-ARIA radio group).
  function onKeyDown(e: KeyboardEvent<HTMLDivElement>) {
    if (!["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown", "Home", "End"].includes(e.key)) return;
    e.preventDefault();
    const i = Math.max(0, options.findIndex((o) => o.id === value));
    const step = e.key === "ArrowLeft" || e.key === "ArrowUp" ? -1 : 1;
    const next = e.key === "Home" ? 0 : e.key === "End" ? options.length - 1 : (i + step + options.length) % options.length;
    const option = options[next];
    if (!option) return;
    set(option.id);
    refs.current[next]?.focus();
  }

  return (
    <div role="radiogroup" aria-label={label} onKeyDown={onKeyDown} className="flex rounded-full bg-surface-2 p-1">
      {options.map((o, i) => (
        <button
          key={o.id}
          ref={(el) => {
            refs.current[i] = el;
          }}
          type="button"
          role="radio"
          aria-checked={value === o.id}
          tabIndex={value === o.id ? 0 : -1}
          onClick={() => set(o.id)}
          data-impeccable-ignore="low-contrast"
          className={cn(
            "tap-target relative z-10 h-9 rounded-full px-4 text-sm font-semibold transition-colors",
            value === o.id ? "text-ink" : "text-muted hover:text-fg",
          )}
        >
          {value === o.id && (
            <motion.span
              layoutId={`settings-${name}-pill`}
              className="absolute inset-0 -z-10 rounded-full bg-volt"
              transition={{ type: "spring", stiffness: 420, damping: 32 }}
            />
          )}
          {o.label}
        </button>
      ))}
    </div>
  );
}
