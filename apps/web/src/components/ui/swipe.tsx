"use client";

import { Check } from "lucide-react";
import { motion, useMotionValue, useReducedMotion, useTransform, type PanInfo } from "motion/react";
import type { ReactNode } from "react";
import { cn } from "@/lib/cn";

/**
 * The signature swipe card (design system: the one authored motion moment), shared by the landing
 * demo deck and the brand discovery deck. Drag past the threshold (or flick) to swipe; the stamps
 * fade in as the card travels. Render inside `<AnimatePresence custom={dir}>` so a card leaves the
 * way it was swiped.
 */
export type SwipeDir = 1 | -1;

export const SWIPE_THRESHOLD = 110;
const FLICK_VELOCITY = 650;

export function SwipeCard({
  depth,
  onSwipe,
  yes,
  no,
  className,
  children,
}: {
  /** 0 = the top card (draggable); 1 and 2 peek out underneath. */
  depth: number;
  onSwipe: (dir: SwipeDir) => void;
  /** Stamp shown while dragging right / left. */
  yes: string;
  no: string;
  className?: string;
  children: ReactNode;
}) {
  const isTop = depth === 0;
  const reduceMotion = useReducedMotion();
  const x = useMotionValue(0);
  const rotate = useTransform(x, [-260, 260], [-16, 16]);
  const yesOpacity = useTransform(x, [20, SWIPE_THRESHOLD], [0, 1]);
  const noOpacity = useTransform(x, [-SWIPE_THRESHOLD, -20], [1, 0]);

  function onDragEnd(_: unknown, info: PanInfo) {
    if (info.offset.x > SWIPE_THRESHOLD || info.velocity.x > FLICK_VELOCITY) onSwipe(1);
    else if (info.offset.x < -SWIPE_THRESHOLD || info.velocity.x < -FLICK_VELOCITY) onSwipe(-1);
  }

  return (
    <motion.article
      aria-hidden={!isTop}
      // Cards are a stack on purpose: the ones behind are covered (and hidden from assistive tech).
      data-impeccable-ignore="text-occlusion"
      className={cn(
        "absolute inset-0 overflow-hidden rounded-[30px] border-2 border-ink bg-surface",
        "shadow-[8px_8px_0_0_var(--pop-shadow)]",
        isTop ? "cursor-grab touch-pan-y active:cursor-grabbing" : "pointer-events-none",
        className,
      )}
      style={{ x, rotate: isTop && !reduceMotion ? rotate : undefined, zIndex: 10 - depth }}
      drag={isTop ? "x" : false}
      dragConstraints={{ left: 0, right: 0 }}
      dragElastic={0.9}
      onDragEnd={onDragEnd}
      initial={{ scale: 0.9, y: 40 }}
      animate={{
        scale: 1 - depth * 0.05,
        y: depth * 18,
        rotate: isTop || reduceMotion ? undefined : depth % 2 ? 3 : -3,
      }}
      variants={{
        // `dir` arrives via AnimatePresence's `custom`, so the card leaves the way it was swiped
        exit: (dir: SwipeDir) => ({
          x: dir * 520,
          rotate: dir * 24,
          opacity: 0,
          transition: { duration: 0.42, ease: [0.3, 0.7, 0.4, 1] },
        }),
      }}
      exit="exit"
      transition={{ type: "spring", stiffness: 260, damping: 28 }}
    >
      {children}

      {isTop && (
        <>
          <motion.span
            aria-hidden
            style={{ opacity: yesOpacity }}
            className="pointer-events-none absolute left-5 top-[30%] inline-flex -rotate-12 items-center gap-1.5 rounded-xl border-4 border-ink bg-volt px-3 py-1 font-display text-2xl font-black tracking-tight text-ink"
          >
            {yes} <Check className="size-6" strokeWidth={4} />
          </motion.span>
          <motion.span
            aria-hidden
            style={{ opacity: noOpacity }}
            className="pointer-events-none absolute right-5 top-[30%] rotate-12 rounded-xl border-4 border-ink bg-pink px-3 py-1 font-display text-2xl font-black tracking-tight text-ink"
          >
            {no}
          </motion.span>
        </>
      )}
    </motion.article>
  );
}

/** The round deck buttons: cream "skip" and the bigger volt "send". */
export function swipeButtonClasses(kind: "skip" | "send" | "neutral", className?: string) {
  return cn(
    "grid place-items-center rounded-full border-2 border-ink text-ink transition-transform active:scale-95",
    kind === "skip" && "size-14 bg-cream shadow-[3px_3px_0_0_var(--pop-shadow)] hover:-rotate-12",
    kind === "neutral" && "size-12 bg-lilac shadow-[3px_3px_0_0_var(--pop-shadow)] hover:-translate-y-0.5",
    kind === "send" &&
      "size-16 bg-volt shadow-[4px_4px_0_0_var(--pink)] hover:rotate-12 light:shadow-[4px_4px_0_0_var(--ink)]",
    className,
  );
}
