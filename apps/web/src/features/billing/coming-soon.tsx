"use client";

import { Clock } from "lucide-react";
import { usePrefs } from "@/components/providers";
import { fmtNode } from "@/i18n/format-node";
import type { Product } from "@/lib/api/types";
import { cn } from "@/lib/cn";
import { formatPkr } from "@/lib/money";
import { site } from "@/lib/site";
import type { BillingRole } from "./api";
import { productLabel } from "./labels";

/**
 * Takes the buy panel's place while purchases are closed (`PAYMENT_PROVIDER=off`): says so plainly,
 * still lists what will be on sale and at what price, and (brands) where to ask for Sparks meanwhile.
 * Balance, pass and history stay on the page around it.
 */
export function ComingSoonPanel({ role, products, className }: { role: BillingRole; products: Product[]; className?: string }) {
  const { t: all, lang } = usePrefs();
  const t = all.billing.soon;
  const email = (
    <a
      href={`mailto:${site.supportEmail}`}
      className="font-semibold text-fg underline decoration-2 underline-offset-4 hover:text-accent-text"
    >
      {site.supportEmail}
    </a>
  );

  return (
    <section aria-labelledby="soon-title" className={cn("box rounded-3xl p-5 md:p-6", className)}>
      <div className="flex items-center gap-4">
        <span className="grid size-12 shrink-0 place-items-center rounded-full border-2 border-ink bg-chai text-ink" aria-hidden>
          <Clock className="size-6" />
        </span>
        <h2 id="soon-title" className="font-display text-xl font-extrabold leading-tight tracking-[-0.03em] md:text-2xl">
          {t.title}
        </h2>
      </div>
      <p className="mt-4 max-w-[60ch] leading-relaxed text-muted">{role === "brand" ? t.bodyBrand : t.bodyCreator}</p>

      {products.length > 0 && (
        <ul className="mt-6 divide-y-2 divide-line border-y-2 border-line">
          {products.map((p) => (
            <li key={p.id} className="flex items-baseline justify-between gap-4 py-3 text-sm">
              <span className="font-semibold">{productLabel(p, lang)}</span>
              <span className="font-mono tabular-nums text-muted">{formatPkr(p.price_paisa)}</span>
            </li>
          ))}
        </ul>
      )}

      {role === "brand" && <p className="mt-5 text-sm leading-relaxed">{fmtNode(t.help, { email })}</p>}
    </section>
  );
}
