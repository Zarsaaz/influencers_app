"use client";

import {
  Banknote,
  Coffee,
  Droplets,
  Footprints,
  Heart,
  Laptop,
  MapPin,
  Scissors,
  X,
  Zap,
  type LucideIcon,
} from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import { useCallback, useRef, useState, type KeyboardEvent } from "react";
import { useCopy } from "@/components/providers";
import { Confetti } from "@/components/ui/confetti";
import { RollingNumber } from "@/components/ui/motion";
import { Sticker } from "@/components/ui/sticker";
import { SwipeCard, swipeButtonClasses, type SwipeDir } from "@/components/ui/swipe";
import { cn } from "@/lib/cn";

type Creator = {
  handle: string;
  niche: string;
  city: string;
  followers: number;
  er: number;
  realness: number;
  rate: number;
  icon: LucideIcon;
  fill: string;
  paidOnly: boolean;
};

// Fictional demo profiles, no real people.
const CREATORS: Creator[] = [
  { handle: "zara.glows", niche: "Skincare", city: "Lahore", followers: 18400, er: 6.8, realness: 91, rate: 8000, icon: Droplets, fill: "bg-pink", paidOnly: true },
  { handle: "chai.with.hamza", niche: "Cafés & food", city: "Karachi", followers: 9200, er: 8.1, realness: 94, rate: 5000, icon: Coffee, fill: "bg-chai", paidOnly: false },
  { handle: "streetwear.isb", niche: "Streetwear", city: "Islamabad", followers: 32000, er: 4.9, realness: 86, rate: 15000, icon: Footprints, fill: "bg-lilac", paidOnly: true },
  { handle: "techwali.pk", niche: "Tech", city: "Lahore", followers: 5600, er: 9.4, realness: 95, rate: 4000, icon: Laptop, fill: "bg-volt", paidOnly: false },
  { handle: "modest.by.mahnoor", niche: "Modest fashion", city: "Faisalabad", followers: 14000, er: 5.7, realness: 89, rate: 7000, icon: Scissors, fill: "bg-cream", paidOnly: true },
];

type Card = { uid: number; creator: Creator };
const STARTING_SPARKS = 5;

function compact(n: number) {
  if (n < 1000) return String(n);
  const k = n / 1000;
  return `${k >= 10 ? Math.round(k) : Math.round(k * 10) / 10}k`;
}

export function SwipeDeck() {
  const all = useCopy();
  const t = all.deck;
  const nextUid = useRef(CREATORS.length);
  const [cards, setCards] = useState<Card[]>(() => CREATORS.map((creator, uid) => ({ uid, creator })));
  const [exitDir, setExitDir] = useState<SwipeDir>(1);
  const [sparks, setSparks] = useState(STARTING_SPARKS);
  const [burst, setBurst] = useState(0);
  const [toast, setToast] = useState(0);

  const swipe = useCallback((dir: SwipeDir) => {
    setExitDir(dir);
    setCards((prev) => {
      const [top, ...rest] = prev;
      if (!top) return prev;
      return [...rest, { uid: nextUid.current++, creator: top.creator }];
    });
    if (dir === 1) {
      setSparks((s) => (s <= 1 ? STARTING_SPARKS : s - 1));
      setBurst((b) => b + 1);
      setToast((n) => n + 1);
    }
  }, []);

  function onKey(e: KeyboardEvent<HTMLDivElement>) {
    if (e.key === "ArrowRight") swipe(1);
    if (e.key === "ArrowLeft") swipe(-1);
  }

  const visible = cards.slice(0, 3);

  return (
    <div className="relative mx-auto w-full max-w-[400px]">
      <div className="mb-4 flex items-center justify-between gap-3 px-1">
        <p className="text-sm font-medium text-muted">{t.label}</p>
        <span className="inline-flex items-center gap-1.5 rounded-full border-2 border-ink bg-volt px-3 py-1 font-mono text-xs font-bold text-ink shadow-[2px_2px_0_0_var(--pop-shadow)]">
          <Zap className="size-3.5 fill-ink" aria-hidden />
          <RollingNumber value={sparks} /> {t.sparks}
        </span>
      </div>

      <div
        role="group"
        aria-roledescription={all.nav.cardStack}
        aria-label={t.label}
        tabIndex={0}
        onKeyDown={onKey}
        className="relative h-[470px] rounded-[32px] outline-offset-8 sm:h-[500px]"
      >
        <AnimatePresence initial={false} custom={exitDir}>
          {visible
            .map((card, i) => <DeckCard key={card.uid} card={card} depth={i} onSwipe={swipe} labels={t} />)
            .reverse()}
        </AnimatePresence>
        <Confetti fireKey={burst} />
      </div>

      <div className="mt-6 flex items-center justify-center gap-5">
        <button
          type="button"
          onClick={() => swipe(-1)}
          aria-label={t.skip}
          className={swipeButtonClasses("skip")}
        >
          <X className="size-6" strokeWidth={3} />
        </button>
        <button
          type="button"
          onClick={() => swipe(1)}
          aria-label={t.send}
          className={swipeButtonClasses("send")}
        >
          <Heart className="size-7 fill-ink" strokeWidth={2.5} />
        </button>
      </div>

      <div className="pointer-events-none absolute inset-x-0 -bottom-12 flex justify-center" aria-live="polite">
        <AnimatePresence>
          {toast > 0 && (
            <motion.p
              key={toast}
              initial={{ y: 12, opacity: 0 }}
              animate={{ y: 0, opacity: 1 }}
              exit={{ y: -8, opacity: 0 }}
              transition={{ duration: 0.3, ease: [0.16, 1, 0.3, 1] }}
              onAnimationComplete={() => setTimeout(() => setToast((n) => (n === toast ? 0 : n)), 1400)}
              className="inline-flex items-center gap-1.5 rounded-full bg-fg px-4 py-2 text-xs font-semibold text-bg"
            >
              <Zap className="size-3.5" aria-hidden /> {t.sent}
            </motion.p>
          )}
        </AnimatePresence>
      </div>
    </div>
  );
}

function DeckCard({
  card,
  depth,
  onSwipe,
  labels,
}: {
  card: Card;
  depth: number;
  onSwipe: (dir: SwipeDir) => void;
  labels: ReturnType<typeof useCopy>["deck"];
}) {
  const c = card.creator;
  const Icon = c.icon;

  return (
    <SwipeCard depth={depth} onSwipe={onSwipe} yes={labels.yes} no={labels.no}>
      {/* Solid header with the niche icon */}
      <div className={cn("relative h-[44%] border-b-2 border-ink text-ink", c.fill)}>
        <span className="absolute inset-0 grid place-items-center">
          <Icon className="size-24" strokeWidth={1.6} aria-hidden />
        </span>
        <div className="absolute left-4 top-4">
          <Sticker color="cream" rotate={-4}>
            {c.niche}
          </Sticker>
        </div>
        {c.paidOnly && (
          <div className="absolute right-4 top-4">
            <Sticker color="volt" icon={<Banknote />} rotate={5}>
              {labels.paidOnly}
            </Sticker>
          </div>
        )}
        <span className="absolute bottom-3 right-4 rounded-full bg-ink px-2.5 py-0.5 text-[11px] font-semibold text-cream">
          {labels.demo}
        </span>
      </div>

      {/* Body */}
      <div className="flex h-[56%] flex-col gap-4 p-5">
        <div>
          <p className="font-display text-2xl font-extrabold tracking-tight">@{c.handle}</p>
          <p className="mt-1 inline-flex items-center gap-1 text-sm text-muted">
            <MapPin className="size-3.5" aria-hidden /> {c.city}
          </p>
        </div>

        <dl className="grid grid-cols-3 gap-2">
          <Stat label={labels.followers} value={compact(c.followers)} />
          <Stat label={labels.engagement} value={`${c.er}%`} />
          <Stat label={labels.from} value={`₨${compact(c.rate)}`} />
        </dl>

        <div className="mt-auto">
          <div className="mb-1.5 flex items-baseline justify-between">
            <span className="text-xs font-semibold uppercase tracking-wider text-muted">{labels.realness}</span>
            <span className="font-mono text-sm font-bold">{c.realness}/100</span>
          </div>
          <div className="h-3 overflow-hidden rounded-full border-2 border-ink bg-surface-2">
            <div className="h-full rounded-full bg-volt" style={{ width: `${c.realness}%` }} />
          </div>
        </div>
      </div>
    </SwipeCard>
  );
}

function Stat({ label, value }: { label: string; value: string }) {
  return (
    <div className="rounded-2xl bg-surface-2 px-3 py-2.5">
      <dd className="font-display text-xl font-extrabold tracking-tight">{value}</dd>
      <dt className="text-[11px] font-medium text-muted">{label}</dt>
    </div>
  );
}
