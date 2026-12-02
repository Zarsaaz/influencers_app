"use client";

import { BadgeCheck, Zap } from "lucide-react";
import { Panel } from "@/components/app/page-parts";
import { usePrefs } from "@/components/providers";
import { buttonClasses } from "@/components/ui/button";
import { RollingNumber } from "@/components/ui/motion";
import { fmt } from "@/i18n/format";
import { fmtNode } from "@/i18n/format-node";
import type { Pass, PassKind } from "@/lib/api/types";
import { cn } from "@/lib/cn";
import { formatKarachiDate } from "@/lib/numbers";
import { useNow } from "@/lib/use-now";
import { activePass, daysLeft } from "./api";
import { SoonChip } from "./purchases";

const formatSparks = (n: number) => Math.round(n).toLocaleString("en-PK");

/** The brand's Sparks balance. It rolls to the new number after a purchase. */
export function SparksBox({ sparks, className }: { sparks: number; className?: string }) {
  const t = usePrefs().t.billing;
  return (
    <section
      aria-labelledby="sparks-title"
      className={cn(
        "rounded-3xl border-2 border-ink bg-volt p-5 text-ink md:p-6 shadow-[4px_4px_0_0_var(--pop-shadow)]",
        className,
      )}
    >
      {/* Heading and balance share a row, so the box stays short on phones (it sits above Buy). */}
      <div className="flex items-end justify-between gap-4">
        <h2 id="sparks-title" className="flex items-center gap-2 font-display text-lg font-bold tracking-tight">
          <Zap className="size-5 fill-ink" aria-hidden /> {t.sparksTitle}
        </h2>
        {/* The rolling digits are visual only; screen readers hear the final balance once. */}
        <p className="font-mono text-4xl font-semibold leading-none tracking-tight md:text-5xl">
          <span aria-hidden>
            <RollingNumber value={sparks} format={formatSparks} />
          </span>
          <span className="sr-only" aria-live="polite">
            {formatSparks(sparks)}
          </span>
        </p>
      </div>
      <p className="mt-4 text-sm leading-relaxed">{t.sparksBody}</p>
    </section>
  );
}

/** The role's pass: active with its end date and days left, or what it unlocks and a way to pick it. */
export function PassPanel({
  kind,
  passes,
  purchasesEnabled = true,
  onChoose,
  className,
}: {
  kind: PassKind;
  passes: Pass[];
  /** While purchases are closed, the buy and extend buttons give way to "opens soon". */
  purchasesEnabled?: boolean;
  onChoose: () => void;
  className?: string;
}) {
  const t = usePrefs().t.billing;
  // Days left depend on the clock: only after mount, so server and client HTML agree.
  const now = useNow();
  const pass = activePass(passes, kind);
  const name = t.passNames[kind] ?? kind;

  return (
    <Panel className={className}>
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 className="flex items-center gap-2 font-display text-lg font-bold tracking-tight">
          <BadgeCheck className="size-5 text-accent-text" aria-hidden /> {name}
        </h2>
        {pass && (
          <span className="inline-flex h-7 items-center rounded-full border-2 border-ink bg-volt px-2.5 text-xs font-bold text-ink">
            {t.active}
          </span>
        )}
      </div>
      {pass ? (
        <>
          <p className="mt-3 text-sm leading-relaxed">
            {fmtNode(t.until, { date: <strong className="font-semibold">{formatKarachiDate(pass.ends_at)}</strong> })}
            {now !== null && (
              <span className="text-muted">
                {" · "}
                {daysLeft(pass.ends_at, now) === 1
                  ? t.dayLeft
                  : fmtNode(t.daysLeft, { n: <span className="font-mono">{daysLeft(pass.ends_at, now)}</span> })}
              </span>
            )}
          </p>
          {purchasesEnabled && (
            <button type="button" onClick={onChoose} className={buttonClasses("outline", "sm", "mt-5")}>
              {fmt(t.extendPass, { name })}
            </button>
          )}
        </>
      ) : (
        <>
          <p className="mt-3 text-sm font-semibold">{t.noPass}</p>
          <p className="mt-1 text-sm leading-relaxed text-muted">{t.noPassBody[kind]}</p>
          {purchasesEnabled ? (
            <button type="button" onClick={onChoose} className={buttonClasses("outline", "sm", "mt-5")}>
              {fmt(t.choosePass, { name })}
            </button>
          ) : (
            <SoonChip label={t.soon.chip} className="mt-5 text-muted" />
          )}
        </>
      )}
    </Panel>
  );
}
