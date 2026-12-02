"use client";

import { ArrowRight, CircleCheck, Rocket } from "lucide-react";
import { usePrefs } from "@/components/providers";
import { buttonClasses } from "@/components/ui/button";
import { CREATOR_PASS_HREF } from "@/features/billing/links";
import { PurchaseLink } from "@/features/billing/purchases";
import { fmtNode } from "@/i18n/format-node";
import type { ApplicationQuota, Me, Options, Pass, Product } from "@/lib/api/types";
import { cn } from "@/lib/cn";
import { formatPkr } from "@/lib/money";
import { formatDay } from "@/lib/numbers";

/** The creator's active Creator Pass, if any (`Me.passes` lists only passes active right now). */
export function activeCreatorPass(me: Me): Pass | undefined {
  return me.passes.find((p) => p.kind === "creator_pass");
}

export function creatorPassProduct(options: Options | null | undefined): Product | undefined {
  return options?.products.find((p) => p.id === "creator_pass");
}

/** No application left this month. */
export function quotaUsed(quota: ApplicationQuota | undefined): boolean {
  return Boolean(quota && quota.used >= quota.limit);
}

const ctaClass =
  "tap-target relative inline-flex h-10 shrink-0 items-center justify-center gap-2 rounded-full border-2 border-ink bg-ink px-4 font-display text-sm font-bold tracking-tight text-cream transition-transform duration-150 hover:-translate-y-0.5";

/** "Rs 299 for 30 days" (only the amount in mono), or null until `/options` loads. */
function usePrice(product: Product | undefined) {
  const t = usePrefs().t.creatorPass;
  if (!product) return null;
  return fmtNode(product.days ? t.price : "{price}", {
    price: <span className="font-mono">{formatPkr(product.price_paisa)}</span>,
    days: product.days ?? "",
  });
}

/**
 * Creator Pass upsell (SPEC §6: 30 applications a month instead of 5, plus a search boost), price
 * from `/options`. `strip` sits in the quota bar on the free plan; `exceeded` replaces the apply
 * form once this month's applications are used; `card` is the dashboard entry.
 */
export function CreatorPassUpsell({
  product,
  variant,
  quota,
  near = false,
  full = false,
  className,
}: {
  product: Product | undefined;
  variant: "strip" | "exceeded" | "card";
  quota?: ApplicationQuota;
  /** One application (or none) left: say so. */
  near?: boolean;
  /** None left this month. */
  full?: boolean;
  className?: string;
}) {
  const { t: all } = usePrefs();
  const t = all.creatorPass;
  const price = usePrice(product);
  const perks = all.billing.creatorPassPerks;

  if (variant === "strip") {
    return (
      <section
        aria-label={t.title}
        className={cn("@container rounded-2xl border-2 border-ink bg-volt px-4 py-3.5 text-ink", className)}
      >
        <div className="flex flex-col gap-3 @lg:flex-row @lg:items-center @lg:justify-between @lg:gap-5">
          <div className="min-w-0">
            <p className="inline-flex items-center gap-2 font-display font-bold leading-tight tracking-tight">
              <Rocket className="size-4 shrink-0" aria-hidden /> {full ? t.stripFull : near ? t.stripNear : t.stripTitle}
            </p>
            {price && <p className="mt-0.5 text-sm font-semibold">{price}</p>}
          </div>
          <PurchaseLink href={CREATOR_PASS_HREF} className={ctaClass}>
            {t.cta} <ArrowRight className="size-4" strokeWidth={2.5} aria-hidden />
          </PurchaseLink>
        </div>
      </section>
    );
  }

  if (variant === "exceeded") {
    const date = quota ? <span className="font-mono">{formatDay(quota.resets_on, true)}</span> : "";
    return (
      <section
        role="alert"
        className={cn(
          "rounded-3xl border-2 border-ink bg-volt p-5 text-ink shadow-[4px_4px_0_0_var(--pop-shadow)]",
          className,
        )}
      >
        <h2 className="font-display text-xl font-bold leading-tight tracking-tight">
          {fmtNode(t.exceededTitle, { limit: <span className="font-mono">{quota?.limit ?? 5}</span> })}
        </h2>
        <p className="mt-2 text-sm leading-relaxed">{fmtNode(t.exceededBody, { date })}</p>
        <ul className="mt-4 space-y-1.5 text-sm">
          {perks.map((perk) => (
            <li key={perk} className="flex gap-2">
              <CircleCheck className="mt-0.5 size-4 shrink-0" aria-hidden />
              <span>{perk}</span>
            </li>
          ))}
        </ul>
        {price && <p className="mt-4 text-sm font-semibold">{price}</p>}
        <PurchaseLink
          href={CREATOR_PASS_HREF}
          className={cn(ctaClass, "mt-3 h-11 w-full text-base")}
          soonClassName="mt-3 w-full justify-center"
        >
          {t.cta} <ArrowRight className="size-4" strokeWidth={2.5} aria-hidden />
        </PurchaseLink>
      </section>
    );
  }

  return (
    <section aria-labelledby="creator-pass-card" className={cn("box @container rounded-3xl p-5 md:p-6", className)}>
      <div className="flex items-start justify-between gap-3">
        <h2 id="creator-pass-card" className="font-display text-lg font-bold tracking-tight">
          {t.cardTitle}
        </h2>
        <span className="grid size-9 shrink-0 place-items-center rounded-full border-2 border-ink bg-volt text-ink" aria-hidden>
          <Rocket className="size-4" />
        </span>
      </div>
      <p className="mt-1 text-sm leading-relaxed text-muted">{t.cardBody}</p>
      <ul className="mt-4 space-y-1.5 text-sm">
        {perks.map((perk) => (
          <li key={perk} className="flex gap-2">
            <CircleCheck className="mt-0.5 size-4 shrink-0 text-accent-text" aria-hidden />
            <span>{perk}</span>
          </li>
        ))}
      </ul>
      <div className="mt-5 flex flex-wrap items-center justify-between gap-3">
        {price ? <p className="text-sm font-semibold">{price}</p> : <span />}
        <PurchaseLink href={CREATOR_PASS_HREF} className={buttonClasses("volt", "sm")} soonClassName="text-muted">
          {t.cta} <ArrowRight className="size-4" strokeWidth={2.5} aria-hidden />
        </PurchaseLink>
      </div>
    </section>
  );
}
