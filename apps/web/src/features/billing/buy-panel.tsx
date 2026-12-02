"use client";

import { ArrowRight, CircleCheck, Loader2, Mail } from "lucide-react";
import { useEffect, useRef, useState, type RefObject } from "react";
import { useMe } from "@/components/app/me-context";
import { usePrefs } from "@/components/providers";
import { Alert } from "@/components/ui/alert";
import { buttonClasses } from "@/components/ui/button";
import { useResendVerification } from "@/features/auth/use-resend-verification";
import { fmt } from "@/i18n/format";
import { fmtNode } from "@/i18n/format-node";
import { ApiError } from "@/lib/api/client";
import { hasCode, problemMessage } from "@/lib/api/problem";
import type { CheckoutAction, Pass, PaymentMethod, Product } from "@/lib/api/types";
import { cn } from "@/lib/cn";
import { formatPkr } from "@/lib/money";
import { formatKarachiDate } from "@/lib/numbers";
import {
  activePass,
  bestValueId,
  extendedEnd,
  passKindOf,
  perSparkPaisa,
  safeCheckoutUrl,
  useCheckout,
  type BillingRole,
} from "./api";
import { METHODS, productLabel } from "./labels";

type Redirect = { url: string; action: CheckoutAction; method: PaymentMethod };

const mono = (text: string | number) => <span className="font-mono">{text}</span>;

/** Radio card: native input (arrow keys, form semantics), a solid fill with ink text when checked. */
const optionBase = cn(
  "group relative flex cursor-pointer rounded-2xl border-2 border-line bg-bg transition-[background-color,border-color,box-shadow] duration-150",
  "hover:border-fg",
  "has-[:checked]:border-ink has-[:checked]:text-ink has-[:checked]:shadow-[3px_3px_0_0_var(--pop-shadow)]",
  "has-[:focus-visible]:outline has-[:focus-visible]:outline-[3px] has-[:focus-visible]:outline-offset-2 has-[:focus-visible]:outline-[var(--focus)]",
);
/** What you buy is volt; how you pay is lilac, so the two choices read apart at a glance. */
const productOption = cn(optionBase, "has-[:checked]:bg-volt");
const methodOption = cn(optionBase, "has-[:checked]:bg-lilac");
/** Secondary text inside an option: muted at rest, ink on the volt fill. */
const optionSub = "text-muted group-has-[:checked]:text-ink";

/**
 * Pick a product and a method, then `POST /billing/checkout` and follow the action: navigate for
 * `GET`, auto-submit a hidden form for `POST` (JazzCash hosted checkout), with a manual fallback.
 */
export function BuyPanel({
  role,
  products,
  passes,
  selectedId,
  method,
  onProduct,
  onMethod,
  payRef,
  className,
}: {
  role: BillingRole;
  products: Product[];
  passes: Pass[];
  selectedId: string | null;
  method: PaymentMethod;
  onProduct: (id: string) => void;
  onMethod: (method: PaymentMethod) => void;
  payRef: RefObject<HTMLButtonElement | null>;
  className?: string;
}) {
  const me = useMe();
  const { t: all, lang } = usePrefs();
  const t = all.billing;
  const checkout = useCheckout();
  const { reset } = checkout;
  const [redirect, setRedirect] = useState<Redirect | null>(null);
  const [badUrl, setBadUrl] = useState(false);
  const formRef = useRef<HTMLFormElement>(null);

  const selected = products.find((p) => p.id === selectedId) ?? products[0];
  const best = bestValueId(products);
  const methodName = t.methods[method] ?? method;
  const unverified =
    (role === "brand" && !me.user.email_verified_at) || hasCode(checkout.error, "email_unverified");

  // JazzCash's hosted page is a form POST: submit it as soon as it is on the page.
  useEffect(() => {
    if (redirect?.action.method === "POST") formRef.current?.submit();
  }, [redirect]);

  // Back from the provider's page: the browser may restore this page from its cache, mid-redirect.
  useEffect(() => {
    const onShow = (e: PageTransitionEvent) => {
      if (!e.persisted) return;
      setRedirect(null);
      reset();
    };
    window.addEventListener("pageshow", onShow);
    return () => window.removeEventListener("pageshow", onShow);
  }, [reset]);

  function choose(next: () => void) {
    next();
    setBadUrl(false);
    if (checkout.isError) reset();
  }

  function pay() {
    if (!selected || unverified) return;
    setBadUrl(false);
    checkout.mutate(
      { product: selected.id, method },
      {
        onSuccess: ({ action }) => {
          const url = safeCheckoutUrl(action.url);
          if (!url) {
            setBadUrl(true);
            return;
          }
          setRedirect({ url, action, method });
          if (action.method === "GET") window.location.assign(url);
        },
      },
    );
  }

  if (!selected) return null;
  const single = products.length === 1;

  return (
    <section
      aria-labelledby="buy-title"
      // The price shows at the choice, in the total and on the pay button on purpose: a payment confirms its amount.
      data-impeccable-ignore="repeated-container-text"
      className={cn("box @container scroll-mt-24 rounded-3xl p-5 md:p-6", className)}
    >
      <h2 id="buy-title" className="font-display text-lg font-bold tracking-tight">
        {role === "brand" ? t.buyTitleBrand : t.buyTitleCreator}
      </h2>

      <fieldset className="mt-4" disabled={redirect !== null}>
        <legend className={single ? "sr-only" : "mb-2 text-sm font-semibold"}>{t.productLegend}</legend>
        {/* Wide panels put three products side by side; fewer stay a list. */}
        <div className={cn("grid grid-cols-1 gap-3", products.length >= 3 && "@5xl:grid-cols-3")}>
          {products.map((p) => (
            <label key={p.id} className={cn(productOption, "items-start gap-3.5 p-4")}>
              <input
                type="radio"
                name="billing-product"
                value={p.id}
                checked={p.id === selected.id}
                onChange={() => choose(() => onProduct(p.id))}
                className="sr-only"
              />
              {/* One product (creators): nothing to choose between, so no dot. */}
              {!single && <RadioDot />}
              <ProductDetails product={p} best={p.id === best} role={role} />
            </label>
          ))}
        </div>
      </fieldset>

      <ExtendNote product={selected} passes={passes} />

      <fieldset className="mt-6" disabled={redirect !== null}>
        <legend className="mb-2 text-sm font-semibold">{t.methodLegend}</legend>
        <div className="grid grid-cols-3 gap-2.5 @md:gap-3">
          {METHODS.map(({ id, icon: Icon }) => (
            <label
              key={id}
              className={cn(
                methodOption,
                "min-h-[4.5rem] flex-col items-center justify-center gap-1.5 px-2 py-3 text-center",
                "@lg:flex-row @lg:justify-start @lg:gap-3 @lg:px-4 @lg:text-left",
              )}
            >
              <input
                type="radio"
                name="billing-method"
                value={id}
                checked={method === id}
                onChange={() => choose(() => onMethod(id))}
                className="sr-only"
              />
              <Icon className="size-5 shrink-0" aria-hidden />
              <span className="min-w-0">
                <span className="block text-sm font-semibold leading-tight">{t.methods[id]}</span>
                <span className={cn("mt-0.5 hidden text-xs @md:block", optionSub)}>{t.methodHints[id]}</span>
              </span>
            </label>
          ))}
        </div>
      </fieldset>

      <div className="mt-6 border-t-2 border-dashed border-line pt-5">
        <div className="flex items-baseline justify-between gap-4">
          <span className="text-sm font-semibold text-muted">{t.total}</span>
          <span className="text-right">
            <span className="block text-sm font-semibold">{productLabel(selected, lang)}</span>
            <span className="font-mono text-2xl font-semibold tabular-nums">{formatPkr(selected.price_paisa)}</span>
          </span>
        </div>

        {unverified ? (
          <UnverifiedNote email={me.user.email ?? ""} />
        ) : redirect ? (
          <RedirectState redirect={redirect} formId="checkout-form" />
        ) : (
          <>
            <button
              ref={payRef}
              type="button"
              onClick={pay}
              disabled={checkout.isPending}
              aria-describedby="pay-note"
              className={buttonClasses("volt", "md", "mt-5 w-full @xl:w-auto")}
            >
              {checkout.isPending ? (
                <>
                  <Loader2 className="size-4 motion-safe:animate-spin" aria-hidden /> {t.starting}
                </>
              ) : (
                <>
                  {fmtNode(t.pay, { price: mono(formatPkr(selected.price_paisa)) })}
                  <ArrowRight className="size-4" strokeWidth={2.5} aria-hidden />
                </>
              )}
            </button>
            <p id="pay-note" className="mt-3 max-w-[60ch] text-sm leading-relaxed text-muted">
              {fmt(t.payNote, { method: methodName })}
            </p>
          </>
        )}

        <CheckoutError
          error={checkout.error}
          badUrl={badUrl}
          method={method}
          onUseJazzCash={() => choose(() => onMethod("jazzcash"))}
        />
      </div>

      {redirect?.action.method === "POST" && (
        <form ref={formRef} id="checkout-form" method="POST" action={redirect.url} className="hidden">
          {(redirect.action.fields ?? []).map((f) => (
            <input key={f.name} type="hidden" name={f.name} value={f.value} />
          ))}
        </form>
      )}
    </section>
  );
}

function RadioDot() {
  return (
    <span
      aria-hidden
      className="mt-0.5 grid size-5 shrink-0 place-items-center rounded-full border-2 border-current text-muted group-has-[:checked]:text-ink"
    >
      <span className="size-2.5 scale-0 rounded-full bg-current transition-transform duration-150 group-has-[:checked]:scale-100" />
    </span>
  );
}

function ProductDetails({ product, best, role }: { product: Product; best: boolean; role: BillingRole }) {
  const { t: all, lang } = usePrefs();
  const t = all.billing;
  const each = perSparkPaisa(product);
  const perks = product.kind === "pass" ? (role === "brand" ? t.brandPassPerks : t.creatorPassPerks) : [];

  return (
    <span className="min-w-0 flex-1">
      <span className="flex flex-wrap items-baseline justify-between gap-x-4 gap-y-1">
        <span className="inline-flex flex-wrap items-center gap-2">
          <span className="font-display text-base font-bold tracking-tight">{productLabel(product, lang)}</span>
          {best && (
            <span className="rounded-full border-2 border-current px-2 py-px text-xs font-bold">{t.bestValue}</span>
          )}
        </span>
        <span className="font-mono text-base font-semibold tabular-nums">{formatPkr(product.price_paisa)}</span>
      </span>
      {product.kind === "sparks" ? (
        <span className={cn("mt-1 block text-sm", optionSub)}>
          {fmtNode(t.offers, { n: mono(product.sparks) })}
          {each !== null && <> · {fmtNode(t.perSpark, { price: mono(formatPkr(each)) })}</>}
        </span>
      ) : (
        <span className="mt-2 block">
          {product.days && (
            <span className={cn("block text-sm", optionSub)}>{fmtNode(t.days, { n: mono(product.days) })}</span>
          )}
          <span className="mt-1.5 flex flex-col gap-1 text-sm">
            {perks.map((perk) => (
              <span key={perk} className="inline-flex items-start gap-1.5">
                <CircleCheck className="mt-0.5 size-4 shrink-0" aria-hidden />
                <span>{fmt(perk, { sparks: product.sparks })}</span>
              </span>
            ))}
          </span>
        </span>
      )}
    </span>
  );
}

/** Buying a pass while one is active extends it (SPEC §6): say so, with both dates. */
function ExtendNote({ product, passes }: { product: Product; passes: Pass[] }) {
  const t = usePrefs().t.billing;
  const kind = passKindOf(product);
  const pass = kind ? activePass(passes, kind) : undefined;
  if (!kind || !pass || !product.days) return null;
  return (
    <p className="mt-3 rounded-2xl bg-surface-2 px-4 py-3 text-sm leading-relaxed">
      {fmtNode(t.extendNote, {
        name: t.passNames[kind] ?? kind,
        date: <strong className="font-semibold">{formatKarachiDate(pass.ends_at)}</strong>,
        days: mono(product.days),
        newDate: <strong className="font-semibold">{formatKarachiDate(extendedEnd(pass.ends_at, product.days))}</strong>,
      })}
    </p>
  );
}

function RedirectState({ redirect, formId }: { redirect: Redirect; formId: string }) {
  const t = usePrefs().t.billing;
  const name = t.methods[redirect.method] ?? redirect.method;
  return (
    <div role="status" className="mt-5 rounded-2xl border-2 border-line bg-surface-2 p-4">
      <p className="flex items-center gap-2 font-semibold">
        <Loader2 className="size-4 shrink-0 text-accent-text motion-safe:animate-spin" aria-hidden />
        {fmt(t.redirecting, { method: name })}
      </p>
      <p className="mt-1 text-sm leading-relaxed text-muted">{t.redirectBody}</p>
      {redirect.action.method === "POST" ? (
        <button type="submit" form={formId} className={buttonClasses("outline", "sm", "mt-4")}>
          {fmt(t.continue, { method: name })} <ArrowRight className="size-4" aria-hidden />
        </button>
      ) : (
        <a href={redirect.url} className={buttonClasses("outline", "sm", "mt-4")}>
          {fmt(t.continue, { method: name })} <ArrowRight className="size-4" aria-hidden />
        </a>
      )}
    </div>
  );
}

/** Brands verify their email before buying (SPEC §1): say it here, with a way to get the link again. */
function UnverifiedNote({ email }: { email: string }) {
  const all = usePrefs().t;
  const t = all.billing;
  const resend = useResendVerification();
  return (
    <Alert
      tone="info"
      title={t.unverifiedTitle}
      className="mt-5"
      action={
        <span aria-live="polite" className="flex flex-wrap items-center gap-3">
          {resend.isSuccess ? (
            <span className="font-semibold">{all.shell.unverifiedSent}</span>
          ) : (
            <button
              type="button"
              onClick={() => resend.mutate()}
              disabled={resend.isPending}
              className={buttonClasses("outline", "sm")}
            >
              <Mail className="size-4" aria-hidden />
              {resend.isPending ? all.shell.unverifiedSending : all.shell.unverifiedResend}
            </button>
          )}
          {resend.isError && <span className="font-semibold">{problemMessage(resend.error, all)}</span>}
        </span>
      }
    >
      {email ? fmt(t.unverifiedBody, { email }) : t.unverifiedBodyNoEmail}
    </Alert>
  );
}

function CheckoutError({
  error,
  badUrl,
  method,
  onUseJazzCash,
}: {
  error: Error | null;
  badUrl: boolean;
  method: PaymentMethod;
  onUseJazzCash: () => void;
}) {
  const all = usePrefs().t;
  const t = all.billing;
  if (badUrl) return <Alert className="mt-4">{all.errors.generic}</Alert>;
  if (!error || hasCode(error, "email_unverified")) return null;

  // 503 `provider_unavailable`: Easypaisa and card wait for merchant docs (SPEC §7). Stay on the page.
  if (hasCode(error, "provider_unavailable")) {
    return (
      <Alert
        className="mt-4"
        action={
          method !== "jazzcash" && (
            <button
              type="button"
              onClick={onUseJazzCash}
              className="h-10 rounded-full border-2 border-ink bg-ink px-4 text-sm font-semibold text-cream transition-transform duration-150 hover:-translate-y-0.5"
            >
              {t.useJazzCash}
            </button>
          )
        }
      >
        {fmt(t.providerUnavailable, { method: t.methods[method] ?? method })}
      </Alert>
    );
  }
  if (hasCode(error, "rate_limited") && error instanceof ApiError && error.retryAfter) {
    return (
      <Alert className="mt-4">{fmt(t.rateLimited, { n: Math.max(1, Math.ceil(error.retryAfter / 60)) })}</Alert>
    );
  }
  return <Alert className="mt-4">{problemMessage(error, all)}</Alert>;
}
