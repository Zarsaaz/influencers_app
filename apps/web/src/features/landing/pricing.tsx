"use client";

import { Check, Zap } from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import Link from "next/link";
import { useRef, useState } from "react";
import { useCopy } from "@/components/providers";
import { buttonClasses } from "@/components/ui/button";
import { rovingKeyDown } from "@/components/ui/roving-keys";
import { RollingNumber } from "@/components/ui/motion";
import { Sticker } from "@/components/ui/sticker";
import { cn } from "@/lib/cn";
import { SectionHeading } from "./section-heading";

type Role = "brand" | "creator";
const ROLES: readonly Role[] = ["brand", "creator"];

export function Pricing() {
  const t = useCopy().pricing;
  const [audience, setAudience] = useState<Role>("brand");
  const plans = audience === "brand" ? t.brandPlans : t.creatorPlans;
  const tabs = useRef<Partial<Record<Role, HTMLButtonElement | null>>>({});

  return (
    <section id="sparks" aria-labelledby="sparks-title" className="relative scroll-mt-28 py-20 md:py-28">
      <div className="mx-auto max-w-7xl px-4 md:px-8">
        <div className="flex flex-col gap-8 md:flex-row md:items-end md:justify-between">
          <SectionHeading id="sparks-title" title={t.title} sub={t.sub} />
          <div
            role="tablist"
            aria-label={t.kicker}
            onKeyDown={(e) => {
              const next = rovingKeyDown(e, ROLES, audience, setAudience);
              if (next) tabs.current[next]?.focus();
            }}
            className="flex shrink-0 rounded-full border-2 border-line bg-surface p-1.5"
          >
            {ROLES.map((id) => (
              <button
                key={id}
                ref={(el) => {
                  tabs.current[id] = el;
                }}
                id={`price-tab-${id}`}
                role="tab"
                type="button"
                aria-selected={audience === id}
                aria-controls="price-plans"
                tabIndex={audience === id ? 0 : -1}
                onClick={() => setAudience(id)}
                // Ink text sits on the pink pill (a child layer the detector can't see), not on the surface.
                data-impeccable-ignore="low-contrast"
                className={cn(
                  "relative z-10 h-11 rounded-full px-6 font-display font-bold transition-colors",
                  audience === id ? "text-ink" : "text-muted hover:text-fg",
                )}
              >
                {audience === id && (
                  <motion.span
                    layoutId="price-pill"
                    className="absolute inset-0 -z-10 rounded-full border-2 border-ink bg-pink"
                    transition={{ type: "spring", stiffness: 400, damping: 32 }}
                  />
                )}
                {id === "brand" ? t.brand : t.creator}
              </button>
            ))}
          </div>
        </div>

        <motion.div
          layout
          id="price-plans"
          role="tabpanel"
          aria-labelledby={`price-tab-${audience}`}
          className="mt-14 grid gap-5 md:grid-cols-2 lg:grid-cols-3"
        >
          <AnimatePresence mode="popLayout" initial={false}>
            {plans.map((p, i) => {
              const hot = Boolean(p.highlight);
              return (
                <motion.article
                  key={`${audience}-${p.name}`}
                  layout
                  initial={{ opacity: 0, y: 16 }}
                  animate={{ opacity: 1, y: 0 }}
                  exit={{ opacity: 0, transition: { duration: 0.12 } }}
                  transition={{ duration: 0.35, ease: [0.16, 1, 0.3, 1], delay: i * 0.05 }}
                  whileHover={{ y: -6 }}
                  className={cn(
                    "relative flex flex-col rounded-[30px] border-2 p-7 md:p-8",
                    hot
                      ? "border-ink bg-volt text-ink shadow-[8px_8px_0_0_var(--pink)] light:shadow-[8px_8px_0_0_var(--ink)]"
                      : "box",
                  )}
                >
                  {p.highlight && (
                    <div className="absolute -top-4 right-6">
                      <Sticker color="pink" rotate={6}>
                        {p.highlight}
                      </Sticker>
                    </div>
                  )}
                  <h3 className="font-display text-2xl font-extrabold tracking-tight">{p.name}</h3>
                  {p.sparks !== undefined && (
                    <p className={cn("mt-1 inline-flex items-center gap-1 font-mono text-sm font-semibold", hot ? "text-ink" : "text-accent-text")}>
                      <Zap className={cn("size-4", hot ? "fill-ink" : "fill-current")} /> {p.sparks} Sparks
                    </p>
                  )}
                  <p className="mt-6 flex items-baseline gap-2">
                    <span className="font-mono text-lg font-semibold">PKR</span>
                    <RollingNumber
                      value={p.price}
                      className="font-display text-6xl font-extrabold tracking-[-0.04em] md:text-7xl"
                    />
                  </p>
                  <p className={cn("text-sm", hot ? "text-ink/80" : "text-muted")}>
                    {p.unit} · ≈ ${(p.price / 280).toFixed(p.price ? 1 : 0)}
                  </p>
                  <ul className="mt-7 space-y-3">
                    {p.features.map((f) => (
                      <li key={f} className="flex items-start gap-2.5 text-[15px]">
                        <span
                          className={cn(
                            "mt-0.5 grid size-5 shrink-0 place-items-center rounded-full border-2 border-ink",
                            hot ? "bg-ink text-volt" : "bg-volt text-ink",
                          )}
                        >
                          <Check className="size-3" strokeWidth={4} />
                        </span>
                        {f}
                      </li>
                    ))}
                  </ul>
                  <Link
                    href={`/signup?role=${audience}`}
                    className={buttonClasses(hot ? "pink" : "outline", "md", "mt-9 w-full")}
                  >
                    {t.cta}
                  </Link>
                </motion.article>
              );
            })}
          </AnimatePresence>
        </motion.div>
        <p className="mt-8 text-sm text-muted">{t.note} 1 USD ≈ 280 PKR.</p>
      </div>
    </section>
  );
}
