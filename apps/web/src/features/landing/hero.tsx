"use client";

import { ArrowRight, BadgeCheck, Clock } from "lucide-react";
import { AnimatePresence, motion, useInView, useReducedMotion } from "motion/react";
import Link from "next/link";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { usePrefs } from "@/components/providers";
import { buttonClasses } from "@/components/ui/button";
import { Sticker, type StickerColor } from "@/components/ui/sticker";
import { cn } from "@/lib/cn";
import { SwipeDeck } from "./swipe-deck";

type Word = { text: string; accent?: boolean };

export function Hero() {
  const { t } = usePrefs();
  const h = t.hero;

  return (
    <section className="relative pb-14 pt-28 md:pb-20 md:pt-36">
      <div className="mx-auto grid max-w-7xl items-center gap-16 px-4 md:px-8 lg:grid-cols-[1.2fr_0.8fr] lg:gap-10">
        <div>
          {/* One Instrument Serif italic accent word inside a Bricolage headline is the design system's rule
              (design-system skill, Type), not an all-serif italic display headline. */}
          <h1
            data-impeccable-ignore="italic-serif-display"
            className="font-display text-[clamp(3rem,7vw,6rem)] font-extrabold leading-[0.9] tracking-[-0.04em]"
          >
            <Line words={h.line1} />
            <Line words={h.line2} />
          </h1>

          <p className="mt-8 flex flex-wrap items-center gap-x-2.5 gap-y-3 font-display text-xl font-semibold tracking-tight md:text-[28px]">
            {h.subBefore && <span>{h.subBefore}</span>}
            <RotatingChip words={h.words} />
            <span>{h.subAfter}</span>
          </p>

          <p className="mt-5 max-w-[60ch] text-base leading-relaxed text-muted md:text-lg">{h.body}</p>

          <div className="mt-9 flex flex-wrap items-center gap-4">
            <Link href="/signup?role=creator" className={buttonClasses("volt", "lg")}>
              {h.ctaCreator} <ArrowRight className="size-5" strokeWidth={2.5} />
            </Link>
            <Link href="/signup?role=brand" className={buttonClasses("outline", "lg")}>
              {h.ctaBrand}
            </Link>
          </div>
          <p className="mt-5 text-sm font-medium text-muted">{h.micro}</p>
        </div>

        <div className="relative">
          <FloatingStickers />
          <SwipeDeck />
        </div>
      </div>
    </section>
  );
}

function Line({ words }: { words: Word[] }) {
  return (
    <span className="block">
      {words.map((w, i) => (
        <span
          key={`${w.text}-${i}`}
          className={cn(
            "mr-[0.2em] inline-block last:mr-0",
            w.accent && "pr-[0.06em] font-serif font-normal italic tracking-[-0.02em] text-accent-text",
          )}
        >
          {w.text}
        </span>
      ))}
    </span>
  );
}

/**
 * Solid pink pill whose word flips every ~2s; the pill width springs to fit. It only rotates while on
 * screen, pauses under the pointer, and stays on the first word for reduced motion.
 */
function RotatingChip({ words }: { words: string[] }) {
  const [i, setI] = useState(0);
  const ref = useRef<HTMLSpanElement>(null);
  const inView = useInView(ref);
  const reduce = useReducedMotion();
  const [paused, setPaused] = useState(false);
  const running = inView && !reduce && !paused;
  useEffect(() => {
    if (!running) return;
    const id = setInterval(() => setI((v) => (v + 1) % words.length), 2200);
    return () => clearInterval(id);
  }, [running, words.length]);

  return (
    <motion.span
      ref={ref}
      onPointerEnter={() => setPaused(true)}
      onPointerLeave={() => setPaused(false)}
      // The word is centred in a fixed-height pill and slides through it; the scan catches it mid-slide.
      data-impeccable-ignore="cramped-padding"
      layout
      transition={{ layout: { type: "spring", stiffness: 320, damping: 32 } }}
      className="relative inline-flex h-[1.5em] items-center overflow-hidden rounded-full border-2 border-ink bg-pink px-4 text-ink shadow-[3px_3px_0_0_var(--pop-shadow)]"
    >
      <AnimatePresence mode="popLayout" initial={false}>
        <motion.span
          key={words[i]}
          initial={{ y: "100%" }}
          animate={{ y: "0%" }}
          exit={{ y: "-100%" }}
          transition={{ duration: 0.45, ease: [0.16, 1, 0.3, 1] }}
          className="inline-block whitespace-nowrap"
        >
          {words[i]}
        </motion.span>
      </AnimatePresence>
    </motion.span>
  );
}

/** Stickers pinned around the deck; visitors can drag them (desktop). */
function FloatingStickers() {
  const { t } = usePrefs();
  const constraints = useRef<HTMLDivElement>(null);
  const items: { label: string; icon: ReactNode; color: StickerColor; rotate: number; className: string }[] = [
    { label: t.stickers.real, icon: <BadgeCheck />, color: "volt", rotate: -8, className: "left-20 top-[27%]" },
    { label: t.stickers.onTime, icon: <Clock />, color: "pink", rotate: 6, className: "-left-44 bottom-[22%]" },
  ];
  return (
    <div ref={constraints} aria-hidden className="pointer-events-none absolute -inset-16 z-20 hidden xl:block">
      {items.map((s) => (
        <motion.div
          key={s.color}
          drag
          dragConstraints={constraints}
          dragElastic={0.15}
          whileDrag={{ scale: 1.08, rotate: 0 }}
          className={cn("pointer-events-auto absolute cursor-grab active:cursor-grabbing", s.className)}
        >
          <Sticker color={s.color} icon={s.icon} rotate={s.rotate} className="px-4 py-2 text-sm [&>svg]:size-4">
            {s.label}
          </Sticker>
        </motion.div>
      ))}
    </div>
  );
}
