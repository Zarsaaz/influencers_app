"use client";

import { useMutation } from "@tanstack/react-query";
import { Check, LoaderCircle, Mail, MapPin, RefreshCw, UserRound } from "lucide-react";
import { useRouter } from "next/navigation";
import { useId, useRef, useState, type FormEvent, type ReactNode } from "react";
import { asideGrid, FormColumns, stickyAside } from "@/components/app/form-layout";
import { useMe } from "@/components/app/me-context";
import { Panel } from "@/components/app/page-parts";
import { usePrefs } from "@/components/providers";
import { Alert } from "@/components/ui/alert";
import { buttonClasses } from "@/components/ui/button";
import { SelectField, TextAreaField, TextField } from "@/components/ui/field";
import { Switch } from "@/components/ui/switch";
import { isEmail } from "@/features/auth/validate";
import { fmt } from "@/i18n/format";
import { fieldErrors, formError, hasCode } from "@/lib/api/problem";
import type { CreatorProfileInput, Me, Options } from "@/lib/api/types";
import { cn } from "@/lib/cn";
import { paisaToRupeeInput, parseRupees, previewRupees, rupeesToPaisa } from "@/lib/money";
import { useAddEmail, useOptions, useSaveCreatorProfile } from "./api";
import { CreatorPreview } from "./creator-preview";
import { optionLabel } from "./labels";

export const DISPLAY_NAME_MAX = 60;
export const BIO_MAX = 1000;

const RATE_KINDS = [
  { field: "rate_reel_paisa", label: "rateReel" },
  { field: "rate_story_paisa", label: "rateStory" },
  { field: "rate_post_paisa", label: "ratePost" },
] as const;
type RateField = (typeof RATE_KINDS)[number]["field"];

type Errors = Partial<Record<keyof CreatorProfileInput | "email", string>>;
const INLINE_FIELDS = [
  "display_name",
  "niche",
  "city",
  "bio",
  "rate_reel_paisa",
  "rate_story_paisa",
  "rate_post_paisa",
  "paid_only",
  "email",
] as const;

function initialRates(me: Me): Record<RateField, string> {
  const p = me.creator_profile;
  return {
    rate_reel_paisa: paisaToRupeeInput(p?.rate_reel_paisa),
    rate_story_paisa: paisaToRupeeInput(p?.rate_story_paisa),
    rate_post_paisa: paisaToRupeeInput(p?.rate_post_paisa),
  };
}

/**
 * The creator profile form, shared by onboarding (with the optional email) and /creator/profile.
 * Rates are typed in rupees and kept as the raw strings; they become integer paisa only in the body.
 * Its panels split into two columns when the form is wide (see `FormColumns`).
 */
export function ProfileForm({
  mode,
  initialOptions,
  side,
}: {
  mode: "onboarding" | "edit";
  initialOptions: Options | null;
  /** Content for a sticky side column (onboarding: the connected account); it also gets the live card preview. */
  side?: ReactNode;
}) {
  const me = useMe();
  const { t: all, lang } = usePrefs();
  const t = all.profileForm;
  const router = useRouter();
  const formRef = useRef<HTMLFormElement>(null);
  const options = useOptions(initialOptions);
  const profile = me.creator_profile;

  const [displayName, setDisplayName] = useState(
    profile?.display_name ?? me.instagram?.name ?? me.instagram?.username ?? "",
  );
  const [niche, setNiche] = useState(profile?.niche ?? "");
  const [city, setCity] = useState(profile?.city ?? "");
  const [bio, setBio] = useState(profile?.bio ?? "");
  const [rates, setRates] = useState(() => initialRates(me));
  const [paidOnly, setPaidOnly] = useState(profile?.paid_only ?? true);
  const [email, setEmail] = useState(me.user.email ?? "");
  const [errors, setErrors] = useState<Errors>({});
  // The address we already sent a link to in this visit, so a retry doesn't send a second email.
  const emailSent = useRef<string | null>(me.user.email);

  const saveProfile = useSaveCreatorProfile();
  const addEmail = useAddEmail();

  const submit = useMutation({
    mutationFn: async ({ body, newEmail }: { body: CreatorProfileInput; newEmail: string | null }) => {
      if (newEmail) {
        try {
          await addEmail.mutateAsync(newEmail);
          emailSent.current = newEmail;
        } catch (err) {
          throw { step: "email" as const, err };
        }
      }
      try {
        return await saveProfile.mutateAsync(body);
      } catch (err) {
        throw { step: "profile" as const, err };
      }
    },
    onSuccess: (saved) => {
      if (mode === "onboarding") {
        window.scrollTo(0, 0);
        router.replace("/creator");
        router.refresh();
      } else {
        setRates(initialRates(saved));
      }
    },
    onError: (failure: { step: "email" | "profile"; err: unknown }) => {
      const { step, err } = failure;
      if (step === "email") {
        const message = hasCode(err, "email_taken")
          ? t.errors.emailTaken
          : (fieldErrors(err).email ?? null);
        if (message) setErrors({ email: message });
      } else {
        setErrors(fieldErrors(err));
      }
      focusFirstInvalid();
    },
  });

  /** Editing a field clears its own error (the rest stay until the next submit) and a stale "saved". */
  function clearError(field: keyof Errors) {
    setErrors((e) => (e[field] ? { ...e, [field]: undefined } : e));
    if (mode === "edit" && submit.isSuccess) submit.reset();
  }

  function focusFirstInvalid() {
    requestAnimationFrame(() => {
      // The first invalid control, or the first input inside an invalid group (chips, the switch row).
      const el = formRef.current?.querySelector<HTMLElement>('[aria-invalid="true"]');
      const target = el?.matches("input, select, textarea, button") ? el : el?.querySelector<HTMLElement>("input, select, textarea, button");
      target?.focus();
    });
  }

  function onSubmit(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    const found: Errors = {};
    const name = displayName.trim().replace(/\s+/g, " ");
    if (!name || name.length > DISPLAY_NAME_MAX) found.display_name = t.errors.displayName;
    if (!niche) found.niche = t.errors.niche;
    if (!city) found.city = t.errors.city;
    if (bio.trim().length > BIO_MAX) found.bio = fmt(t.errors.bio, { max: BIO_MAX });

    const paisa: Record<RateField, number | null> = { rate_reel_paisa: null, rate_story_paisa: null, rate_post_paisa: null };
    for (const { field } of RATE_KINDS) {
      const parsed = parseRupees(rates[field]);
      if (!parsed.ok) {
        found[field] =
          parsed.reason === "zero" ? t.errors.rateZero : parsed.reason === "max" ? t.errors.rateMax : t.errors.rateFormat;
      } else {
        paisa[field] = parsed.rupees === null ? null : rupeesToPaisa(parsed.rupees);
      }
    }
    const anyRate = RATE_KINDS.some(({ field }) => paisa[field] !== null);
    const rateErrors = RATE_KINDS.some(({ field }) => found[field]);
    if (paidOnly && !anyRate && !rateErrors) found.paid_only = t.errors.rateNeeded;

    const trimmedEmail = email.trim().toLowerCase();
    if (mode === "onboarding" && trimmedEmail && !isEmail(trimmedEmail)) found.email = all.field.email;

    setErrors(found);
    if (Object.keys(found).length) {
      submit.reset();
      focusFirstInvalid();
      return;
    }

    const newEmail =
      mode === "onboarding" && trimmedEmail && trimmedEmail !== emailSent.current ? trimmedEmail : null;
    submit.mutate({
      body: {
        display_name: name,
        niche,
        city,
        bio: bio.trim() ? bio.trim() : null,
        ...paisa,
        paid_only: paidOnly,
      },
      newEmail,
    });
  }

  const failure = submit.error as { step: "email" | "profile"; err: unknown } | null;
  const formMessage = failure ? formError(failure.err, INLINE_FIELDS, all) : null;
  const pending = submit.isPending || (mode === "onboarding" && submit.isSuccess);
  const niches = options.data?.niches ?? [];
  const cities = options.data?.cities ?? [];

  if (options.isError && !options.data) {
    return (
      <Alert
        tone="error"
        title={all.onboarding.optionsError}
        action={
          <button type="button" onClick={() => options.refetch()} className={buttonClasses("outline", "sm")}>
            <RefreshCw className="size-4" aria-hidden /> {all.common.retry}
          </button>
        }
      />
    );
  }

  const form = (
    <form ref={formRef} noValidate onSubmit={onSubmit} className="flex min-w-0 flex-col gap-6">
      <FormColumns
        first={
          <Panel title={t.aboutTitle}>
            <div className="space-y-5">
              <TextField
                label={t.displayName}
                icon={<UserRound />}
                value={displayName}
                onChange={(e) => {
                  setDisplayName(e.target.value);
                  clearError("display_name");
                }}
                maxLength={DISPLAY_NAME_MAX}
                autoComplete="nickname"
                hint={t.displayNameHint}
                error={errors.display_name}
                required
              />

              <ChipGroup
                legend={t.niche}
                hint={t.nicheHint}
                name="niche"
                value={niche}
                onChange={(v) => {
                  setNiche(v);
                  clearError("niche");
                }}
                error={errors.niche}
                loading={options.isPending}
                options={niches.map((n) => ({ value: n.key, label: optionLabel(n, lang) }))}
              />

              <SelectField
                label={t.city}
                icon={<MapPin />}
                value={city}
                onChange={(e) => {
                  setCity(e.target.value);
                  clearError("city");
                }}
                placeholder={t.cityPlaceholder}
                options={cities.map((c) => ({ value: c.key, label: optionLabel(c, lang) }))}
                error={errors.city}
                required
              />

              <TextAreaField
                label={t.bio}
                value={bio}
                onChange={(e) => {
                  setBio(e.target.value);
                  clearError("bio");
                }}
                rows={4}
                maxLength={BIO_MAX}
                hint={t.bioHint}
                error={errors.bio}
                counter={fmt(t.bioCount, { n: bio.length, max: BIO_MAX })}
              />
            </div>
          </Panel>
        }
        second={
          <>
            <Panel title={t.ratesTitle}>
              <p className="-mt-2 mb-5 text-sm text-muted">{t.ratesHint}</p>
              <div className="@container">
                <div className="grid gap-4 @lg:grid-cols-3">
                  {RATE_KINDS.map(({ field, label }) => {
                    const preview = previewRupees(rates[field]);
                    return (
                      <TextField
                        key={field}
                        label={t[label]}
                        icon={<span className="font-mono text-sm font-semibold">Rs</span>}
                        value={rates[field]}
                        onChange={(e) => {
                          setRates((r) => ({ ...r, [field]: e.target.value }));
                          clearError(field);
                          clearError("paid_only");
                        }}
                        inputMode="numeric"
                        autoComplete="off"
                        placeholder="0"
                        className="[&_input]:font-mono [&_input]:tabular-nums"
                        error={errors[field]}
                        hint={
                          preview
                            ? fmt(t.ratePreview, { amount: preview })
                            : fmt(t.ratePer, { kind: t[label].toLowerCase() })
                        }
                      />
                    );
                  })}
                </div>
              </div>
              <div className="mt-5">
                <Switch
                  label={t.paidOnly}
                  description={paidOnly ? t.paidOnlyOn : t.paidOnlyOff}
                  checked={paidOnly}
                  onChange={(v) => {
                    setPaidOnly(v);
                    clearError("paid_only");
                  }}
                  name="paid_only"
                  error={errors.paid_only}
                />
              </div>
            </Panel>
            {mode === "onboarding" && (
              <Panel title={t.emailTitle}>
                <TextField
                  label={t.email}
                  type="email"
                  inputMode="email"
                  autoComplete="email"
                  icon={<Mail />}
                  value={email}
                  onChange={(e) => {
                    setEmail(e.target.value);
                    clearError("email");
                  }}
                  hint={t.emailHint}
                  error={errors.email}
                />
              </Panel>
            )}
          </>
        }
      />

      {formMessage && <Alert tone="error">{formMessage}</Alert>}
      {mode === "edit" && submit.isSuccess && <Alert tone="success">{t.saved}</Alert>}

      <button
        type="submit"
        disabled={pending}
        aria-busy={pending}
        className={buttonClasses("volt", "md", "w-full sm:w-auto sm:self-start")}
      >
        {pending && <LoaderCircle className="size-[18px] animate-spin" aria-hidden />}
        {pending ? t.submitting : mode === "onboarding" ? t.submitOnboarding : t.submitEdit}
      </button>
    </form>
  );

  if (!side) return form;

  // Onboarding: the form beside a sticky column (the connected account, then a live preview of the
  // card brands will see). On phones the account comes first and the preview stays out of the way.
  return (
    <div className={asideGrid}>
      {form}
      <div className={cn(stickyAside, "order-first xl:order-none")}>
        {side}
        <CreatorPreview
          draft={{ displayName, niche, city, rates, paidOnly }}
          options={options.data}
          className="hidden xl:block"
        />
      </div>
    </div>
  );
}

/** Single choice as tappable chips: real radio inputs, so arrows, Tab and screen readers work. */
function ChipGroup({
  legend,
  hint,
  name,
  value,
  onChange,
  options,
  error,
  loading,
}: {
  legend: string;
  hint?: ReactNode;
  name: string;
  value: string;
  onChange: (v: string) => void;
  options: { value: string; label: string }[];
  error?: string;
  loading?: boolean;
}) {
  const id = useId();
  const describedBy = [hint ? `${id}-hint` : null, error ? `${id}-err` : null].filter(Boolean).join(" ") || undefined;
  return (
    // A radio group (not a plain fieldset) so it can carry `aria-invalid`; the legend still names it.
    <fieldset role="radiogroup" aria-labelledby={`${id}-legend`} aria-describedby={describedBy} aria-invalid={error ? true : undefined}>
      <legend id={`${id}-legend`} className="mb-1 text-sm font-semibold">
        {legend}
      </legend>
      {hint && (
        <p id={`${id}-hint`} className="mb-3 text-sm text-muted">
          {hint}
        </p>
      )}
      {loading ? (
        <div className="flex flex-wrap gap-2 motion-safe:animate-pulse" aria-hidden>
          {[88, 72, 96, 64, 80, 70].map((w, i) => (
            <span key={i} className="h-10 rounded-full bg-surface-2" style={{ width: w }} />
          ))}
        </div>
      ) : (
        <div className="flex flex-wrap gap-2">
          {options.map((o) => (
            <label
              key={o.value}
              className={cn(
                "tap-target group relative inline-flex h-10 cursor-pointer select-none items-center gap-1.5 rounded-full border-2 px-4 text-sm font-semibold transition-colors duration-150",
                "has-[:checked]:border-ink has-[:checked]:bg-volt has-[:checked]:text-ink",
                "has-[:focus-visible]:outline has-[:focus-visible]:outline-[3px] has-[:focus-visible]:outline-offset-2 has-[:focus-visible]:outline-[var(--focus)]",
                error ? "border-danger" : "border-line hover:border-fg",
              )}
            >
              <input
                type="radio"
                name={name}
                value={o.value}
                checked={value === o.value}
                onChange={() => onChange(o.value)}
                className="sr-only"
              />
              <Check className="hidden size-4 group-has-[:checked]:block" strokeWidth={3} aria-hidden />
              {o.label}
            </label>
          ))}
        </div>
      )}
      {error && (
        <p id={`${id}-err`} className="mt-2 text-sm font-medium text-danger">
          {error}
        </p>
      )}
    </fieldset>
  );
}

