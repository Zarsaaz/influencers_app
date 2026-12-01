"use client";

import { Heart, MapPin, X, Zap } from "lucide-react";
import {
  AnimatePresence,
  motion,
  useMotionValue,
  useTransform,
  type PanInfo,
} from "motion/react";
import { useCallback, useRef, useState, type KeyboardEvent } from "react";
import { Confetti } from "@/components/confetti";
import { useCopy } from "@/components/providers";
import { RollingNumber } from "@/components/ui/motion-bits";
import { Sticker } from "@/components/ui/sticker";
import { cn } from "@/lib/cn";

type Creator = {
  handle: string;
  niche: string;
  city: string;
  followers: number;
  er: number;
  realness: number;
  rate: number;
  emoji: string;
  gradient: string;
  paidOnly: boolean;
};

// Fictional demo profiles — no real people.
const CREATORS: Creator[] = [
  { handle: "zara.glows", niche: "Skincare", city: "Lahore", followers: 18400, er: 6.8, realness: 91, rate: 8000, emoji: "🧴", gradient: "from-pink to-violet", paidOnly: true },
  { handle: "chai.with.hamza", niche: "Cafés & food", city: "Karachi", followers: 9200, er: 8.1, realness: 94, rate: 5000, emoji: "☕", gradient: "from-chai to-pink", paidOnly: false },
  { handle: "streetwear.isb", niche: "Streetwear", city: "Islamabad", followers: 32000, er: 4.9, realness: 86, rate: 15000, emoji: "👟", gradient: "from-violet to-volt", paidOnly: true },
  { handle: "techwali.pk", niche: "Tech", city: "Lahore", followers: 5600, er: 9.4, realness: 95, rate: 4000, emoji: "💻", gradient: "from-volt to-chai", paidOnly: false },
  { handle: "modest.by.mahnoor", niche: "Modest fashion", city: "Faisalabad", followers: 14000, er: 5.7, realness: 89, rate: 7000, emoji: "🪡", gradient: "from-lilac to-pink", paidOnly: true },
];

type Card = { uid: number; creator: Creator };
const STARTING_SPARKS = 5;
const THRESHOLD = 110;

function compact(n: number) {
  if (n < 1000) return String(n);
  const k = n / 1000;
  return `${k >= 10 ? Math.round(k) : Math.round(k * 10) / 10}k`;
}

export function SwipeDeck() {
  const t = useCopy().deck;
  const nextUid = useRef(CREATORS.length);
  const [cards, setCards] = useState<Card[]>(() => CREATORS.map((creator, uid) => ({ uid, creator })));
  const [exitDir, setExitDir] = useState<1 | -1>(1);
  const [sparks, setSparks] = useState(STARTING_SPARKS);
  const [burst, setBurst] = useState(0);
  const [toast, setToast] = useState(0);

  const swipe = useCallback((dir: 1 | -1) => {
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
        <p className="font-mono text-xs uppercase tracking-widest text-muted">{t.label}</p>
        <span className="inline-flex items-center gap-1.5 rounded-full border-2 border-ink bg-volt px-3 py-1 font-mono text-xs font-bold text-ink shadow-[2px_2px_0_0_var(--pop-shadow)]">
          <Zap className="size-3.5 fill-ink" aria-hidden />
          <RollingNumber value={sparks} /> {t.sparks}
        </span>
      </div>

      <div
        role="group"
        aria-roledescription="card stack"
        aria-label={t.label}
        tabIndex={0}
        onKeyDown={onKey}
        className="relative h-[470px] rounded-[32px] outline-offset-8 sm:h-[500px]"
      >
        <AnimatePresence initial={false} custom={exitDir}>
          {visible
            .map((card, i) => (
              <DeckCard
                key={card.uid}
                card={card}
                depth={i}
                onSwipe={swipe}
                labels={t}
              />
            ))
            .reverse()}
        </AnimatePresence>
        <Confetti fireKey={burst} />
      </div>

      <div className="mt-6 flex items-center justify-center gap-5">
        <button
          type="button"
          onClick={() => swipe(-1)}
          aria-label={t.skip}
          className="grid size-14 place-items-center rounded-full border-2 border-ink bg-cream text-ink shadow-[3px_3px_0_0_var(--pop-shadow)] transition-transform hover:-rotate-12 hover:scale-105 active:scale-95"
        >
          <X className="size-6" strokeWidth={3} />
        </button>
        <button
          type="button"
          onClick={() => swipe(1)}
          aria-label={t.send}
          className="grid size-16 place-items-center rounded-full border-2 border-ink bg-volt text-ink shadow-[4px_4px_0_0_var(--pink)] transition-transform hover:rotate-12 hover:scale-105 active:scale-95"
        >
          <Heart className="size-7 fill-ink" strokeWidth={2.5} />
        </button>
      </div>

      <div className="pointer-events-none absolute inset-x-0 -bottom-12 flex justify-center" aria-live="polite">
        <AnimatePresence>
          {toast > 0 && (
            <motion.p
              key={toast}
              initial={{ y: 16, opacity: 0, scale: 0.9 }}
              animate={{ y: 0, opacity: 1, scale: 1 }}
              exit={{ y: -10, opacity: 0 }}
              transition={{ type: "spring", stiffness: 400, damping: 26 }}
              onAnimationComplete={() => setTimeout(() => setToast((n) => (n === toast ? 0 : n)), 1400)}
              className="rounded-full bg-fg px-4 py-2 font-mono text-xs font-semibold text-bg"
            >
              ⚡ {t.sent}
            </motion.p>
          )}
        </AnimatePresence>
      </div>
      <p className="sr-only">{t.demo}</p>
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
  onSwipe: (dir: 1 | -1) => void;
  labels: ReturnType<typeof useCopy>["deck"];
}) {
  const c = card.creator;
  const isTop = depth === 0;
  const x = useMotionValue(0);
  const rotate = useTransform(x, [-260, 260], [-16, 16]);
  const yesOpacity = useTransform(x, [20, THRESHOLD], [0, 1]);
  const noOpacity = useTransform(x, [-THRESHOLD, -20], [1, 0]);

  function onDragEnd(_: unknown, info: PanInfo) {
    if (info.offset.x > THRESHOLD || info.velocity.x > 650) onSwipe(1);
    else if (info.offset.x < -THRESHOLD || info.velocity.x < -650) onSwipe(-1);
  }

  return (
    <motion.article
      aria-hidden={!isTop}
      className={cn(
        "absolute inset-0 overflow-hidden rounded-[30px] border-2 border-ink bg-surface",
        "shadow-[8px_8px_0_0_var(--pop-shadow)]",
        isTop ? "cursor-grab active:cursor-grabbing" : "pointer-events-none",
      )}
      style={{ x, rotate: isTop ? rotate : undefined, zIndex: 10 - depth }}
      drag={isTop ? "x" : false}
      dragConstraints={{ left: 0, right: 0 }}
      dragElastic={0.9}
      onDragEnd={onDragEnd}
      initial={{ scale: 0.86, y: 46, opacity: 0 }}
      animate={{
        scale: 1 - depth * 0.05,
        y: depth * 18,
        rotate: isTop ? undefined : depth % 2 ? 3 : -3,
        opacity: 1,
      }}
      variants={{
        // `dir` arrives via AnimatePresence's `custom`, so the card leaves the way it was swiped
        exit: (dir: 1 | -1) => ({
          x: dir * 520,
          rotate: dir * 24,
          opacity: 0,
          transition: { duration: 0.42, ease: [0.3, 0.7, 0.4, 1] },
        }),
      }}
      exit="exit"
      transition={{ type: "spring", stiffness: 260, damping: 26 }}
    >
      {/* Header art */}
      <div className={cn("relative h-[44%] bg-gradient-to-br", c.gradient)}>
        <div className="grid-lines absolute inset-0 opacity-40" />
        <span className="absolute inset-0 grid place-items-center text-[88px] drop-shadow-[4px_4px_0_rgba(11,10,16,0.35)] select-none">
          {c.emoji}
        </span>
        <div className="absolute left-4 top-4">
          <Sticker color="cream" rotate={-4}>
            {c.niche}
          </Sticker>
        </div>
        {c.paidOnly && (
          <div className="absolute right-4 top-4">
            <Sticker color="volt" rotate={5}>
              💸 {labels.paidOnly}
            </Sticker>
          </div>
        )}
        <span className="absolute bottom-3 right-4 rounded-full bg-ink/70 px-2 py-0.5 font-mono text-[10px] uppercase tracking-widest text-cream">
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
          <Stat label={`${labels.from}`} value={`₨${compact(c.rate)}`} />
        </dl>

        <div className="mt-auto">
          <div className="mb-1.5 flex items-baseline justify-between">
            <span className="text-xs font-semibold uppercase tracking-wider text-muted">{labels.realness}</span>
            <span className="font-mono text-sm font-bold">{c.realness}/100</span>
          </div>
          <div className="h-3 overflow-hidden rounded-full border-2 border-ink bg-surface-2">
            <motion.div
              className="h-full rounded-full bg-volt"
              initial={{ width: 0 }}
              animate={{ width: `${c.realness}%` }}
              transition={{ delay: 0.25, type: "spring", stiffness: 60, damping: 16 }}
            />
          </div>
        </div>
      </div>

      {/* Swipe stamps */}
      {isTop && (
        <>
          <motion.span
            style={{ opacity: yesOpacity }}
            className="pointer-events-none absolute left-5 top-[30%] -rotate-12 rounded-xl border-4 border-volt bg-ink/80 px-3 py-1 font-display text-2xl font-black tracking-tight text-volt"
          >
            {labels.yes}
          </motion.span>
          <motion.span
            style={{ opacity: noOpacity }}
            className="pointer-events-none absolute right-5 top-[30%] rotate-12 rounded-xl border-4 border-pink bg-ink/80 px-3 py-1 font-display text-2xl font-black tracking-tight text-pink"
          >
            {labels.no}
          </motion.span>
        </>
      )}
    </motion.article>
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
