"use client";

import { Check, CreditCard, Smartphone, Wallet, Zap } from "lucide-react";
import { AnimatePresence, motion, useInView, useReducedMotion } from "motion/react";
import { useEffect, useRef, useState } from "react";
import { useCopy } from "@/components/providers";
import { CountUp, TiltBox } from "@/components/ui/motion-bits";
import { Sticker } from "@/components/ui/sticker";
import { cn } from "@/lib/cn";
import { SectionHeading } from "./section-heading";

export function Bento() {
  const t = useCopy().bento;
  return (
    <section id="trust" className="mx-auto max-w-7xl scroll-mt-28 px-4 py-24 md:px-8 md:py-32">
      <SectionHeading kicker={t.kicker} title={t.title} sub={t.sub} />

      <div className="mt-14 grid grid-flow-row-dense grid-cols-2 gap-4 md:grid-flow-row md:grid-cols-6 md:gap-5">
        {/* Real-ness: big box */}
        <TiltBox accent="var(--volt)" className="col-span-2 p-7 md:col-span-3 md:row-span-2 md:p-9">
          <RealnessMeter score={92} />
          <h3 className="mt-8 font-display text-3xl font-extrabold tracking-tight md:text-4xl">{t.realTitle}</h3>
          <p className="mt-3 max-w-md text-muted">{t.realBody}</p>
          <ul className="mt-6 space-y-3">
            {t.realFactors.map((f, i) => (
              <FactorBar key={f} label={f} value={[88, 95, 91][i] ?? 90} delay={i * 0.15} />
            ))}
          </ul>
          <p className="mt-6 font-mono text-xs uppercase tracking-widest text-muted">* {t.realNote}</p>
        </TiltBox>

        {/* Paid-only toggle */}
        <TiltBox accent="var(--pink)" className="col-span-2 p-7 md:col-span-3">
          <PaidOnlyDemo title={t.paidTitle} body={t.paidBody} offers={t.paidOffers} />
        </TiltBox>

        {/* 72h clock */}
        <TiltBox accent="var(--lilac)" className="col-span-2 p-7 md:col-span-2">
          <ReplyClock badge={t.replyBadge} />
          <h3 className="mt-5 font-display text-2xl font-extrabold tracking-tight">{t.replyTitle}</h3>
          <p className="mt-2 text-sm text-muted">{t.replyBody}</p>
        </TiltBox>

        {/* Stat: 0 fees */}
        <StatBlock value={0} label={t.stat1} className="bg-volt" />

        {/* Pays on time */}
        <TiltBox accent="var(--chai)" className="col-span-2 p-7 md:col-span-2">
          <PaysOnTime months={t.paysMonths} />
          <h3 className="mt-5 font-display text-2xl font-extrabold tracking-tight">{t.paysTitle}</h3>
          <p className="mt-2 text-sm text-muted">{t.paysBody}</p>
        </TiltBox>

        {/* Payments */}
        <TiltBox accent="var(--volt)" className="col-span-2 p-7 md:col-span-2">
          <div className="flex flex-wrap gap-2.5">
            <PayChip icon={<Smartphone className="size-4" />} label="JazzCash" className="bg-chai" delay={0} />
            <PayChip icon={<Wallet className="size-4" />} label="Easypaisa" className="bg-volt" delay={0.1} />
            <PayChip icon={<CreditCard className="size-4" />} label={t.payCard} className="bg-lilac" delay={0.2} />
          </div>
          <h3 className="mt-6 font-display text-2xl font-extrabold tracking-tight">{t.payTitle}</h3>
          <p className="mt-2 text-sm text-muted">{t.payBody}</p>
        </TiltBox>

        <StatBlock value={499} label={t.stat2} className="bg-pink" />
        <StatBlock value={72} label={t.stat3} className="col-span-2 bg-lilac md:col-span-1" />
      </div>
    </section>
  );
}

function StatBlock({ value, label, className }: { value: number; label: string; className?: string }) {
  return (
    <motion.div
      initial={{ opacity: 0, scale: 0.85, rotate: -3 }}
      whileInView={{ opacity: 1, scale: 1, rotate: 0 }}
      viewport={{ once: true, amount: 0.5 }}
      whileHover={{ rotate: -2, scale: 1.03 }}
      transition={{ type: "spring", stiffness: 220, damping: 15 }}
      className={cn(
        "flex min-h-36 flex-col justify-between gap-4 rounded-[28px] border-2 border-ink p-5 text-ink shadow-[5px_5px_0_0_var(--pop-shadow)] md:col-span-1 md:min-h-40 md:p-6",
        className,
      )}
    >
      <CountUp value={value} className="font-display text-5xl font-extrabold tracking-[-0.05em] md:text-[56px]" />
      <span className="text-sm font-bold leading-tight">{label}</span>
    </motion.div>
  );
}

function RealnessMeter({ score }: { score: number }) {
  const ref = useRef<SVGSVGElement>(null);
  const inView = useInView(ref, { once: true, amount: 0.6 });
  const r = 56;
  const c = 2 * Math.PI * r;
  return (
    <div className="flex items-center gap-6">
      <svg ref={ref} viewBox="0 0 140 140" className="size-32 -rotate-90 md:size-36" aria-hidden>
        <circle cx="70" cy="70" r={r} fill="none" stroke="var(--surface-2)" strokeWidth="14" />
        <motion.circle
          cx="70"
          cy="70"
          r={r}
          fill="none"
          stroke="var(--volt)"
          strokeWidth="14"
          strokeLinecap="round"
          strokeDasharray={c}
          initial={{ strokeDashoffset: c }}
          animate={{ strokeDashoffset: inView ? c * (1 - score / 100) : c }}
          transition={{ duration: 1.6, ease: [0.16, 1, 0.3, 1] }}
        />
      </svg>
      <div>
        <p className="font-display text-6xl font-extrabold tracking-[-0.05em] md:text-7xl">
          <CountUp value={score} />
          <span className="ml-1 text-2xl tracking-tight text-muted">/100</span>
        </p>
        <Sticker color="volt" rotate={-3} className="mt-2">
          ✓ Real
        </Sticker>
      </div>
    </div>
  );
}

function FactorBar({ label, value, delay }: { label: string; value: number; delay: number }) {
  return (
    <li>
      <div className="mb-1 flex justify-between text-sm">
        <span className="font-medium">{label}</span>
        <span className="font-mono text-muted">{value}</span>
      </div>
      <div className="h-2 overflow-hidden rounded-full bg-surface-2">
        <motion.div
          className="h-full rounded-full bg-fg"
          initial={{ width: 0 }}
          whileInView={{ width: `${value}%` }}
          viewport={{ once: true }}
          transition={{ delay: 0.3 + delay, duration: 1, ease: [0.16, 1, 0.3, 1] }}
        />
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
  const ref = useRef<HTMLDivElement>(null);
  const inView = useInView(ref, { amount: 0.5 });
  const reduce = useReducedMotion();
  const [on, setOn] = useState(true);

  // Auto-flip while visible so the box "demos itself"; user can still click
  useEffect(() => {
    if (!inView || reduce) return;
    const id = setInterval(() => setOn((v) => !v), 2600);
    return () => clearInterval(id);
  }, [inView, reduce]);

  return (
    <div ref={ref}>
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
            transition={{ type: "spring", stiffness: 500, damping: 30 }}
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
                initial={{ opacity: 0, height: 0, x: -20 }}
                animate={{ opacity: 1, height: "auto", x: 0 }}
                exit={{ opacity: 0, height: 0, x: 40 }}
                transition={{ type: "spring", stiffness: 300, damping: 28 }}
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
  const reduce = useReducedMotion();
  const [secs, setSecs] = useState(72 * 3600);

  // Fast-forward countdown for demo purposes
  useEffect(() => {
    if (!inView || reduce) return;
    const id = setInterval(() => setSecs((s) => (s <= 0 ? 72 * 3600 : Math.max(0, s - 1337))), 50);
    return () => clearInterval(id);
  }, [inView, reduce]);

  const hh = String(Math.floor(secs / 3600)).padStart(2, "0");
  const mm = String(Math.floor((secs % 3600) / 60)).padStart(2, "0");
  const ss = String(secs % 60).padStart(2, "0");

  return (
    <div ref={ref} className="flex items-center justify-between gap-3">
      <p className="font-mono text-4xl font-bold tabular-nums tracking-tight md:text-[40px]" aria-hidden>
        {hh}:{mm}:{ss}
      </p>
      <AnimatePresence>
        {secs < 6 * 3600 && (
          <motion.span
            initial={{ scale: 0, rotate: -30 }}
            animate={{ scale: 1, rotate: 0 }}
            exit={{ scale: 0 }}
            transition={{ type: "spring", stiffness: 400, damping: 14 }}
          >
            <Sticker color="volt" rotate={6}>
              <Zap className="size-3.5 fill-ink" /> {badge}
            </Sticker>
          </motion.span>
        )}
      </AnimatePresence>
    </div>
  );
}

function PaysOnTime({ months }: { months: string }) {
  // 1 = on time, 0 = late
  const record = [1, 1, 1, 1, 0, 1, 1, 1, 1, 1, 1, 1];
  return (
    <div>
      <div className="flex items-end justify-between">
        <p className="font-display text-5xl font-extrabold tracking-[-0.05em]">
          <CountUp value={92} />%
        </p>
        <span className="mb-1 font-mono text-[11px] uppercase tracking-widest text-muted">{months}</span>
      </div>
      <div className="mt-3 flex h-12 items-end gap-1.5" aria-hidden>
        {record.map((ok, i) => (
          <motion.span
            key={i}
            className={cn("flex-1 rounded-md border-2 border-ink", ok ? "bg-volt" : "bg-chai")}
            initial={{ height: 4 }}
            whileInView={{ height: ok ? `${60 + ((i * 37) % 40)}%` : "30%" }}
            viewport={{ once: true }}
            transition={{ delay: i * 0.05, type: "spring", stiffness: 200, damping: 14 }}
          />
        ))}
      </div>
      <p className="mt-2 inline-flex items-center gap-1 text-xs text-muted">
        <Check className="size-3.5" /> Glow Lab · demo
      </p>
    </div>
  );
}

function PayChip({
  icon,
  label,
  className,
  delay,
}: {
  icon: React.ReactNode;
  label: string;
  className?: string;
  delay: number;
}) {
  return (
    <motion.span
      initial={{ y: 20, opacity: 0, rotate: -6 }}
      whileInView={{ y: 0, opacity: 1, rotate: 0 }}
      viewport={{ once: true }}
      whileHover={{ y: -4, rotate: -3 }}
      transition={{ delay, type: "spring", stiffness: 300, damping: 16 }}
      className={cn(
        "inline-flex items-center gap-2 rounded-full border-2 border-ink px-4 py-2 text-sm font-bold text-ink shadow-[3px_3px_0_0_var(--pop-shadow)]",
        className,
      )}
    >
      {icon}
      {label}
    </motion.span>
  );
}
