"use client";

import {
  ArrowLeft,
  ArrowRight,
  Banknote,
  LoaderCircle,
  MailWarning,
  Minus,
  Plus,
  SearchX,
  Send,
  Trash2,
  Zap,
} from "lucide-react";
import { useQueryClient } from "@tanstack/react-query";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useEffect, useMemo, useRef, useState, type FormEvent, type ReactNode } from "react";
import { meQueryKey, useMe } from "@/components/app/me-context";
import { EmptyState, PageHeader, Panel } from "@/components/app/page-parts";
import { usePrefs } from "@/components/providers";
import { Alert } from "@/components/ui/alert";
import { buttonClasses } from "@/components/ui/button";
import { Confetti } from "@/components/ui/confetti";
import { SelectField, TextAreaField, TextField } from "@/components/ui/field";
import { Sticker } from "@/components/ui/sticker";
import { useResendVerification } from "@/features/auth/use-resend-verification";
import { BUY_SPARKS_HREF } from "@/features/billing/links";
import { BandChip, bandFor, creatorHref } from "@/features/brand/creator-card";
import { useOptions } from "@/features/creator/api";
import { Avatar } from "@/features/creator/avatar";
import { keyLabel, optionLabel } from "@/features/creator/labels";
import { fmt } from "@/i18n/format";
import { fmtNode } from "@/i18n/format-node";
import { ApiError } from "@/lib/api/client";
import { fieldErrors, problemMessage } from "@/lib/api/problem";
import type { Compensation, DeliverableKind, OfferInput, Options, PublicCreator } from "@/lib/api/types";
import { cn } from "@/lib/cn";
import { addDays, isIsoDate } from "@/lib/dates";
import { formatPkr, MAX_RATE_RUPEES, parseRupees, rupeesToPaisa } from "@/lib/money";
import { findOpenOffer, useCreateOffer } from "./api";

/** Offer limits (SPEC §3, `domain::offer`). */
const LIMITS = {
  titleMin: 3,
  titleMax: 120,
  brief: 4000,
  notes: 200,
  product: 500,
  rows: 10,
  count: 10,
  deadlineDays: 180,
  dueDays: 90,
} as const;

const COMPENSATIONS: Compensation[] = ["paid", "barter", "paid_plus_product"];
const KINDS: DeliverableKind[] = ["reel", "story", "post", "carousel"];

function isKind(value: string): value is DeliverableKind {
  return (KINDS as string[]).includes(value);
}

type Row = { uid: number; kind: string; count: number; notes: string };
type Rates = NonNullable<PublicCreator["rates"]>;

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
 * the brand lands in the new deal room.
 */
export function OfferComposer({
  creator,
  initialOptions,
  today,
}: {
  creator: PublicCreator;
  initialOptions: Options | null;
  /** Today in Asia/Karachi (`YYYY-MM-DD`), from the server so both renders agree. */
  today: string;
}) {
  const me = useMe();
  const { t: all, lang } = usePrefs();
  const t = all.offer;
  const router = useRouter();
  const queryClient = useQueryClient();
  const options = useOptions(initialOptions);
  const create = useCreateOffer();
  const formRef = useRef<HTMLFormElement>(null);
  const name = creator.display_name || `@${creator.username}`;
  const rates = creator.rates;

  const kindOptions = useMemo(() => {
    const items = options.data?.deliverable_kinds;
    return items?.length
      ? items.map((k) => ({ value: k.key, label: optionLabel(k, lang) }))
      : KINDS.map((k) => ({ value: k, label: keyLabel(k, undefined, lang) ?? k }));
  }, [options.data, lang]);

  // One row to start: the first kind the creator has a rate for (reel when none).
  const [rows, setRows] = useState<Row[]>(() => {
    const kind = ["reel", "post", "story"].find((k) => rateFor(rates, k) !== null) ?? "reel";
    return [{ uid: 1, kind, count: 1, notes: "" }];
  });
  const nextUid = useRef(2);
  const [title, setTitle] = useState("");
  const [brief, setBrief] = useState("");
  const [compensation, setCompensation] = useState<Compensation>("paid");
  const suggestion = suggestedPaisa(rates, rows);
  const [amountInput, setAmountInput] = useState<string | null>(null);
  // Follow the rates until the brand types an amount of their own.
  const amount = amountInput ?? (suggestion !== null && suggestion <= rupeesToPaisa(MAX_RATE_RUPEES) ? rupeesOf(suggestion) : "");
  const [product, setProduct] = useState("");
  const [deadline, setDeadline] = useState(() => addDays(today, 14));
  const [paymentDue, setPaymentDue] = useState(() => addDays(today, 21));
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
    setRows((prev) => prev.map((r, i) => (i === index ? { ...r, ...patch } : r)));
    clear(...Object.keys(patch).map((k) => `deliverables[${index}].${k}`), "deliverables");
  }

  function addRow() {
    if (rows.length >= LIMITS.rows) return;
    setRows((prev) => [...prev, { uid: nextUid.current++, kind: kindOptions[0]?.value ?? "reel", count: 1, notes: "" }]);
  }

  function removeRow(index: number) {
    if (rows.length <= 1) return;
    setRows((prev) => prev.filter((_, i) => i !== index));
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
    rows.forEach((r, i) => {
      if (!isKind(r.kind)) e[`deliverables[${i}].kind`] = e2.kind;
      if (!Number.isInteger(r.count) || r.count < 1 || r.count > LIMITS.count) e[`deliverables[${i}].count`] = e2.count;
      if (r.notes.trim().length > LIMITS.notes) e[`deliverables[${i}].notes`] = fmt(e2.notes, { max: LIMITS.notes });
    });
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
        deliverables: rows.flatMap((r) => (isKind(r.kind) ? [{ kind: r.kind, count: r.count, notes: r.notes.trim() || null }] : [])),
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
      const el = formRef.current?.querySelector<HTMLElement>('[aria-invalid="true"]');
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
    create.isError && !["insufficient_sparks", "email_unverified", "duplicate_open_offer", "creator_paid_only"].includes(code ?? "")
      ? code === "validation_failed" && fieldKeys.length
        ? t.fixFields
        : problemMessage(create.error, all)
      : !create.isError && fieldKeys.length > 1
        ? t.fixFields
        : null;

  return (
    <div className="mx-auto max-w-3xl">
      <Link
        href={creatorHref(creator.username)}
        className="mb-5 inline-flex h-10 items-center gap-2 rounded-full pr-3 text-sm font-semibold text-muted transition-colors hover:text-fg"
      >
        <ArrowLeft className="size-4" aria-hidden /> {t.back}
      </Link>
      <PageHeader title={t.title} sub={t.sub} />

      <CreatorSummary creator={creator} options={options.data} />

      {(!verified || code === "email_unverified") && <UnverifiedAlert email={me.user.email ?? ""} className="mt-6" />}

      <form ref={formRef} onSubmit={onSubmit} noValidate className="mt-6 space-y-6">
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

        <Panel>
          <h2 className="font-display text-lg font-bold tracking-tight">{t.deliverablesTitle}</h2>
          <p className="mt-1 text-sm text-muted">{t.deliverablesSub}</p>
          <ol className="mt-4 space-y-3">
            {rows.map((row, i) => (
              <DeliverableRow
                key={row.uid}
                index={i}
                row={row}
                kinds={kindOptions}
                errors={errors}
                canRemove={rows.length > 1}
                onChange={(patch) => updateRow(i, patch)}
                onRemove={() => removeRow(i)}
              />
            ))}
          </ol>
          {errors.deliverables && <p className="mt-2 text-sm font-medium text-danger">{errors.deliverables}</p>}
          <div className="mt-4 flex flex-wrap items-center gap-3">
            <button
              type="button"
              onClick={addRow}
              disabled={rows.length >= LIMITS.rows}
              className={buttonClasses("outline", "sm")}
            >
              <Plus className="size-4" aria-hidden /> {t.add}
            </button>
            {rows.length >= LIMITS.rows && <p className="text-sm text-muted">{t.maxRows}</p>}
          </div>
        </Panel>

        <Panel title={t.payTitle}>
          <fieldset className="@container">
            <legend className="mb-1.5 text-sm font-semibold">{t.compensationLabel}</legend>
            <div className="grid gap-2 @md:grid-cols-3">
              {COMPENSATIONS.map((c) => {
                const disabled = c === "barter" && creator.paid_only;
                const copy = t.compensation[c] ?? { label: c, hint: "" };
                return (
                  <label
                    key={c}
                    className={cn(
                      "group flex min-h-16 cursor-pointer flex-col justify-center rounded-2xl border-2 border-line bg-bg px-4 py-2.5 transition-colors duration-150",
                      "hover:border-fg has-[:checked]:border-ink has-[:checked]:bg-volt has-[:checked]:text-ink",
                      "has-[:focus-visible]:shadow-[3px_3px_0_0_var(--focus)]",
                      disabled && "cursor-not-allowed border-dashed bg-surface-2 text-muted hover:border-line",
                      errors.compensation && "border-danger",
                    )}
                  >
                    <input
                      type="radio"
                      name="compensation"
                      value={c}
                      checked={compensation === c}
                      disabled={disabled}
                      aria-invalid={errors.compensation && compensation === c ? true : undefined}
                      aria-describedby={disabled ? "barter-off" : undefined}
                      onChange={() => {
                        setCompensation(c);
                        clear("compensation", "amount_paisa", "product_details");
                      }}
                      className="sr-only"
                    />
                    <span className="font-semibold">{copy.label}</span>
                    <span className="text-sm text-muted group-has-[:checked]:text-ink">{copy.hint}</span>
                  </label>
                );
              })}
            </div>
            {creator.paid_only && (
              <p id="barter-off" className="mt-2 flex items-start gap-2 text-sm text-muted">
                <Banknote className="mt-0.5 size-4 shrink-0" aria-hidden /> {fmt(t.barterOff, { name })}
              </p>
            )}
            {errors.compensation && <p className="mt-2 text-sm font-medium text-danger">{errors.compensation}</p>}
          </fieldset>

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
          <div className="mt-4 grid gap-5 sm:grid-cols-2">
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
        </Panel>

        <div aria-live="polite" className="space-y-4">
          {code === "insufficient_sparks" && <NoSparksAlert />}
          {code === "duplicate_open_offer" && <DuplicateAlert name={name} duplicate={duplicate} />}
          {formAlert && <Alert>{formAlert}</Alert>}
        </div>

        <section className="box flex flex-col gap-5 rounded-3xl p-5 md:flex-row md:items-center md:justify-between md:p-6">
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
                {sparks === 0 && (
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
            className={buttonClasses("volt", "md", "w-full shrink-0 md:w-auto")}
          >
            {create.isPending ? (
              <LoaderCircle className="size-[18px] animate-spin" aria-hidden />
            ) : (
              <Send className="size-[18px]" aria-hidden />
            )}
            {create.isPending ? t.submitting : t.submit}
          </button>
        </section>

        {sent && (
          <p role="status" className="text-center font-semibold">
            {t.sentTitle} <span className="font-normal text-muted">{t.sentBody}</span>
          </p>
        )}
      </form>

      <div className="pointer-events-none fixed inset-0 z-[60]" aria-hidden>
        <Confetti fireKey={fireKey} count={64} />
      </div>
    </div>
  );
}

/** Who the offer goes to: avatar, name, Real-ness, paid-only and their rates. */
function CreatorSummary({ creator, options }: { creator: PublicCreator; options: Options | undefined }) {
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

function DeliverableRow({
  index,
  row,
  kinds,
  errors,
  canRemove,
  onChange,
  onRemove,
}: {
  index: number;
  row: Row;
  kinds: { value: string; label: string }[];
  errors: Record<string, string>;
  canRemove: boolean;
  onChange: (patch: Partial<Row>) => void;
  onRemove: () => void;
}) {
  const t = usePrefs().t.offer;
  const n = index + 1;
  const err = (field: string) => errors[`deliverables[${index}].${field}`];
  const countErr = err("count");

  return (
    <li className="@container rounded-2xl border-2 border-line p-3 md:p-4">
      <fieldset>
        <legend className="sr-only">{fmt(t.rowLabel, { n })}</legend>
        <div className="grid gap-3 @lg:grid-cols-[minmax(0,10rem)_auto_minmax(0,1fr)_auto] @lg:items-start">
          <div className="flex items-end gap-3 @lg:contents">
            <SelectField
              label={t.kind}
              options={kinds}
              value={row.kind}
              onChange={(e) => onChange({ kind: e.target.value })}
              error={err("kind")}
              className="min-w-0 flex-1"
            />
            <div className="shrink-0">
              <span className="mb-1.5 block text-sm font-semibold" id={`count-${row.uid}`}>
                {t.howMany}
              </span>
              <div
                role="group"
                aria-labelledby={`count-${row.uid}`}
                className={cn(
                  "flex h-12 items-center rounded-2xl border-2 bg-bg",
                  countErr ? "border-danger" : "border-line",
                )}
              >
                <button
                  type="button"
                  onClick={() => onChange({ count: Math.max(1, row.count - 1) })}
                  disabled={row.count <= 1}
                  aria-label={t.fewer}
                  className="grid size-11 place-items-center rounded-l-2xl text-fg transition-colors hover:bg-surface-2 disabled:text-muted disabled:opacity-50"
                >
                  <Minus className="size-4" aria-hidden />
                </button>
                <output aria-live="polite" className="w-8 text-center font-mono text-base font-semibold tabular-nums">
                  {row.count}
                </output>
                <button
                  type="button"
                  onClick={() => onChange({ count: Math.min(LIMITS.count, row.count + 1) })}
                  disabled={row.count >= LIMITS.count}
                  aria-label={t.more}
                  className="grid size-11 place-items-center rounded-r-2xl text-fg transition-colors hover:bg-surface-2 disabled:text-muted disabled:opacity-50"
                >
                  <Plus className="size-4" aria-hidden />
                </button>
              </div>
            </div>
            {canRemove && (
              <button
                type="button"
                onClick={onRemove}
                aria-label={fmt(t.remove, { n })}
                className="grid size-12 shrink-0 place-items-center rounded-full text-muted transition-colors hover:bg-surface-2 hover:text-fg @lg:hidden"
              >
                <Trash2 className="size-[18px]" aria-hidden />
              </button>
            )}
          </div>
          <TextField
            label={t.notes}
            placeholder={t.notesPlaceholder}
            value={row.notes}
            maxLength={LIMITS.notes + 20}
            onChange={(e) => onChange({ notes: e.target.value })}
            error={err("notes")}
            className="min-w-0"
          />
          {canRemove && (
            <button
              type="button"
              onClick={onRemove}
              aria-label={fmt(t.remove, { n })}
              className="mt-7 hidden size-12 shrink-0 place-items-center rounded-full text-muted transition-colors hover:bg-surface-2 hover:text-fg @lg:grid"
            >
              <Trash2 className="size-[18px]" aria-hidden />
            </button>
          )}
        </div>
        {countErr && <p className="mt-1.5 text-sm font-medium text-danger">{countErr}</p>}
      </fieldset>
    </li>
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
            className="font-semibold text-accent-text underline underline-offset-4"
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
        className="max-w-sm [&_input]:font-mono"
      />
      {!error && <div className="mt-1.5 text-sm text-muted">{hint}</div>}
    </div>
  );
}

function UnverifiedAlert({ email, className }: { email: string; className?: string }) {
  const { t: all } = usePrefs();
  const t = all.offer;
  const resend = useResendVerification();
  return (
    <Alert
      tone="error"
      title={t.unverifiedTitle}
      className={className}
      action={
        resend.isSuccess ? (
          <p className="font-semibold">{t.resent}</p>
        ) : (
          <button
            type="button"
            onClick={() => resend.mutate()}
            disabled={resend.isPending}
            className="inline-flex h-10 items-center gap-2 rounded-full border-2 border-ink bg-ink px-4 text-sm font-semibold text-cream transition-transform duration-150 hover:-translate-y-0.5 disabled:opacity-70"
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
        <a
          href={BUY_SPARKS_HREF}
          target="_blank"
          rel="noopener"
          className="inline-flex h-10 items-center gap-2 rounded-full border-2 border-ink bg-ink px-4 text-sm font-semibold text-cream transition-transform duration-150 hover:-translate-y-0.5"
        >
          <Zap className="size-4 fill-cream" aria-hidden /> {t.buySparks}
          <span className="sr-only"> {t.newTab}</span>
        </a>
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
          className="inline-flex h-10 items-center gap-2 rounded-full border-2 border-ink bg-ink px-4 text-sm font-semibold text-cream transition-transform duration-150 hover:-translate-y-0.5"
        >
          {duplicate?.id ? t.duplicateOpen : t.duplicateList} <ArrowRight className="size-4" aria-hidden />
        </Link>
      }
    >
      {t.duplicateBody}
    </Alert>
  );
}

/** No `?creator=`, or a username that isn't (or is no longer) on DealPakki. */
export function OfferPickCreator() {
  const t = usePrefs().t.offer;
  return (
    <div className="mx-auto max-w-3xl">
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
    </div>
  );
}
