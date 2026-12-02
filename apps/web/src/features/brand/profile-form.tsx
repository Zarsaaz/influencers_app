"use client";

import { AtSign, BadgeCheck, Briefcase, Globe, Hourglass, LoaderCircle, MapPin, RefreshCw, Store } from "lucide-react";
import { useRef, useState, type FormEvent } from "react";
import { useMe } from "@/components/app/me-context";
import { PageHeader, Panel } from "@/components/app/page-parts";
import { usePrefs } from "@/components/providers";
import { Alert } from "@/components/ui/alert";
import { buttonClasses } from "@/components/ui/button";
import { SelectField, TextAreaField, TextField } from "@/components/ui/field";
import { Sticker } from "@/components/ui/sticker";
import { useOptions } from "@/features/creator/api";
import { Avatar } from "@/features/creator/avatar";
import { keyLabel, optionLabel } from "@/features/creator/labels";
import { fmt } from "@/i18n/format";
import { fieldErrors, formError } from "@/lib/api/problem";
import type { BrandProfileInput, Me, OptionItem, Options } from "@/lib/api/types";
import { formatKarachiDate } from "@/lib/numbers";
import type { Lang } from "@/lib/site";
import { useSaveBrandProfile } from "./api";

export const BRAND_NAME_MIN = 2;
export const BRAND_NAME_MAX = 80;
export const WEBSITE_MAX = 200;
export const ABOUT_MAX = 1000;
const HANDLE_RE = /^@?[A-Za-z0-9._]{1,30}$/;

type Field = "brand_name" | "website" | "instagram_handle" | "city" | "industry" | "about";
type Values = Record<Field, string>;
type Errors = Partial<Record<Field, string>>;
const INLINE_FIELDS: readonly Field[] = ["brand_name", "website", "instagram_handle", "city", "industry", "about"];

function valuesFrom(me: Me): Values {
  const p = me.brand_profile;
  return {
    brand_name: p?.brand_name ?? "",
    website: p?.website ?? "",
    instagram_handle: p?.instagram_handle ?? "",
    city: p?.city ?? "",
    industry: p?.industry ?? "",
    about: p?.about ?? "",
  };
}

/** Choices for an optional select: "Not set" first, and the saved key kept even if the list failed to load. */
function selectOptions(items: OptionItem[], current: string, lang: Lang, notSet: string) {
  const list = items.map((o) => ({ value: o.key, label: optionLabel(o, lang) }));
  if (current && !items.some((o) => o.key === current)) {
    list.unshift({ value: current, label: keyLabel(current, items, lang) ?? current });
  }
  return [{ value: "", label: notSet }, ...list];
}

/** "https://www.noor.pk/" → "noor.pk" for display. */
function displayHost(website: string): string {
  return website
    .trim()
    .replace(/^https?:\/\//i, "")
    .replace(/^www\./i, "")
    .replace(/\/$/, "");
}

/** /brand/profile: `PATCH /me/brand-profile`, the verification state and a live preview. */
export function BrandProfileView({ initialOptions }: { initialOptions: Options | null }) {
  const me = useMe();
  const { t: all, lang } = usePrefs();
  const t = all.brandProfile;
  const options = useOptions(initialOptions);
  const formRef = useRef<HTMLFormElement>(null);
  const [values, setValues] = useState<Values>(() => valuesFrom(me));
  const [errors, setErrors] = useState<Errors>({});
  const save = useSaveBrandProfile();

  function set(field: Field, value: string) {
    setValues((v) => ({ ...v, [field]: value }));
    setErrors((e) => (e[field] ? { ...e, [field]: undefined } : e));
    if (save.isSuccess || save.isError) save.reset();
  }

  function focusFirstInvalid() {
    requestAnimationFrame(() => formRef.current?.querySelector<HTMLElement>('[aria-invalid="true"]')?.focus());
  }

  function onSubmit(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    const name = values.brand_name.trim().replace(/\s+/g, " ");
    const website = values.website.trim();
    const handle = values.instagram_handle.trim();
    const about = values.about.trim();
    const found: Errors = {};
    if (name.length < BRAND_NAME_MIN || name.length > BRAND_NAME_MAX) found.brand_name = t.errors.brandName;
    if (website && (/\s/.test(website) || !website.includes(".") || website.length > WEBSITE_MAX)) {
      found.website = t.errors.website;
    }
    if (handle && !HANDLE_RE.test(handle)) found.instagram_handle = t.errors.instagram;
    if (about.length > ABOUT_MAX) found.about = fmt(t.errors.about, { max: ABOUT_MAX });
    setErrors(found);
    if (Object.keys(found).length) {
      save.reset();
      focusFirstInvalid();
      return;
    }

    const body: BrandProfileInput = {
      brand_name: name,
      website: website || null,
      instagram_handle: handle || null,
      city: values.city || null,
      industry: values.industry || null,
      about: about || null,
    };
    save.mutate(body, {
      // Show what the API stored (https:// added, handle lowercased without the @).
      onSuccess: (saved) => setValues(valuesFrom(saved)),
      onError: (err) => {
        setErrors(fieldErrors(err) as Errors);
        focusFirstInvalid();
      },
    });
  }

  const cities = options.data?.cities ?? [];
  const industries = options.data?.industries ?? [];
  const formMessage = formError(save.error, INLINE_FIELDS, all);

  return (
    <>
      <PageHeader title={t.title} sub={t.sub} />
      <div className="grid gap-6 xl:grid-cols-[minmax(0,1fr)_22rem] xl:items-start">
        <form ref={formRef} noValidate onSubmit={onSubmit} className="space-y-6">
          {options.isError && !options.data && (
            <Alert
              tone="error"
              title={t.optionsError}
              action={
                <button type="button" onClick={() => options.refetch()} className={buttonClasses("outline", "sm")}>
                  <RefreshCw className="size-4" aria-hidden /> {all.common.retry}
                </button>
              }
            />
          )}

          <Panel title={t.detailsTitle}>
            <div className="@container">
              <div className="grid gap-5 @xl:grid-cols-2">
                <TextField
                  className="@xl:col-span-2"
                  label={t.brandName}
                  icon={<Store />}
                  value={values.brand_name}
                  onChange={(e) => set("brand_name", e.target.value)}
                  maxLength={BRAND_NAME_MAX}
                  autoComplete="organization"
                  error={errors.brand_name}
                  required
                />
                <TextField
                  label={t.website}
                  icon={<Globe />}
                  type="text"
                  inputMode="url"
                  autoComplete="url"
                  autoCapitalize="none"
                  spellCheck={false}
                  placeholder={t.websitePlaceholder}
                  value={values.website}
                  onChange={(e) => set("website", e.target.value)}
                  maxLength={WEBSITE_MAX}
                  hint={t.websiteHint}
                  error={errors.website}
                />
                <TextField
                  label={t.instagram}
                  icon={<AtSign />}
                  autoComplete="off"
                  autoCapitalize="none"
                  spellCheck={false}
                  placeholder={t.instagramPlaceholder}
                  value={values.instagram_handle}
                  onChange={(e) => set("instagram_handle", e.target.value)}
                  maxLength={31}
                  hint={t.instagramHint}
                  error={errors.instagram_handle}
                />
                <SelectField
                  label={t.city}
                  icon={<MapPin />}
                  value={values.city}
                  onChange={(e) => set("city", e.target.value)}
                  options={selectOptions(cities, values.city, lang, t.notSet)}
                  error={errors.city}
                />
                <SelectField
                  label={t.industry}
                  icon={<Briefcase />}
                  value={values.industry}
                  onChange={(e) => set("industry", e.target.value)}
                  options={selectOptions(industries, values.industry, lang, t.notSet)}
                  error={errors.industry}
                />
                <TextAreaField
                  className="@xl:col-span-2"
                  label={t.about}
                  value={values.about}
                  onChange={(e) => set("about", e.target.value)}
                  rows={5}
                  maxLength={ABOUT_MAX}
                  hint={t.aboutHint}
                  error={errors.about}
                  counter={fmt(t.aboutCount, { n: values.about.length, max: ABOUT_MAX })}
                />
              </div>
            </div>
          </Panel>

          {formMessage && <Alert tone="error">{formMessage}</Alert>}
          {save.isSuccess && <Alert tone="success">{t.saved}</Alert>}

          <button type="submit" disabled={save.isPending} aria-busy={save.isPending} className={buttonClasses("volt", "md")}>
            {save.isPending && <LoaderCircle className="size-[18px] animate-spin" aria-hidden />}
            {save.isPending ? t.submitting : t.submit}
          </button>
        </form>

        <div className="space-y-6">
          <Verification />
          <Preview values={values} options={options.data} />
        </div>
      </div>
    </>
  );
}

function Verification() {
  const me = useMe();
  const t = usePrefs().t.brandProfile;
  const verifiedAt = me.brand_profile?.verified_at;

  return (
    <Panel>
      {verifiedAt ? (
        <>
          <h2 className="flex items-center gap-2 font-display text-lg font-bold tracking-tight">
            <BadgeCheck className="size-5 text-accent-text" aria-hidden /> {t.verifiedTitle}
          </h2>
          <p className="mt-2 text-sm leading-relaxed text-muted">
            {fmt(t.verifiedBody, { date: formatKarachiDate(verifiedAt) })}
          </p>
        </>
      ) : (
        <>
          <h2 className="flex items-center gap-2 font-display text-lg font-bold tracking-tight">
            <Hourglass className="size-5 text-accent-text" aria-hidden /> {t.unverifiedTitle}
          </h2>
          <p className="mt-2 text-sm leading-relaxed text-muted">{t.unverifiedBody}</p>
        </>
      )}
    </Panel>
  );
}

/** What a creator sees about the brand on an offer, from the form as it is right now. */
function Preview({ values, options }: { values: Values; options: Options | undefined }) {
  const me = useMe();
  const { t: all, lang } = usePrefs();
  const t = all.brandProfile;
  const verified = Boolean(me.brand_profile?.verified_at);
  const name = values.brand_name.trim() || me.brand_profile?.brand_name || "";
  const city = keyLabel(values.city, options?.cities, lang);
  const industry = keyLabel(values.industry, options?.industries, lang);
  const handle = values.instagram_handle.trim().replace(/^@/, "").toLowerCase();
  const host = displayHost(values.website);
  const about = values.about.trim();
  const facts = [industry, city].filter(Boolean).join(" · ");

  return (
    <Panel title={t.previewTitle}>
      {/* The preview of the card creators see: a card on purpose. */}
      <div data-impeccable-ignore="nested-cards" className="rounded-2xl border-2 border-line bg-bg p-4">
        <div className="flex items-start gap-3">
          <Avatar src={null} name={name} className="size-12 text-xl" />
          <div className="min-w-0 flex-1">
            <p className="flex flex-wrap items-center gap-x-2 gap-y-1">
              <span className="min-w-0 break-words font-display text-lg font-bold leading-tight tracking-tight">
                {name}
              </span>
              {verified && (
                <Sticker color="volt" icon={<BadgeCheck />} rotate={-2}>
                  {t.verifiedBadge}
                </Sticker>
              )}
            </p>
            {facts && <p className="mt-1 text-sm text-muted">{facts}</p>}
          </div>
        </div>
        {(host || handle) && (
          <ul className="mt-3 space-y-1 text-sm">
            {host && (
              <li className="flex min-w-0 items-center gap-2">
                <Globe className="size-4 shrink-0 text-muted" aria-hidden />
                <span className="truncate">{host}</span>
              </li>
            )}
            {handle && (
              <li className="flex min-w-0 items-center gap-2">
                <AtSign className="size-4 shrink-0 text-muted" aria-hidden />
                <span className="truncate">{handle}</span>
              </li>
            )}
          </ul>
        )}
        {about ? (
          <p className="mt-3 line-clamp-4 whitespace-pre-line text-sm leading-relaxed text-muted">{about}</p>
        ) : (
          !facts && !host && !handle && <p className="mt-3 text-sm text-muted">{t.previewEmpty}</p>
        )}
      </div>
    </Panel>
  );
}
