"use client";

import { ArrowLeft, ArrowRight, Banknote, LoaderCircle, MailWarning, SearchX, Send, Zap } from "lucide-react";
import { useQueryClient } from "@tanstack/react-query";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useEffect, useId, useRef, useState, type FormEvent, type ReactNode } from "react";
import { asideGrid, FormColumns, stickyAside } from "@/components/app/form-layout";
import { meQueryKey, useMe } from "@/components/app/me-context";
import { EmptyState, PageHeader, Panel } from "@/components/app/page-parts";
import { usePrefs } from "@/components/providers";
import { Alert } from "@/components/ui/alert";
import { buttonClasses } from "@/components/ui/button";
import { Confetti } from "@/components/ui/confetti";
import { TextAreaField, TextField } from "@/components/ui/field";
import { Sticker } from "@/components/ui/sticker";
import { useResendVerification } from "@/features/auth/use-resend-verification";
import { BUY_SPARKS_HREF } from "@/features/billing/links";
import { PurchaseLink, usePurchasesEnabled } from "@/features/billing/purchases";
import { BandChip, bandFor, creatorHref } from "@/features/brand/creator-card";
import { useDeliverablesLine } from "@/features/campaigns/labels";
import { useOptions } from "@/features/creator/api";
import { Avatar } from "@/features/creator/avatar";
import { keyLabel } from "@/features/creator/labels";
import { fmt } from "@/i18n/format";
import { fmtNode } from "@/i18n/format-node";
import { ApiError } from "@/lib/api/client";
import { fieldErrors, problemMessage } from "@/lib/api/problem";
import type { Compensation, Deliverable, OfferInput, Options, PublicCreator } from "@/lib/api/types";
import { cn } from "@/lib/cn";
import { addDays, isIsoDate } from "@/lib/dates";
import { formatPkr, MAX_RATE_RUPEES, parseRupees, rupeesToPaisa } from "@/lib/money";
import { formatDay } from "@/lib/numbers";
import { findOpenOffer, useConvertApplication, useCreateOffer } from "./api";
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
} from "./offer-fields";

/** Offer limits (SPEC §3, `domain::offer`). */
const LIMITS = {
  titleMin: 3,
  titleMax: 120,
  brief: 4000,
  product: 500,
  deadlineDays: 180,
  dueDays: 90,
} as const;

type Row = DeliverableDraft;
type Rates = NonNullable<PublicCreator["rates"]>;

/** Who the offer goes to: a creator profile, or a campaign applicant (same card fields). */
export type OfferTarget = Pick<PublicCreator, "username" | "display_name" | "profile_picture_url" | "realness" | "paid_only"> & {
  rates: Rates | null;
};

/** Values to start the form with (an offer made from a campaign). Missing ones use the defaults. */
export type OfferPrefill = {
  title?: string;
  brief?: string;
  deliverables?: Pick<Deliverable, "kind" | "count" | "notes">[];
  compensation?: Compensation;
  amountPaisa?: number | null;
  /** What the creator gets besides (or instead of) cash: the campaign's `product_details`. */
  productDetails?: string | null;
  deadline?: string;
  paymentDue?: string;
};

/** The offer answers a campaign application (`POST /applications/{id}/offer`). */
export type OfferSource = { applicationId: string; campaignId: string; campaignTitle: string };

/** The creator's asking rate for a deliverable kind. A carousel is a feed post, so it uses the post rate. */
function rateFor(rates: Rates | null, kind: string): number | null {
  if (!rates) return null;
  if (kind === "reel") return rates.reel_paisa;
  if (kind === "story") return rates.story_paisa;
  if (kind === "post" || kind === "carousel") return rates.post_paisa;
  return null;
}

/** Sum of the creator's rates for these rows, or null unless every row has a rate. */
function suggestedPaisa(rates: Rates | null, rows: Row[]): number | null {
  let total = 0;
  for (const row of rows) {
    const rate = rateFor(rates, row.kind);
    if (rate === null) return null;
    total += rate * row.count;
  }
  return total > 0 ? total : null;
}

function rupeesOf(paisa: number): string {
  return String(Math.floor(paisa / 100));
}

/**
 * /brand/offers/new?creator=… (SPEC §4, §12): who the offer goes to, then one focused form. Costs
 * 1 Spark (refunded on decline or expiry). On 201 the one confetti burst of the product fires, then
 * the brand lands in the new deal room. With a `source` it answers a campaign application instead
 * (C7): prefilled from the campaign, sent to `POST /applications/{id}/offer`.
 */
export function OfferComposer({
  creator,
  initialOptions,
  today,
  prefill,
  source,
}: {
  creator: OfferTarget;
  initialOptions: Options | null;
  /** Today in Asia/Karachi (`YYYY-MM-DD`), from the server so both renders agree. */
  today: string;
  prefill?: OfferPrefill;
  source?: OfferSource;
}) {
  const me = useMe();
  const { t: all } = usePrefs();
  const t = all.offer;
  const purchasesEnabled = usePurchasesEnabled();
  const router = useRouter();
  const queryClient = useQueryClient();
  const options = useOptions(initialOptions);
  const createOffer = useCreateOffer();
  const convert = useConvertApplication(source?.applicationId ?? "", source?.campaignId ?? "");
  const create = source ? convert : createOffer;
  const formRef = useRef<HTMLFormElement>(null);
  const name = creator.display_name || `@${creator.username}`;
  const rates = creator.rates;

  const kindOptions = useKindOptions(options.data);

  // One row to start: the campaign's deliverables, else the first kind the creator has a rate for (reel when none).
  const drafts = useDeliverableDrafts(() => {
    if (prefill?.deliverables?.length) return draftsFrom(prefill.deliverables);
    const kind = ["reel", "post", "story"].find((k) => rateFor(rates, k) !== null) ?? "reel";
    return [{ kind, count: 1, notes: "" }];
  });
  const rows = drafts.rows;
  const [title, setTitle] = useState(prefill?.title ?? "");
  const [brief, setBrief] = useState(prefill?.brief ?? "");
  const [compensation, setCompensation] = useState<Compensation>(() => {
    const wanted = prefill?.compensation ?? "paid";
    // A paid-only creator can't take barter: start on Paid + product, the closest choice.
    return wanted === "barter" && creator.paid_only ? "paid_plus_product" : wanted;
  });
  const suggestion = suggestedPaisa(rates, rows);
  const [amountInput, setAmountInput] = useState<string | null>(() =>
    prefill?.amountPaisa ? rupeesOf(prefill.amountPaisa) : null,
  );
  // Follow the rates until the brand types an amount of their own.
  const amount = amountInput ?? (suggestion !== null && suggestion <= rupeesToPaisa(MAX_RATE_RUPEES) ? rupeesOf(suggestion) : "");
  const [product, setProduct] = useState(prefill?.productDetails ?? "");
  const [deadline, setDeadline] = useState(() => prefill?.deadline ?? addDays(today, 14));
  const [paymentDue, setPaymentDue] = useState(() => prefill?.paymentDue ?? addDays(prefill?.deadline ?? today, prefill?.deadline ? 7 : 21));
  const [errors, setErrors] = useState<Record<string, string>>({});
  const [duplicate, setDuplicate] = useState<{ id: string | null } | null>(null);
  const [fireKey, setFireKey] = useState(0);
  const sent = fireKey > 0;

  const hasCash = compensation !== "barter";
  const hasProduct = compensation !== "paid";
  const sparks = me.wallet.sparks;
  const verified = Boolean(me.user.email_verified_at);

  // Sparks bought in another tab show up when the brand comes back to this one.
  useEffect(() => {
    const onFocus = () => void queryClient.invalidateQueries({ queryKey: meQueryKey });
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [queryClient]);

  useEffect(() => {
    if (!sent || !create.data) return;
    const reduce = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    const id = create.data.id;
    const timer = setTimeout(() => router.push(`/brand/deals/${id}`), reduce ? 400 : 1300);
    return () => clearTimeout(timer);
  }, [sent, create.data, router]);

  function clear(...keys: string[]) {
    if (!keys.some((k) => k in errors)) return;
    setErrors((prev) => {
      const next = { ...prev };
      for (const k of keys) delete next[k];
      return next;
    });
  }

  function updateRow(index: number, patch: Partial<Row>) {
    drafts.update(index, patch);
    clear(...Object.keys(patch).map((k) => `deliverables[${index}].${k}`), "deliverables");
  }

  function addRow() {
    drafts.add(kindOptions[0]?.value ?? "reel");
  }

  function removeRow(index: number) {
    if (rows.length <= 1) return;
    drafts.remove(index);
    // Row errors are positional: drop them all rather than show one under the wrong row.
    setErrors((prev) => Object.fromEntries(Object.entries(prev).filter(([k]) => !k.startsWith("deliverables"))));
  }

  function onDeadline(value: string) {
    setDeadline(value);
    // Keep payment on or after the post date.
    if (isIsoDate(value) && isIsoDate(paymentDue) && paymentDue < value) setPaymentDue(value);
    clear("deadline", "payment_due");
  }

  /** Mirrors the API's checks, so most mistakes never leave the page. */
  function validate(): { body: OfferInput | null; errors: Record<string, string> } {
    const e: Record<string, string> = {};
    const e2 = t.errors;
    const cleanTitle = title.trim().replace(/\s+/g, " ");
    if (cleanTitle.length < LIMITS.titleMin || cleanTitle.length > LIMITS.titleMax) e.title = e2.title;
    const cleanBrief = brief.trim();
    if (!cleanBrief) e.brief = e2.brief;
    else if (cleanBrief.length > LIMITS.brief) e.brief = fmt(e2.briefLong, { max: LIMITS.brief.toLocaleString("en-PK") });
    Object.assign(e, validateDeliverables(rows, e2));
    let amountPaisa: number | null = null;
    if (hasCash) {
      const parsed = parseRupees(amount);
      if (!parsed.ok) e.amount_paisa = parsed.reason === "max" ? e2.amountMax : parsed.reason === "zero" ? e2.amount : e2.amountFormat;
      else if (parsed.rupees === null) e.amount_paisa = e2.amount;
      else amountPaisa = rupeesToPaisa(parsed.rupees);
    }
    const cleanProduct = product.trim();
    if (hasProduct) {
      if (!cleanProduct) e.product_details = e2.product;
      else if (cleanProduct.length > LIMITS.product) e.product_details = fmt(e2.productLong, { max: LIMITS.product });
    }
    const minDeadline = addDays(today, 1);
    if (!isIsoDate(deadline)) e.deadline = e2.date;
    else if (deadline < minDeadline) e.deadline = e2.deadlineMin;
    else if (deadline > addDays(today, LIMITS.deadlineDays)) e.deadline = e2.deadlineMax;
    if (!isIsoDate(paymentDue)) e.payment_due = e2.date;
    else if (isIsoDate(deadline) && paymentDue < deadline) e.payment_due = e2.dueMin;
    else if (isIsoDate(deadline) && paymentDue > addDays(deadline, LIMITS.dueDays)) e.payment_due = e2.dueMax;

    if (Object.keys(e).length) return { body: null, errors: e };
    return {
      errors: e,
      body: {
        creator_username: creator.username,
        title: cleanTitle,
        brief: cleanBrief,
        deliverables: deliverablesBody(rows),
        compensation,
        amount_paisa: hasCash ? amountPaisa : null,
        product_details: hasProduct ? cleanProduct : null,
        deadline,
        payment_due: paymentDue,
      },
    };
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
      // A radio is visually hidden: scroll its card into view instead.
      (el.closest("label") ?? el).scrollIntoView({ behavior: reduce ? "auto" : "smooth", block: "center" });
      el.focus({ preventScroll: true });
    });
  }

  function onSubmit(event: FormEvent) {
    event.preventDefault();
    if (create.isPending || sent) return;
    create.reset();
    setDuplicate(null);
    const { body, errors: found } = validate();
    setErrors(found);
    if (!body) {
      focusFirstInvalid();
      return;
    }
    create.mutate(body, {
      onSuccess: (deal) => {
        router.prefetch(`/brand/deals/${deal.id}`);
        setFireKey(1);
      },
      onError: (error) => {
        if (error instanceof ApiError && error.code === "duplicate_open_offer") {
          void findOpenOffer(creator.username).then((d) => setDuplicate({ id: d?.id ?? null }));
        }
        if (error instanceof ApiError && error.code === "creator_paid_only") {
          setErrors({ compensation: fmt(t.paidOnlyError, { name }) });
        }
        const fields = fieldErrors(error);
        if (Object.keys(fields).length) {
          setErrors(fields);
          focusFirstInvalid();
        }
      },
    });
  }

  const code = create.error instanceof ApiError ? create.error.code : null;
  const fieldKeys = Object.keys(errors);
  const formAlert =
    create.isError &&
    !["insufficient_sparks", "email_unverified", "duplicate_open_offer", "creator_paid_only"].includes(code ?? "") &&
    !(source && (code === "invalid_state" || code === "not_found"))
      ? code === "validation_failed" && fieldKeys.length
        ? t.fixFields
        : problemMessage(create.error, all)
      : !create.isError && fieldKeys.length > 1
        ? t.fixFields
        : null;

  return (
    <>
      <Link
        href={source ? `/brand/campaigns/${source.campaignId}` : creatorHref(creator.username)}
        className="tap-target relative mb-5 inline-flex h-10 items-center gap-2 rounded-full pr-3 text-sm font-semibold text-muted transition-colors hover:text-fg"
      >
        <ArrowLeft className="size-4" aria-hidden /> {source ? all.convert.back : t.back}
      </Link>
      <PageHeader title={t.title} sub={source ? fmt(all.convert.sub, { title: source.campaignTitle }) : t.sub} />

      {(!verified || code === "email_unverified") && <UnverifiedAlert email={me.user.email ?? ""} className="mb-6" />}

      <form ref={formRef} onSubmit={onSubmit} noValidate className={asideGrid}>
        <div className="flex min-w-0 flex-col gap-6">
          <CreatorSummary creator={creator} options={options.data} />

          <FormColumns
            first={
              <>
                <Panel title={t.briefTitle}>
                  <div className="space-y-5">
                    <TextField
                      label={t.titleLabel}
                      placeholder={t.titlePlaceholder}
                      value={title}
                      maxLength={LIMITS.titleMax + 20}
                      onChange={(e) => {
                        setTitle(e.target.value);
                        clear("title");
                      }}
                      error={errors.title}
                      hint={t.titleHint}
                      autoComplete="off"
                    />
                    <TextAreaField
                      label={t.briefLabel}
                      placeholder={t.briefPlaceholder}
                      value={brief}
                      rows={6}
                      onChange={(e) => {
                        setBrief(e.target.value);
                        clear("brief");
                      }}
                      error={errors.brief}
                      counter={fmt(t.count, { n: brief.trim().length.toLocaleString("en-PK"), max: LIMITS.brief.toLocaleString("en-PK") })}
                    />
                  </div>
                </Panel>

                <DeliverablesPanel
                  title={t.deliverablesTitle}
                  sub={t.deliverablesSub}
                  maxRowsText={t.maxRows}
                  rows={rows}
                  kinds={kindOptions}
                  errors={errors}
                  onUpdate={updateRow}
                  onAdd={addRow}
                  onRemove={removeRow}
                />
              </>
            }
            second={
              <>
                <Panel title={t.payTitle}>
                  <CompensationField
                    value={compensation}
                    onChange={(c) => {
                      setCompensation(c);
                      clear("compensation", "amount_paisa", "product_details");
                    }}
                    error={errors.compensation}
                    disabled={(c) => c === "barter" && creator.paid_only}
                    describedBy="barter-off"
                    note={
                      creator.paid_only && (
                        <p id="barter-off" className="mt-2 flex items-start gap-2 text-sm text-muted">
                          <Banknote className="mt-0.5 size-4 shrink-0" aria-hidden /> {fmt(t.barterOff, { name })}
                        </p>
                      )
                    }
                  />

                  <div className="mt-5 space-y-5">
                    {hasCash && (
                      <AmountField
                        value={amount}
                        suggestion={suggestion}
                        error={errors.amount_paisa}
                        onChange={(value) => {
                          setAmountInput(value);
                          clear("amount_paisa");
                        }}
                      />
                    )}
                    {hasProduct && (
                      <TextAreaField
                        label={t.productLabel}
                        placeholder={t.productPlaceholder}
                        value={product}
                        rows={3}
                        onChange={(e) => {
                          setProduct(e.target.value);
                          clear("product_details");
                        }}
                        error={errors.product_details}
                        counter={fmt(t.count, { n: product.trim().length, max: LIMITS.product })}
                      />
                    )}
                  </div>
                </Panel>

                <Panel>
                  <h2 className="font-display text-lg font-bold tracking-tight">{t.datesTitle}</h2>
                  <p className="mt-1 text-sm text-muted">{t.datesSub}</p>
                  <div className="@container mt-4">
                    <div className="grid gap-5 @md:grid-cols-2">
                      <TextField
                        label={t.deadlineLabel}
                        type="date"
                        value={deadline}
                        min={addDays(today, 1)}
                        max={addDays(today, LIMITS.deadlineDays)}
                        onChange={(e) => onDeadline(e.target.value)}
                        error={errors.deadline}
                        hint={t.deadlineHint}
                        className="[&_input]:font-mono"
                      />
                      <TextField
                        label={t.paymentDueLabel}
                        type="date"
                        value={paymentDue}
                        min={isIsoDate(deadline) ? deadline : addDays(today, 1)}
                        max={isIsoDate(deadline) ? addDays(deadline, LIMITS.dueDays) : undefined}
                        onChange={(e) => {
                          setPaymentDue(e.target.value);
                          clear("payment_due");
                        }}
                        error={errors.payment_due}
                        hint={t.paymentDueHint}
                        className="[&_input]:font-mono"
                      />
                    </div>
                  </div>
                </Panel>
              </>
            }
          />
        </div>

        <div className={stickyAside}>
          {/* The live summary needs the room beside the form; on phones the form itself is the summary. */}
          <OfferSummary
            creator={creator}
            title={title}
            rows={rows}
            options={options.data}
            compensation={compensation}
            amount={amount}
            deadline={deadline}
            paymentDue={paymentDue}
            today={today}
            className="hidden xl:block"
          />

          <div aria-live="polite" className="space-y-4 empty:hidden">
            {code === "insufficient_sparks" && <NoSparksAlert />}
            {code === "duplicate_open_offer" && <DuplicateAlert name={name} duplicate={duplicate} />}
            {source && (code === "invalid_state" || code === "not_found") && (
              <ApplicationGoneAlert campaignId={source.campaignId} notFound={code === "not_found"} />
            )}
            {formAlert && <Alert>{formAlert}</Alert>}
          </div>

          <section className="box @container rounded-3xl p-5 md:p-6">
            <div className="flex flex-col gap-5 @xl:flex-row @xl:items-center @xl:justify-between">
              <div className="flex items-start gap-3">
                <span className="grid size-10 shrink-0 place-items-center rounded-full border-2 border-ink bg-volt text-ink" aria-hidden>
                  <Zap className="size-5 fill-ink" />
                </span>
                <div className="min-w-0">
                  <p className="font-display text-lg font-bold tracking-tight">{t.costTitle}</p>
                  <p className="mt-0.5 text-sm leading-relaxed text-muted">{t.costBody}</p>
                  <p className="mt-1 text-sm font-semibold">
                    {sparks === 1
                      ? t.balanceOne
                      : fmtNode(t.balance, { n: <span className="font-mono">{sparks.toLocaleString("en-PK")}</span> })}
                    {sparks === 0 && purchasesEnabled && (
                      <>
                        {" "}
                        <a
                          href={BUY_SPARKS_HREF}
                          target="_blank"
                          rel="noopener"
                          className="font-semibold text-accent-text underline underline-offset-4"
                        >
                          {t.buySparks}
                          <span className="sr-only"> {t.newTab}</span>
                        </a>
                      </>
                    )}
                  </p>
                </div>
              </div>
              <button
                type="submit"
                disabled={create.isPending || sent}
                className={buttonClasses("volt", "md", "w-full shrink-0 @xl:w-auto")}
              >
                {create.isPending ? (
                  <LoaderCircle className="size-[18px] animate-spin" aria-hidden />
                ) : (
                  <Send className="size-[18px]" aria-hidden />
                )}
                {create.isPending ? t.submitting : t.submit}
              </button>
            </div>
          </section>

          {sent && (
            <p role="status" className="text-center font-semibold">
              {t.sentTitle} <span className="font-normal text-muted">{t.sentBody}</span>
            </p>
          )}
        </div>
      </form>

      <div className="pointer-events-none fixed inset-0 z-[60]" aria-hidden>
        <Confetti fireKey={fireKey} count={64} />
      </div>
    </>
  );
}

/**
 * The offer at a glance beside the form (xl and up), live as the brand types: who it goes to, the
 * title, the work, the pay and both dates. Empty fields show a dash, so gaps are easy to spot.
 */
function OfferSummary({
  creator,
  title,
  rows,
  options,
  compensation,
  amount,
  deadline,
  paymentDue,
  today,
  className,
}: {
  creator: OfferTarget;
  title: string;
  rows: Row[];
  options: Options | undefined;
  compensation: Compensation;
  amount: string;
  deadline: string;
  paymentDue: string;
  /** Today in Asia/Karachi: dates in another year show it. */
  today: string;
  className?: string;
}) {
  const { t: all } = usePrefs();
  const t = all.offer;
  const deliverables = useDeliverablesLine(rows.filter((r) => isKind(r.kind)), options);
  const parsed = parseRupees(amount);
  const paisa = parsed.ok && parsed.rupees !== null ? rupeesToPaisa(parsed.rupees) : null;
  const hasCash = compensation !== "barter";
  const comp = t.compensation[compensation]?.label ?? compensation;
  const dash = <span className="text-muted">-</span>;
  const withYear = (d: string) => d.slice(0, 4) !== today.slice(0, 4);

  return (
    <section aria-labelledby="offer-summary-title" className={cn("box rounded-3xl p-5 md:p-6", className)}>
      <h2 id="offer-summary-title" className="font-display text-lg font-bold tracking-tight">
        {t.summaryTitle}
      </h2>
      <div className="mt-4 flex min-w-0 items-center gap-3">
        <Avatar src={creator.profile_picture_url} name={creator.display_name || creator.username} className="size-10 text-base" />
        <div className="min-w-0">
          <p className="text-xs font-medium text-muted">{t.creatorLabel}</p>
          <p className="truncate font-semibold">{creator.display_name}</p>
        </div>
      </div>
      <dl className="mt-4 divide-y-2 divide-line border-t-2 border-line text-sm">
        <SummaryRow label={t.titleLabel}>
          {title.trim() ? <span className="[overflow-wrap:anywhere]">{title.trim()}</span> : dash}
        </SummaryRow>
        <SummaryRow label={t.deliverablesTitle}>{deliverables || dash}</SummaryRow>
        <SummaryRow label={t.payTitle}>
          {hasCash ? paisa !== null ? <span className="font-mono">{formatPkr(paisa)}</span> : dash : null}
          <span className={cn("block", hasCash ? "text-xs font-normal text-muted" : undefined)}>{comp}</span>
        </SummaryRow>
        <SummaryRow label={t.deadlineLabel}>
          {isIsoDate(deadline) ? <span className="font-mono">{formatDay(deadline, withYear(deadline))}</span> : dash}
        </SummaryRow>
        <SummaryRow label={t.paymentDueLabel}>
          {isIsoDate(paymentDue) ? <span className="font-mono">{formatDay(paymentDue, withYear(paymentDue))}</span> : dash}
        </SummaryRow>
      </dl>
    </section>
  );
}

function SummaryRow({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="flex items-start justify-between gap-4 py-2.5">
      <dt className="shrink-0 text-muted">{label}</dt>
      <dd className="min-w-0 text-right font-semibold">{children}</dd>
    </div>
  );
}

/** Who the offer goes to: avatar, name, Real-ness, paid-only and their rates. */
function CreatorSummary({ creator, options }: { creator: OfferTarget; options: Options | undefined }) {
  const { t: all, lang } = usePrefs();
  const t = all.offer;
  const band = bandFor(creator.realness);
  const rateItems = (["reel", "story", "post"] as const)
    .map((kind) => ({ kind, paisa: rateFor(creator.rates, kind) }))
    .filter((r): r is { kind: "reel" | "story" | "post"; paisa: number } => r.paisa !== null);

  return (
    <section aria-label={t.creatorLabel} className="box @container rounded-3xl p-5 md:p-6">
      <div className="flex flex-col gap-5 @xl:flex-row @xl:items-center @xl:justify-between">
        <div className="flex min-w-0 items-center gap-4">
          <Avatar src={creator.profile_picture_url} name={creator.display_name || creator.username} className="size-16 text-2xl" />
          <div className="min-w-0">
            <p className="text-sm text-muted">{t.creatorLabel}</p>
            <p className="truncate font-display text-xl font-bold leading-tight tracking-tight">{creator.display_name}</p>
            <p className="truncate text-sm text-muted">@{creator.username}</p>
            <div className="mt-2 flex flex-wrap items-center gap-2">
              <span className="inline-flex items-center gap-1.5 text-sm font-semibold">
                {t.realness}{" "}
                {creator.realness === null ? (
                  <span className="text-muted">{t.realnessNew}</span>
                ) : (
                  <>
                    <span className="font-mono">{creator.realness}</span>
                    <BandChip band={band} />
                  </>
                )}
              </span>
              {creator.paid_only && (
                <Sticker color="volt" icon={<Banknote />} rotate={-2} className="ml-1">
                  {t.paidOnly}
                </Sticker>
              )}
            </div>
          </div>
        </div>

        <div className="min-w-0 @xl:max-w-[18rem] @xl:text-right">
          <p className="text-sm font-semibold">{t.ratesTitle}</p>
          {rateItems.length ? (
            <dl className="mt-1.5 flex flex-wrap gap-x-4 gap-y-1 @xl:justify-end">
              {rateItems.map((r) => (
                <div key={r.kind} className="flex items-baseline gap-1.5">
                  <dt className="text-sm text-muted">{keyLabel(r.kind, options?.deliverable_kinds, lang)}</dt>
                  <dd className="font-mono text-sm font-semibold">{formatPkr(r.paisa)}</dd>
                </div>
              ))}
            </dl>
          ) : (
            <p className="mt-1 text-sm text-muted">{t.ratesNone}</p>
          )}
        </div>
      </div>
    </section>
  );
}

function AmountField({
  value,
  suggestion,
  error,
  onChange,
}: {
  value: string;
  suggestion: number | null;
  error?: string;
  onChange: (value: string) => void;
}) {
  const t = usePrefs().t.offer;
  const hintId = useId();
  const parsed = parseRupees(value);
  const current = parsed.ok && parsed.rupees !== null ? rupeesToPaisa(parsed.rupees) : null;
  const showUse = suggestion !== null && suggestion !== current && suggestion <= rupeesToPaisa(MAX_RATE_RUPEES);
  const hint: ReactNode =
    suggestion !== null ? (
      <span className="flex flex-wrap items-center gap-x-2 gap-y-1">
        <span>{fmtNode(t.amountFromRates, { amount: <span className="font-mono">{formatPkr(suggestion)}</span> })}</span>
        {showUse && (
          <button
            type="button"
            onClick={() => onChange(rupeesOf(suggestion))}
            className="tap-target relative font-semibold text-accent-text underline underline-offset-4"
          >
            {fmtNode(t.amountUse, { amount: <span className="font-mono">{formatPkr(suggestion)}</span> })}
          </button>
        )}
      </span>
    ) : (
      t.amountHint
    );

  return (
    <div>
      <TextField
        label={t.amountLabel}
        icon={<span className="font-mono text-sm font-semibold">Rs</span>}
        inputMode="numeric"
        autoComplete="off"
        placeholder="15,000"
        value={value}
        onChange={(e) => onChange(e.target.value)}
        error={error}
        aria-describedby={error ? undefined : hintId}
        className="max-w-sm [&_input]:font-mono"
      />
      {!error && (
        <div id={hintId} className="mt-1.5 text-sm text-muted">
          {hint}
        </div>
      )}
    </div>
  );
}

/** "Verify your email" with a resend button (offers and campaigns need a verified brand). */
export function UnverifiedAlert({ email, className, title }: { email: string; className?: string; title?: string }) {
  const { t: all } = usePrefs();
  const t = all.offer;
  const resend = useResendVerification();
  return (
    <Alert
      tone="error"
      title={title ?? t.unverifiedTitle}
      className={className}
      action={
        resend.isSuccess ? (
          <p className="font-semibold">{t.resent}</p>
        ) : (
          <button
            type="button"
            onClick={() => resend.mutate()}
            disabled={resend.isPending}
            className="tap-target relative inline-flex h-10 items-center gap-2 rounded-full border-2 border-ink bg-ink px-4 text-sm font-semibold text-cream transition-transform duration-150 hover:-translate-y-0.5 disabled:opacity-70"
          >
            <MailWarning className="size-4" aria-hidden /> {resend.isPending ? t.resending : t.resend}
          </button>
        )
      }
    >
      {fmt(t.unverifiedBody, { email })}
      {resend.isError && <span className="mt-1 block font-semibold">{problemMessage(resend.error, all)}</span>}
    </Alert>
  );
}

function NoSparksAlert() {
  const t = usePrefs().t.offer;
  return (
    <Alert
      tone="error"
      title={t.noSparksTitle}
      action={
        // A new tab keeps the draft here; the API checks the balance again on send.
        <PurchaseLink
          href={BUY_SPARKS_HREF}
          newTab
          className="tap-target relative inline-flex h-10 items-center gap-2 rounded-full border-2 border-ink bg-ink px-4 text-sm font-semibold text-cream transition-transform duration-150 hover:-translate-y-0.5"
        >
          <Zap className="size-4 fill-cream" aria-hidden /> {t.buySparks}
          <span className="sr-only"> {t.newTab}</span>
        </PurchaseLink>
      }
    >
      {t.noSparksBody}
    </Alert>
  );
}

function DuplicateAlert({ name, duplicate }: { name: string; duplicate: { id: string | null } | null }) {
  const t = usePrefs().t.offer;
  const href = duplicate?.id ? `/brand/deals/${duplicate.id}` : "/brand/deals?tab=offers";
  return (
    <Alert
      tone="error"
      title={fmt(t.duplicateTitle, { name })}
      action={
        <Link
          href={href}
          className="tap-target relative inline-flex h-10 items-center gap-2 rounded-full border-2 border-ink bg-ink px-4 text-sm font-semibold text-cream transition-transform duration-150 hover:-translate-y-0.5"
        >
          {duplicate?.id ? t.duplicateOpen : t.duplicateList} <ArrowRight className="size-4" aria-hidden />
        </Link>
      }
    >
      {t.duplicateBody}
    </Alert>
  );
}

/** The application was answered meanwhile (409), or the creator can't get offers now (404). */
function ApplicationGoneAlert({ campaignId, notFound }: { campaignId: string; notFound: boolean }) {
  const t = usePrefs().t.convert;
  return (
    <Alert
      tone="error"
      title={notFound ? t.goneTitleMissing : t.goneTitle}
      action={
        <Link
          href={`/brand/campaigns/${campaignId}`}
          className="tap-target relative inline-flex h-10 items-center gap-2 rounded-full border-2 border-ink bg-ink px-4 text-sm font-semibold text-cream transition-transform duration-150 hover:-translate-y-0.5"
        >
          {t.back} <ArrowRight className="size-4" aria-hidden />
        </Link>
      }
    >
      {notFound ? t.goneBodyMissing : t.goneBody}
    </Alert>
  );
}

/** No `?creator=`, or a username that isn't (or is no longer) on CollabSeal. */
export function OfferPickCreator() {
  const t = usePrefs().t.offer;
  return (
    <>
      <PageHeader title={t.title} />
      <Panel>
        <EmptyState
          icon={<SearchX />}
          title={t.pickTitle}
          body={t.pickBody}
          action={
            <Link href="/brand/discover" className={buttonClasses("volt", "sm")}>
              {t.pickCta} <ArrowRight className="size-4" aria-hidden />
            </Link>
          }
        />
      </Panel>
    </>
  );
}
