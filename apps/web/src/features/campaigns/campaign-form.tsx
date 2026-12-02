"use client";

import { BadgeCheck, LoaderCircle, MapPin, Megaphone, Save, X } from "lucide-react";
import { useRouter } from "next/navigation";
import { useMemo, useRef, useState, type FormEvent } from "react";
import { asideGrid, FormColumns, stickyAside } from "@/components/app/form-layout";
import { displayName, useMe } from "@/components/app/me-context";
import { Panel } from "@/components/app/page-parts";
import { usePrefs } from "@/components/providers";
import { Alert } from "@/components/ui/alert";
import { buttonClasses } from "@/components/ui/button";
import { SelectField, TextAreaField, TextField } from "@/components/ui/field";
import { Sticker } from "@/components/ui/sticker";
import { brandPassProduct } from "@/features/brand/api";
import { PassUpsell } from "@/features/brand/pass-upsell";
import { optionLabel } from "@/features/creator/labels";
import { UnverifiedAlert } from "@/features/deals/offer-composer";
import {
  CompensationField,
  DeliverablesPanel,
  deliverablesBody,
  draftsFrom,
  isKind,
  useDeliverableDrafts,
  useKindOptions,
  validateDeliverables,
  type DeliverableDraft,
} from "@/features/deals/offer-fields";
import { fmt } from "@/i18n/format";
import { ApiError } from "@/lib/api/client";
import { fieldErrors, problemMessage } from "@/lib/api/problem";
import type { Campaign, CampaignInput, CampaignUpdate, Compensation, Options } from "@/lib/api/types";
import { addDays, isIsoDate } from "@/lib/dates";
import { cn } from "@/lib/cn";
import { paisaToRupeeInput, parseRupees, rupeesToPaisa } from "@/lib/money";
import { useCreateCampaign, useUpdateCampaign } from "./api";
import { ApplyBy, CampaignPay, campaignPlace, useDeliverablesLine } from "./labels";

/** Campaign limits (SPEC §3, `domain::campaign`). */
const LIMITS = { titleMin: 3, titleMax: 120, description: 4000, product: 500, deadlineDays: 180 } as const;

/** Fields the form shows inline; any other 422 goes to the form-level alert. */
const INLINE = ["title", "description", "niche", "city", "compensation", "budget_per_creator_paisa", "product_details", "deadline"];

type Values = {
  title: string;
  description: string;
  niche: string;
  city: string;
  compensation: Compensation;
  budget: string;
  product: string;
  deadline: string;
};

function valuesOf(campaign: Campaign | undefined, today: string): Values {
  return {
    title: campaign?.title ?? "",
    description: campaign?.description ?? "",
    niche: campaign?.niche ?? "",
    city: campaign?.city ?? "",
    compensation: campaign?.compensation ?? "paid",
    budget: paisaToRupeeInput(campaign?.budget_per_creator_paisa),
    product: campaign?.product_details ?? "",
    // Reopening a campaign past its deadline needs a new one: start from two weeks out.
    deadline: campaign && campaign.deadline > today ? campaign.deadline : addDays(today, 14),
  };
}

/**
 * The campaign form (SPEC §9 `POST /campaigns`, `PATCH /campaigns/{id}`): the brief, who it is for,
 * deliverables (the offer composer's builder), pay and the last day to apply. `create` posts and
 * opens the new campaign; `edit` sends only what changed, and with `reopen` also reopens it.
 */
export function CampaignForm({
  mode,
  campaign,
  reopen = false,
  initialOptions,
  options: optionsData,
  today,
  onDone,
  onCancel,
}: {
  mode: "create" | "edit";
  campaign?: Campaign;
  /** Edit: the save also reopens the campaign (`status: "open"`). */
  reopen?: boolean;
  initialOptions?: Options | null;
  options: Options | undefined;
  /** Today in Asia/Karachi (`YYYY-MM-DD`). */
  today: string;
  onDone?: (campaign: Campaign) => void;
  onCancel?: () => void;
}) {
  const me = useMe();
  const { t: all, lang } = usePrefs();
  const t = all.campaignForm;
  const router = useRouter();
  const create = useCreateCampaign();
  const update = useUpdateCampaign(campaign?.id ?? "");
  const mutation = mode === "create" ? create : update;
  const formRef = useRef<HTMLFormElement>(null);
  const options = optionsData ?? initialOptions ?? undefined;
  const kindOptions = useKindOptions(options);
  const [initial] = useState(() => valuesOf(campaign, today));
  const [values, setValues] = useState<Values>(initial);
  const drafts = useDeliverableDrafts(() =>
    campaign?.deliverables.length ? draftsFrom(campaign.deliverables) : [{ kind: "reel", count: 1, notes: "" }],
  );
  const rows = drafts.rows;
  const [errors, setErrors] = useState<Record<string, string>>({});
  const verified = Boolean(me.user.email_verified_at);
  const hasCash = values.compensation !== "barter";
  const needsProduct = values.compensation !== "paid";

  const nicheOptions = useMemo(
    () => (options?.niches ?? []).map((o) => ({ value: o.key, label: optionLabel(o, lang) })),
    [options, lang],
  );
  const cityOptions = useMemo(
    () => [{ value: "", label: all.campaign.anyCity }, ...(options?.cities ?? []).map((o) => ({ value: o.key, label: optionLabel(o, lang) }))],
    [options, lang, all.campaign.anyCity],
  );

  function clear(...keys: string[]) {
    if (!keys.some((k) => k in errors)) return;
    setErrors((prev) => {
      const next = { ...prev };
      for (const k of keys) delete next[k];
      return next;
    });
  }

  function set<K extends keyof Values>(key: K, value: Values[K], ...errorKeys: string[]) {
    setValues((prev) => ({ ...prev, [key]: value }));
    clear(...errorKeys);
  }

  function updateRow(index: number, patch: Partial<DeliverableDraft>) {
    drafts.update(index, patch);
    clear(...Object.keys(patch).map((k) => `deliverables[${index}].${k}`), "deliverables");
  }

  function removeRow(index: number) {
    if (rows.length <= 1) return;
    drafts.remove(index);
    setErrors((prev) => Object.fromEntries(Object.entries(prev).filter(([k]) => !k.startsWith("deliverables"))));
  }

  /** Mirrors the API's checks, so most mistakes never leave the page. */
  function validate(): { body: CampaignInput | null; errors: Record<string, string> } {
    const e: Record<string, string> = {};
    const e2 = t.errors;
    const title = values.title.trim().replace(/\s+/g, " ");
    if (title.length < LIMITS.titleMin || title.length > LIMITS.titleMax) e.title = e2.title;
    const description = values.description.trim();
    if (!description) e.description = e2.description;
    else if (description.length > LIMITS.description) {
      e.description = fmt(e2.descriptionLong, { max: LIMITS.description.toLocaleString("en-PK") });
    }
    if (!values.niche) e.niche = e2.niche;
    Object.assign(e, validateDeliverables(rows, all.offer.errors));
    let budget: number | null = null;
    if (hasCash) {
      const parsed = parseRupees(values.budget);
      if (!parsed.ok) e.budget_per_creator_paisa = parsed.reason === "max" ? e2.budgetMax : parsed.reason === "zero" ? e2.budget : e2.budgetFormat;
      else if (parsed.rupees === null) e.budget_per_creator_paisa = e2.budget;
      else budget = rupeesToPaisa(parsed.rupees);
    }
    const product = values.product.trim();
    if (needsProduct) {
      if (!product) e.product_details = e2.product;
      else if (product.length > LIMITS.product) e.product_details = fmt(e2.productLong, { max: LIMITS.product });
    }
    if (!isIsoDate(values.deadline)) e.deadline = e2.date;
    else if (values.deadline < addDays(today, 1)) e.deadline = e2.deadlineMin;
    else if (values.deadline > addDays(today, LIMITS.deadlineDays)) e.deadline = e2.deadlineMax;

    if (Object.keys(e).length) return { body: null, errors: e };
    return {
      errors: e,
      body: {
        title,
        description,
        niche: values.niche,
        city: values.city || null,
        compensation: values.compensation,
        budget_per_creator_paisa: hasCash ? budget : null,
        product_details: needsProduct ? product : null,
        deliverables: deliverablesBody(rows),
        deadline: values.deadline,
      },
    };
  }

  /** Edit: only the fields that changed (plus `status` when reopening). */
  function changes(body: CampaignInput): CampaignUpdate {
    if (!campaign) return body;
    const patch: CampaignUpdate = {};
    if (body.title !== campaign.title) patch.title = body.title;
    if (body.description !== campaign.description) patch.description = body.description;
    if (body.niche !== campaign.niche) patch.niche = body.niche;
    if ((body.city ?? null) !== campaign.city) patch.city = body.city ?? null;
    if (body.compensation !== campaign.compensation) patch.compensation = body.compensation;
    if ((body.budget_per_creator_paisa ?? null) !== campaign.budget_per_creator_paisa) {
      patch.budget_per_creator_paisa = body.budget_per_creator_paisa ?? null;
    }
    if ((body.product_details ?? null) !== (campaign.product_details ?? null)) {
      patch.product_details = body.product_details ?? null;
    }
    const sameRows =
      JSON.stringify(body.deliverables) ===
      JSON.stringify(campaign.deliverables.map((d) => ({ kind: d.kind, count: d.count, notes: d.notes ?? null })));
    if (!sameRows) patch.deliverables = body.deliverables;
    if (body.deadline !== campaign.deadline) patch.deadline = body.deadline;
    if (reopen) patch.status = "open";
    return patch;
  }

  function focusFirstInvalid() {
    requestAnimationFrame(() => {
      const invalid = formRef.current?.querySelector<HTMLElement>('[aria-invalid="true"]');
      // A radio group carries the invalid state itself: focus its checked (or first) radio.
      const el = invalid?.matches("input, select, textarea, button")
        ? invalid
        : (invalid?.querySelector<HTMLElement>("input:checked") ?? invalid?.querySelector<HTMLElement>("input, select, textarea, button"));
      if (!el) return;
      const reduce = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
      (el.closest("label") ?? el).scrollIntoView({ behavior: reduce ? "auto" : "smooth", block: "center" });
      el.focus({ preventScroll: true });
    });
  }

  function onError(error: unknown) {
    const fields = fieldErrors(error);
    if (Object.keys(fields).length) {
      setErrors(fields);
      focusFirstInvalid();
    }
  }

  function onSubmit(event: FormEvent) {
    event.preventDefault();
    if (mutation.isPending) return;
    create.reset();
    update.reset();
    const { body, errors: found } = validate();
    setErrors(found);
    if (!body) {
      focusFirstInvalid();
      return;
    }
    if (mode === "create") {
      create.mutate(body, {
        onSuccess: (created) => router.push(`/brand/campaigns/${created.id}`),
        onError,
      });
      return;
    }
    const patch = changes(body);
    if (!Object.keys(patch).length) {
      onDone?.(campaign as Campaign);
      return;
    }
    update.mutate(patch, { onSuccess: (saved) => onDone?.(saved), onError });
  }

  const error = mutation.error;
  const code = error instanceof ApiError ? error.code : null;
  const fieldKeys = Object.keys(errors);
  const inlineOnly =
    code === "validation_failed" &&
    fieldKeys.length > 0 &&
    fieldKeys.every((k) => INLINE.includes(k) || k.startsWith("deliverables"));
  let formAlert: string | null = null;
  if (mutation.isError) {
    // Create shows the full Brand Pass upsell and the verify banner instead of a line here.
    if ((code === "pass_required" && mode === "create") || code === "email_unverified") formAlert = null;
    else if (code === "pass_required") formAlert = all.campaignUpsell.reopenTitle;
    else if (inlineOnly) formAlert = all.offer.fixFields;
    else if (code === "rate_limited") formAlert = t.rateLimited;
    else if (code === "invalid_state") formAlert = t.closedMeanwhile;
    else formAlert = problemMessage(error, all);
  } else if (fieldKeys.length > 1) {
    formAlert = all.offer.fixFields;
  }

  return (
    <>
      {mode === "create" && (!verified || code === "email_unverified") && (
        <UnverifiedAlert email={me.user.email ?? ""} title={t.unverifiedTitle} className="mb-6" />
      )}

      <form ref={formRef} onSubmit={onSubmit} noValidate className={asideGrid}>
        <FormColumns
          first={
            <>
              <Panel title={t.briefTitle}>
                <div className="space-y-5">
                  <TextField
                    label={t.titleLabel}
                    placeholder={t.titlePlaceholder}
                    value={values.title}
                    maxLength={LIMITS.titleMax + 20}
                    onChange={(e) => set("title", e.target.value, "title")}
                    error={errors.title}
                    hint={t.titleHint}
                    autoComplete="off"
                  />
                  <TextAreaField
                    label={t.descriptionLabel}
                    placeholder={t.descriptionPlaceholder}
                    value={values.description}
                    rows={9}
                    onChange={(e) => set("description", e.target.value, "description")}
                    error={errors.description}
                    hint={t.descriptionHint}
                    counter={fmt(all.offer.count, {
                      n: values.description.trim().length.toLocaleString("en-PK"),
                      max: LIMITS.description.toLocaleString("en-PK"),
                    })}
                  />
                </div>
              </Panel>

              <Panel>
                <h2 className="font-display text-lg font-bold tracking-tight">{t.audienceTitle}</h2>
                <p className="mt-1 text-sm text-muted">{t.audienceSub}</p>
                <div className="@container mt-4">
                  <div className="grid gap-5 @md:grid-cols-2">
                    <SelectField
                      label={t.nicheLabel}
                      placeholder={t.nichePlaceholder}
                      options={nicheOptions}
                      value={values.niche}
                      onChange={(e) => set("niche", e.target.value, "niche")}
                      error={errors.niche}
                    />
                    <SelectField
                      label={t.cityLabel}
                      options={cityOptions}
                      value={values.city}
                      onChange={(e) => set("city", e.target.value, "city")}
                      error={errors.city}
                      hint={t.cityHint}
                    />
                  </div>
                </div>
              </Panel>
            </>
          }
          second={
            <>
              <DeliverablesPanel
                title={all.offer.deliverablesTitle}
                sub={t.deliverablesSub}
                maxRowsText={t.maxRows}
                rows={rows}
                kinds={kindOptions}
                errors={errors}
                onUpdate={updateRow}
                onAdd={() => drafts.add(kindOptions[0]?.value ?? "reel")}
                onRemove={removeRow}
              />

              <Panel title={all.offer.payTitle}>
                <CompensationField
                  value={values.compensation}
                  onChange={(c) => set("compensation", c, "compensation", "budget_per_creator_paisa", "product_details")}
                  error={errors.compensation}
                />
                {hasCash && (
                  <TextField
                    label={t.budgetLabel}
                    icon={<span className="font-mono text-sm font-semibold">Rs</span>}
                    inputMode="numeric"
                    autoComplete="off"
                    placeholder="20,000"
                    value={values.budget}
                    onChange={(e) => set("budget", e.target.value, "budget_per_creator_paisa")}
                    error={errors.budget_per_creator_paisa}
                    hint={t.budgetHint}
                    className="mt-5 max-w-sm [&_input]:font-mono"
                  />
                )}
                {needsProduct && (
                  <TextAreaField
                    label={t.productLabel}
                    placeholder={t.productPlaceholder}
                    value={values.product}
                    rows={3}
                    onChange={(e) => set("product", e.target.value, "product_details")}
                    error={errors.product_details}
                    hint={t.productHint}
                    counter={fmt(all.offer.count, { n: values.product.trim().length, max: LIMITS.product })}
                    className="mt-5"
                  />
                )}
              </Panel>

              <Panel>
                <h2 className="font-display text-lg font-bold tracking-tight">{t.deadlineTitle}</h2>
                <p className="mt-1 text-sm text-muted">{reopen ? t.reopenSub : t.deadlineSub}</p>
                <TextField
                  label={t.deadlineLabel}
                  type="date"
                  value={values.deadline}
                  min={addDays(today, 1)}
                  max={addDays(today, LIMITS.deadlineDays)}
                  onChange={(e) => set("deadline", e.target.value, "deadline")}
                  error={errors.deadline}
                  hint={t.deadlineHint}
                  className="mt-4 max-w-sm [&_input]:font-mono"
                />
              </Panel>
            </>
          }
        />

        <div className={stickyAside}>
          {/* The preview helps where there is room beside the form; phones go straight to the submit box. */}
          <CampaignPreview values={values} rows={rows} options={options} className="hidden xl:block" />

          <div aria-live="polite" className="space-y-4 empty:hidden">
            {code === "pass_required" && mode === "create" && (
              <PassUpsell
                variant="required"
                product={brandPassProduct(options)}
                title={all.campaignUpsell.title}
                body={all.campaignUpsell.body}
              />
            )}
            {formAlert && <Alert>{formAlert}</Alert>}
          </div>

          <section className="box @container rounded-3xl p-5 md:p-6">
            <div className="flex flex-col gap-5 @xl:flex-row @xl:items-center @xl:justify-between">
              <div className="flex items-start gap-3">
                <span className="grid size-10 shrink-0 place-items-center rounded-full border-2 border-ink bg-volt text-ink" aria-hidden>
                  <Megaphone className="size-5" />
                </span>
                <div className="min-w-0">
                  <p className="font-display text-lg font-bold tracking-tight">
                    {mode === "create" ? t.submitTitle : reopen ? t.reopenTitle : t.saveTitle}
                  </p>
                  <p className="mt-0.5 max-w-[60ch] text-sm leading-relaxed text-muted">
                    {mode === "create" ? t.submitBody : reopen ? t.reopenBody : t.saveBody}
                  </p>
                </div>
              </div>
              <div className="flex shrink-0 flex-col-reverse gap-3 @sm:flex-row @xl:w-auto">
                {onCancel && (
                  <button type="button" onClick={onCancel} className={buttonClasses("ghost", "md", "@sm:flex-1 @xl:flex-none")}>
                    <X className="size-[18px]" aria-hidden /> {t.cancel}
                  </button>
                )}
                <button
                  type="submit"
                  disabled={mutation.isPending}
                  className={buttonClasses("volt", "md", "w-full @sm:w-auto @sm:flex-1 @xl:flex-none")}
                >
                  {mutation.isPending ? (
                    <LoaderCircle className="size-[18px] animate-spin" aria-hidden />
                  ) : mode === "create" ? (
                    <Megaphone className="size-[18px]" aria-hidden />
                  ) : (
                    <Save className="size-[18px]" aria-hidden />
                  )}
                  {mutation.isPending
                    ? t.saving
                    : mode === "create"
                      ? t.submit
                      : reopen
                        ? t.reopenSubmit
                        : t.save}
                </button>
              </div>
            </div>
          </section>
        </div>
      </form>
    </>
  );
}

/**
 * The campaign as creators will meet it in their list (the same card shape), live from the form:
 * the brand, title, niche and city, pay, deliverables and the apply-by date.
 */
function CampaignPreview({
  values,
  rows,
  options,
  className,
}: {
  values: Values;
  rows: DeliverableDraft[];
  options: Options | undefined;
  className?: string;
}) {
  const me = useMe();
  const { t: all, lang } = usePrefs();
  const t = all.campaignForm;
  const title = values.title.trim();
  const place = campaignPlace({ niche: values.niche, city: values.city || null }, options, lang, all.campaign.anyCity);
  const deliverables = useDeliverablesLine(rows.filter((r) => isKind(r.kind)), options);
  const parsed = parseRupees(values.budget);
  const amount = parsed.ok && parsed.rupees !== null ? rupeesToPaisa(parsed.rupees) : null;
  const hasCash = values.compensation !== "barter";
  const verified = Boolean(me.brand_profile?.verified_at);

  return (
    <section aria-labelledby="campaign-preview-title" className={className}>
      <h2 id="campaign-preview-title" className="font-display text-lg font-bold tracking-tight">
        {t.previewTitle}
      </h2>
      <p className="mt-1 text-sm text-muted">{t.previewSub}</p>

      <div className="box mt-4 rounded-3xl p-5">
        <p className="flex min-w-0 items-center gap-1 text-sm font-semibold">
          <span className="truncate">{displayName(me)}</span>
          {verified && (
            <span className="inline-flex shrink-0 text-accent-text" title={all.deal.verified}>
              <BadgeCheck className="size-4" aria-hidden />
              <span className="sr-only">{all.deal.verified}</span>
            </span>
          )}
        </p>
        <h3
          className={cn(
            "mt-3 font-display text-xl font-bold leading-snug tracking-tight [overflow-wrap:anywhere]",
            !title && "text-muted",
          )}
        >
          {title || t.previewUntitled}
        </h3>
        <div className="mt-3 flex flex-wrap items-center gap-x-2.5 gap-y-2">
          {values.niche ? (
            <Sticker color="cream" rotate={-2}>
              {place.niche}
            </Sticker>
          ) : (
            <span className="inline-flex h-7 items-center rounded-full border-2 border-dashed border-line px-3 text-sm text-muted">
              {t.nicheLabel}
            </span>
          )}
          <span className="inline-flex items-center gap-1 text-sm font-medium text-muted">
            <MapPin className="size-3.5" aria-hidden /> {place.city}
          </span>
        </div>
        <dl className="mt-4 grid grid-cols-2 divide-x-2 divide-surface rounded-2xl bg-surface-2">
          <div className="flex min-w-0 flex-col-reverse justify-end gap-1 px-3 py-3">
            <dt className="text-xs font-medium text-muted">{all.creatorCampaigns.payLabel}</dt>
            <dd className="text-[15px] leading-snug">
              {hasCash && amount === null ? (
                <span className="text-muted">-</span>
              ) : (
                <CampaignPay
                  campaign={{ compensation: values.compensation, budget_per_creator_paisa: hasCash ? amount : null }}
                  perCreator={false}
                />
              )}
            </dd>
          </div>
          <div className="flex min-w-0 flex-col-reverse justify-end gap-1 px-3 py-3">
            <dt className="text-xs font-medium text-muted">{all.campaign.deliverablesTitle}</dt>
            <dd className="line-clamp-3 text-[15px] font-semibold leading-snug">{deliverables || "-"}</dd>
          </div>
        </dl>
        {isIsoDate(values.deadline) && (
          <div className="mt-4">
            <ApplyBy deadline={values.deadline} isOpen />
          </div>
        )}
      </div>
    </section>
  );
}
