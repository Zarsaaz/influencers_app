"use client";

import { ArrowRight } from "lucide-react";
import { AnimatePresence, motion, useMotionTemplate, useSpring } from "motion/react";
import { useEffect, useRef, useState, type PointerEvent } from "react";
import { usePrefs } from "@/components/providers";
import { buttonClasses } from "@/components/ui/button";
import { Magnetic } from "@/components/ui/motion-bits";
import { Sticker, type StickerColor } from "@/components/ui/sticker";
import { cn } from "@/lib/cn";
import { goToWaitlist } from "@/lib/waitlist-role";
import { SwipeDeck } from "./swipe-deck";

type Word = { text: string; accent?: boolean };

export function Hero() {
  const { t, lang } = usePrefs();
  const h = t.hero;
  const sectionRef = useRef<HTMLElement>(null);

  // Cursor-following glow (desktop)
  const gx = useSpring(50, { stiffness: 60, damping: 20 });
  const gy = useSpring(30, { stiffness: 60, damping: 20 });
  const glow = useMotionTemplate`radial-gradient(520px circle at ${gx}% ${gy}%, color-mix(in oklab, var(--violet) 28%, transparent), transparent 70%)`;

  function onMove(e: PointerEvent<HTMLElement>) {
    if (e.pointerType !== "mouse" || !sectionRef.current) return;
    const r = sectionRef.current.getBoundingClientRect();
    gx.set(((e.clientX - r.left) / r.width) * 100);
    gy.set(((e.clientY - r.top) / r.height) * 100);
  }

  return (
    <section
      ref={sectionRef}
      onPointerMove={onMove}
      className="relative isolate overflow-hidden pb-14 pt-28 md:pb-20 md:pt-36"
    >
      {/* Backdrop */}
      <div aria-hidden className="absolute inset-0 -z-10">
        <div className="grid-lines absolute inset-0" />
        <motion.div className="absolute inset-0" style={{ background: glow }} />
        <div className="animate-blob absolute -left-24 top-10 size-[420px] rounded-full bg-violet/25 blur-3xl" />
        <div className="animate-blob absolute -right-20 top-1/3 size-[380px] rounded-full bg-pink/20 blur-3xl [animation-delay:-6s]" />
        <div className="animate-blob absolute bottom-0 left-1/3 size-[300px] rounded-full bg-volt/10 blur-3xl [animation-delay:-12s]" />
      </div>

      <div className="mx-auto grid max-w-7xl items-center gap-16 px-4 md:px-8 lg:grid-cols-[1.2fr_0.8fr] lg:gap-10">
        <div>
          <motion.div
            initial={{ scale: 0, rotate: -20 }}
            animate={{ scale: 1, rotate: 0 }}
            transition={{ type: "spring", stiffness: 260, damping: 14, delay: 0.1 }}
            className="inline-block"
          >
            <Sticker color="volt" rotate={-3}>
              ✦ {h.eyebrow}
            </Sticker>
          </motion.div>

          <h1
            key={lang}
            className="mt-7 font-display text-[clamp(3rem,7.2vw,6.6rem)] font-extrabold leading-[0.86] tracking-[-0.05em]"
          >
            <MaskLine words={h.line1} delay={0.15} />
            <MaskLine words={h.line2} delay={0.35} />
          </h1>

          <motion.p
            initial={{ opacity: 0, y: 12 }}
            animate={{ opacity: 1, y: 0 }}
            transition={{ delay: 0.7, type: "spring", stiffness: 120, damping: 20 }}
            className="mt-8 flex flex-wrap items-center gap-x-2.5 gap-y-3 font-display text-xl font-semibold tracking-tight md:text-[28px]"
          >
            {h.subBefore && <span>{h.subBefore}</span>}
            <RotatingChip words={h.words} />
            <span>{h.subAfter}</span>
          </motion.p>

          <motion.p
            initial={{ opacity: 0, y: 12 }}
            animate={{ opacity: 1, y: 0 }}
            transition={{ delay: 0.85, type: "spring", stiffness: 120, damping: 20 }}
            className="mt-5 max-w-xl text-base leading-relaxed text-muted md:text-lg"
          >
            {h.body}
          </motion.p>

          <motion.div
            initial={{ opacity: 0, y: 12 }}
            animate={{ opacity: 1, y: 0 }}
            transition={{ delay: 1, type: "spring", stiffness: 120, damping: 20 }}
            className="mt-9 flex flex-wrap items-center gap-4"
          >
            <Magnetic>
              <button type="button" onClick={() => goToWaitlist("creator")} className={buttonClasses("volt", "lg")}>
                {h.ctaCreator} <ArrowRight className="size-5" strokeWidth={2.5} />
              </button>
            </Magnetic>
            <Magnetic>
              <button type="button" onClick={() => goToWaitlist("brand")} className={buttonClasses("outline", "lg")}>
                {h.ctaBrand}
              </button>
            </Magnetic>
          </motion.div>
          <p className="mt-5 font-mono text-xs uppercase tracking-widest text-muted">{h.micro}</p>
        </div>

        <div className="relative">
          <FloatingStickers />
          <motion.div
            initial={{ opacity: 0, y: 40, rotate: 6 }}
            animate={{ opacity: 1, y: 0, rotate: 0 }}
            transition={{ delay: 0.4, type: "spring", stiffness: 90, damping: 16 }}
          >
            <SwipeDeck />
          </motion.div>
        </div>
      </div>
    </section>
  );
}

/** Words slide up from behind a mask, one after another. */
function MaskLine({ words, delay }: { words: Word[]; delay: number }) {
  return (
    <span className="block">
      {words.map((w, i) => (
        <span key={`${w.text}-${i}`} className="mr-[0.2em] inline-block overflow-hidden pb-[0.12em] align-bottom last:mr-0">
          <motion.span
            className={cn(
              "inline-block",
              w.accent && "pr-[0.06em] font-serif font-normal italic tracking-[-0.02em] text-accent-text",
            )}
            initial={{ y: "115%", rotate: 6 }}
            animate={{ y: "0%", rotate: 0 }}
            transition={{ delay: delay + i * 0.09, type: "spring", stiffness: 110, damping: 17 }}
          >
            {w.text}
          </motion.span>
        </span>
      ))}
    </span>
  );
}

/** Pink pill whose word flips every ~2s; the pill width springs to fit. */
function RotatingChip({ words }: { words: string[] }) {
  const [i, setI] = useState(0);
  useEffect(() => {
    const id = setInterval(() => setI((v) => (v + 1) % words.length), 2100);
    return () => clearInterval(id);
  }, [words.length]);

  return (
    <motion.span
      layout
      transition={{ layout: { type: "spring", stiffness: 320, damping: 30 } }}
      className="relative inline-flex h-[1.5em] items-center overflow-hidden rounded-full border-2 border-ink bg-pink px-4 text-ink shadow-[3px_3px_0_0_var(--pop-shadow)]"
    >
      <AnimatePresence mode="popLayout" initial={false}>
        <motion.span
          key={words[i]}
          initial={{ y: "110%", opacity: 0 }}
          animate={{ y: "0%", opacity: 1 }}
          exit={{ y: "-110%", opacity: 0 }}
          transition={{ type: "spring", stiffness: 380, damping: 28 }}
          className="inline-block whitespace-nowrap"
        >
          {words[i]}
        </motion.span>
      </AnimatePresence>
    </motion.span>
  );
}

/** Draggable stickers that float around the deck (desktop). */
function FloatingStickers() {
  const { t } = usePrefs();
  const constraints = useRef<HTMLDivElement>(null);
  const items: { label: string; color: StickerColor; rotate: number; className: string; delay: string }[] = [
    { label: t.stickers.real, color: "volt", rotate: -8, className: "left-0 top-[26%]", delay: "0s" },
    { label: t.stickers.onTime, color: "pink", rotate: 6, className: "-left-44 bottom-[22%]", delay: "-2s" },
    { label: t.stickers.paid, color: "lilac", rotate: -4, className: "right-0 bottom-36", delay: "-4s" },
  ];
  return (
    <div ref={constraints} aria-hidden className="pointer-events-none absolute -inset-16 z-20 hidden xl:block">
      {items.map((s) => (
        <motion.div
          key={s.color}
          drag
          dragConstraints={constraints}
          dragElastic={0.2}
          whileDrag={{ scale: 1.12, rotate: 0 }}
          whileHover={{ scale: 1.06 }}
          initial={{ opacity: 0, scale: 0.4 }}
          animate={{ opacity: 1, scale: 1 }}
          transition={{ type: "spring", stiffness: 200, damping: 12, delay: 1.1 }}
          className={cn("pointer-events-auto absolute cursor-grab active:cursor-grabbing", s.className)}
        >
          <div className="animate-float" style={{ animationDelay: s.delay }}>
            <Sticker color={s.color} rotate={s.rotate} className="px-4 py-2 text-sm">
              {s.label}
            </Sticker>
          </div>
        </motion.div>
      ))}
    </div>
  );
}
