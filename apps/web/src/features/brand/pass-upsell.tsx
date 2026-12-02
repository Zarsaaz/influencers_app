"use client";

import { ArrowRight, CircleCheck, LockKeyhole, X } from "lucide-react";
import { usePrefs } from "@/components/providers";
import { buttonClasses } from "@/components/ui/button";
import { PurchaseLink } from "@/features/billing/purchases";
import { fmt } from "@/i18n/format";
import { fmtNode } from "@/i18n/format-node";
import type { Product } from "@/lib/api/types";
import { cn } from "@/lib/cn";
import { formatPkr } from "@/lib/money";
import { BRAND_PASS_HREF } from "./api";

function usePassCopy(product: Product | undefined) {
  const t = usePrefs().t.pass;
  const perks = t.perks.map((p) =>
    p.includes("{sparks}") ? (product?.sparks ? fmt(p, { sparks: product.sparks }) : t.perkSparksFallback) : p,
  );
  // Only the amount is set in mono; the words around it follow the copy's own order.
  const price = product
    ? fmtNode(product.days ? t.price : "{price}", {
        price: <span className="font-mono">{formatPkr(product.price_paisa)}</span>,
        days: product.days ?? "",
      })
    : null;
  return { t, perks, price };
}

const ctaClass =
  "inline-flex h-11 shrink-0 items-center justify-center gap-2 rounded-full border-2 border-ink bg-ink px-5 font-display font-bold tracking-tight text-cream transition-transform duration-150 hover:-translate-y-0.5";

/**
 * Brand Pass upsell (SPEC §6): what it unlocks, its price from `GET /options` and the way to billing.
 * `filters` is the slim strip under the locked advanced filters; `required` replaces the results when
 * the API answered 403 `pass_required` (a shared link with Brand Pass filters, or a pass that ran out).
 */
export function PassUpsell({
  product,
  variant,
  onRemoveFilters,
  title,
  body,
  live = true,
  className,
}: {
  product: Product | undefined;
  variant: "filters" | "required";
  onRemoveFilters?: () => void;
  /** `required` heading and line for other locked features (campaigns); defaults to the filters copy. */
  title?: string;
  body?: string;
  /** `required` announces itself (`role="alert"`) unless it is part of the page from the start. */
  live?: boolean;
  className?: string;
}) {
  const { t, perks, price } = usePassCopy(product);

  if (variant === "filters") {
    return (
      <section
        aria-label={t.title}
        className={cn("@container rounded-2xl border-2 border-ink bg-volt px-4 py-3.5 text-ink", className)}
      >
        <div className="flex flex-col gap-3 @3xl:flex-row @3xl:items-center @3xl:justify-between @3xl:gap-6">
          <div className="min-w-0">
            <p className="flex flex-wrap items-baseline gap-x-3 gap-y-1">
              <span className="inline-flex items-center gap-2 font-display font-bold tracking-tight">
                <LockKeyhole className="size-4 shrink-0" aria-hidden /> {t.unlockTitle}
              </span>
              {price && <span className="text-sm font-semibold">{price}</span>}
            </p>
            <ul className="mt-1.5 flex flex-wrap gap-x-4 gap-y-1 text-sm">
              {perks.map((perk) => (
                <li key={perk} className="inline-flex items-center gap-1.5">
                  <CircleCheck className="size-4 shrink-0" aria-hidden /> {perk}
                </li>
              ))}
            </ul>
          </div>
          <PurchaseLink href={BRAND_PASS_HREF} className={cn(ctaClass, "h-10 text-sm")}>
            {t.cta} <ArrowRight className="size-4" strokeWidth={2.5} aria-hidden />
          </PurchaseLink>
        </div>
      </section>
    );
  }

  return (
    <section
      role={live ? "alert" : undefined}
      aria-label={live ? undefined : (title ?? t.requiredTitle)}
      className={cn(
        "@container rounded-3xl border-2 border-ink bg-volt p-5 text-ink shadow-[4px_4px_0_0_var(--pop-shadow)] md:p-6",
        className,
      )}
    >
      <div className="@2xl:flex @2xl:items-start @2xl:justify-between @2xl:gap-8">
        <div className="min-w-0">
          <h2 className="flex items-center gap-2 font-display text-xl font-bold leading-tight tracking-tight">
            <LockKeyhole className="size-5 shrink-0" aria-hidden /> {title ?? t.requiredTitle}
          </h2>
          <p className="mt-2 max-w-[60ch] text-sm leading-relaxed">{body ?? t.requiredBody}</p>
          <ul className="mt-4 space-y-1.5 text-sm">
            {perks.map((perk) => (
              <li key={perk} className="flex gap-2">
                <CircleCheck className="mt-0.5 size-4 shrink-0" aria-hidden />
                <span>{perk}</span>
              </li>
            ))}
          </ul>
        </div>
        <div className="mt-5 @2xl:mt-0 @2xl:w-64 @2xl:shrink-0">
          {price && (
            <p className="mb-3 text-sm font-semibold">
              {t.title}: {price}
            </p>
          )}
          <PurchaseLink href={BRAND_PASS_HREF} className={cn(ctaClass, "w-full")} soonClassName="w-full justify-center">
            {t.cta} <ArrowRight className="size-4" strokeWidth={2.5} aria-hidden />
          </PurchaseLink>
          {onRemoveFilters && (
            <button
              type="button"
              onClick={onRemoveFilters}
              className={buttonClasses("ghost", "sm", "mt-2 w-full text-ink hover:bg-ink/10")}
            >
              <X className="size-4" aria-hidden /> {t.removeFilters}
            </button>
          )}
        </div>
      </div>
    </section>
  );
}
