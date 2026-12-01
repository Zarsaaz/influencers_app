"use client";

import { BadgeCheck, Check, CreditCard, Smartphone, Wallet, Zap } from "lucide-react";
import { AnimatePresence, motion, useInView } from "motion/react";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { useCopy } from "@/components/providers";
import { Box } from "@/components/ui/box";
import { CountUp } from "@/components/ui/motion";
import { Sticker } from "@/components/ui/sticker";
import { cn } from "@/lib/cn";
import { SectionHeading } from "./section-heading";

/** "Trust, built in": solid bento of the platform's trust mechanics. */
export function TrustGrid() {
  const t = useCopy().bento;
  return (
    <section id="trust" aria-labelledby="trust-title" className="mx-auto max-w-7xl scroll-mt-28 px-4 py-20 md:px-8 md:py-28">
      <SectionHeading id="trust-title" title={t.title} sub={t.sub} />

      <div className="mt-14 grid grid-flow-row-dense grid-cols-2 gap-4 md:grid-flow-row md:grid-cols-6 md:gap-5">
        <Box interactive accent="var(--volt)" className="col-span-2 p-7 md:col-span-3 md:row-span-2 md:p-9">
          <RealnessMeter score={92} />
          <h3 className="mt-8 font-display text-3xl font-extrabold tracking-tight md:text-4xl">{t.realTitle}</h3>
          <p className="mt-3 max-w-md text-muted">{t.realBody}</p>
          <ul className="mt-6 space-y-3">
            {t.realFactors.map((f, i) => (
              <FactorBar key={f} label={f} value={[88, 95, 91][i] ?? 90} />
            ))}
          </ul>
          <p className="mt-6 text-sm text-muted">{t.realNote}</p>
        </Box>

        <Box interactive accent="var(--pink)" className="col-span-2 p-7 md:col-span-3">
          <PaidOnlyDemo title={t.paidTitle} body={t.paidBody} offers={t.paidOffers} />
        </Box>

        <Box interactive accent="var(--lilac)" className="col-span-2 p-7 md:col-span-2">
          <ReplyClock badge={t.replyBadge} />
          <h3 className="mt-5 font-display text-2xl font-extrabold tracking-tight">{t.replyTitle}</h3>
          <p className="mt-2 text-sm text-muted">{t.replyBody}</p>
        </Box>

        <StatBlock value="0" label={t.stat1} className="bg-volt" />

        <Box interactive accent="var(--chai)" className="col-span-2 p-7 md:col-span-2">
          <PaysOnTime months={t.paysMonths} />
          <h3 className="mt-5 font-display text-2xl font-extrabold tracking-tight">{t.paysTitle}</h3>
          <p className="mt-2 text-sm text-muted">{t.paysBody}</p>
        </Box>

        <Box interactive accent="var(--volt)" className="col-span-2 p-7 md:col-span-2">
          <div className="flex flex-wrap gap-2.5">
            <PayChip icon={<Smartphone />} label="JazzCash" className="bg-chai" />
            <PayChip icon={<Wallet />} label="Easypaisa" className="bg-volt" />
            <PayChip icon={<CreditCard />} label={t.payCard} className="bg-lilac" />
          </div>
          <h3 className="mt-6 font-display text-2xl font-extrabold tracking-tight">{t.payTitle}</h3>
          <p className="mt-2 text-sm text-muted">{t.payBody}</p>
        </Box>

        <StatBlock value="499" label={t.stat2} className="bg-pink" />
        <StatBlock value="72" label={t.stat3} className="col-span-2 bg-lilac md:col-span-1" />
      </div>
    </section>
  );
}

function StatBlock({ value, label, className }: { value: string; label: string; className?: string }) {
  return (
    <div
      className={cn(
        "flex min-h-36 flex-col justify-between gap-4 rounded-[28px] border-2 border-ink p-5 text-ink shadow-[5px_5px_0_0_var(--pop-shadow)] md:col-span-1 md:min-h-40 md:p-6",
        className,
      )}
    >
      <span className="font-display text-5xl font-extrabold tracking-[-0.04em] tabular-nums md:text-[56px]">{value}</span>
      <span className="text-sm font-bold leading-tight">{label}</span>
    </div>
  );
}

function RealnessMeter({ score }: { score: number }) {
  const r = 56;
  const c = 2 * Math.PI * r;
  return (
    <div className="flex items-center gap-6">
      <svg viewBox="0 0 140 140" className="size-32 -rotate-90 md:size-36" aria-hidden>
        <circle cx="70" cy="70" r={r} fill="none" stroke="var(--surface-2)" strokeWidth="14" />
        <circle
          cx="70"
          cy="70"
          r={r}
          fill="none"
          stroke="var(--volt)"
          strokeWidth="14"
          strokeLinecap="round"
          strokeDasharray={c}
          strokeDashoffset={c * (1 - score / 100)}
        />
      </svg>
      <div>
        <p className="font-display text-6xl font-extrabold tracking-[-0.04em] md:text-7xl">
          <CountUp value={score} />
          <span className="ml-1 text-2xl tracking-tight text-muted">/100</span>
        </p>
        <Sticker color="volt" icon={<BadgeCheck />} rotate={-3} className="mt-2">
          Real
        </Sticker>
      </div>
    </div>
  );
}

function FactorBar({ label, value }: { label: string; value: number }) {
  return (
    <li>
      <div className="mb-1 flex justify-between text-sm">
        <span className="font-medium">{label}</span>
        <span className="font-mono tabular-nums text-muted">{value}</span>
      </div>
      <div className="h-2 overflow-hidden rounded-full bg-surface-2">
        <div className="h-full rounded-full bg-fg" style={{ width: `${value}%` }} />
      </div>
    </li>
  );
}

function PaidOnlyDemo({
  title,
  body,
  offers,
}: {
  title: string;
  body: string;
  offers: { brand: string; deal: string; paid: boolean }[];
}) {
  const [on, setOn] = useState(false);

  return (
    <div>
      <div className="flex items-start justify-between gap-4">
        <div>
          <h3 className="font-display text-2xl font-extrabold tracking-tight md:text-3xl">{title}</h3>
          <p className="mt-2 max-w-xs text-sm text-muted">{body}</p>
        </div>
        <button
          type="button"
          role="switch"
          aria-checked={on}
          aria-label={title}
          onClick={() => setOn((v) => !v)}
          className={cn(
            "relative flex h-9 w-16 shrink-0 items-center rounded-full border-2 border-ink p-1 transition-colors",
            on ? "justify-end bg-pink" : "justify-start bg-surface-2",
          )}
        >
          <motion.span
            layout
            transition={{ type: "spring", stiffness: 500, damping: 32 }}
            className="block size-6 rounded-full border-2 border-ink bg-cream"
          />
        </button>
      </div>
      <ul className="mt-5 space-y-2">
        <AnimatePresence initial={false}>
          {offers
            .filter((o) => !on || o.paid)
            .map((o) => (
              <motion.li
                key={o.brand}
                layout
                initial={{ opacity: 0, height: 0 }}
                animate={{ opacity: 1, height: "auto" }}
                exit={{ opacity: 0, height: 0 }}
                transition={{ duration: 0.3, ease: [0.16, 1, 0.3, 1] }}
                className="overflow-hidden"
              >
                <div className="flex items-center justify-between rounded-2xl bg-surface-2 px-4 py-3">
                  <span className="font-semibold">{o.brand}</span>
                  <span
                    className={cn(
                      "rounded-full px-2.5 py-0.5 font-mono text-xs font-semibold",
                      o.paid ? "bg-volt text-ink" : "bg-chai text-ink",
                    )}
                  >
                    {o.deal}
                  </span>
                </div>
              </motion.li>
            ))}
        </AnimatePresence>
      </ul>
    </div>
  );
}

function ReplyClock({ badge }: { badge: string }) {
  const ref = useRef<HTMLDivElement>(null);
  const inView = useInView(ref, { amount: 0.5 });
  const [secs, setSecs] = useState(72 * 3600 - 1);

  // A real-time countdown: one tick per second, only while visible
  useEffect(() => {
    if (!inView) return;
    const id = setInterval(() => setSecs((s) => (s <= 0 ? 72 * 3600 - 1 : s - 1)), 1000);
    return () => clearInterval(id);
  }, [inView]);

  const hh = String(Math.floor(secs / 3600)).padStart(2, "0");
  const mm = String(Math.floor((secs % 3600) / 60)).padStart(2, "0");
  const ss = String(secs % 60).padStart(2, "0");

  return (
    <div ref={ref} className="flex flex-wrap items-center justify-between gap-3">
      <p className="font-mono text-4xl font-bold tabular-nums tracking-tight md:text-[40px]" aria-hidden>
        {hh}:{mm}:{ss}
      </p>
      <Sticker color="volt" icon={<Zap className="fill-ink" />} rotate={6}>
        {badge}
      </Sticker>
    </div>
  );
}

function PaysOnTime({ months }: { months: string }) {
  // 1 = paid on time, 0 = late
  const record = [1, 1, 1, 1, 0, 1, 1, 1, 1, 1, 1, 1];
  return (
    <div>
      <div className="flex items-end justify-between gap-3">
        <p className="font-display text-5xl font-extrabold tracking-[-0.04em] tabular-nums">92%</p>
        <span className="mb-1 text-xs font-medium text-muted">{months}</span>
      </div>
      <div className="mt-3 flex h-10 items-end gap-1.5" aria-hidden>
        {record.map((ok, i) => (
          <span
            key={i}
            className={cn("flex-1 rounded-md border-2 border-ink", ok ? "h-full bg-volt" : "h-[35%] bg-chai")}
          />
        ))}
      </div>
      <p className="mt-2 inline-flex items-center gap-1 text-xs text-muted">
        <Check className="size-3.5" aria-hidden /> Glow Lab · demo
      </p>
    </div>
  );
}

function PayChip({ icon, label, className }: { icon: ReactNode; label: string; className?: string }) {
  return (
    <span
      className={cn(
        "inline-flex items-center gap-2 rounded-full border-2 border-ink px-4 py-2 text-sm font-bold text-ink shadow-[3px_3px_0_0_var(--pop-shadow)] [&>svg]:size-4",
        className,
      )}
    >
      {icon}
      {label}
    </span>
  );
}
