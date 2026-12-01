"use client";

import { animate, motion, useInView, useMotionValue, useReducedMotion, useTransform } from "motion/react";
import { useEffect, useRef } from "react";
import { cn } from "@/lib/cn";

const defaultFormat = (n: number) => Math.round(n).toLocaleString("en-US");
const easeOutExpo = [0.16, 1, 0.3, 1] as const;

/** Counts up to `value` when scrolled into view. Renders via a MotionValue (no React re-renders). */
export function CountUp({
  value,
  duration = 1.2,
  format = defaultFormat,
  className,
}: {
  value: number;
  duration?: number;
  format?: (n: number) => string;
  className?: string;
}) {
  const ref = useRef<HTMLSpanElement>(null);
  const inView = useInView(ref, { once: true, amount: 0.6 });
  const reduce = useReducedMotion();
  // Starts at the real value so the number is correct before JS runs.
  const mv = useMotionValue(value);
  const text = useTransform(mv, (v) => format(v));

  useEffect(() => {
    if (!inView || reduce) return;
    mv.set(0);
    const controls = animate(mv, value, { duration, ease: easeOutExpo });
    return () => controls.stop();
  }, [inView, value, duration, reduce, mv]);

  return (
    <motion.span ref={ref} className={cn("tabular-nums", className)}>
      {text}
    </motion.span>
  );
}

/** Animates between numbers whenever `value` changes (pricing toggle, wallet). */
export function RollingNumber({
  value,
  format = defaultFormat,
  className,
}: {
  value: number;
  format?: (n: number) => string;
  className?: string;
}) {
  const reduce = useReducedMotion();
  const mv = useMotionValue(value);
  const text = useTransform(mv, (v) => format(v));

  useEffect(() => {
    if (reduce) {
      mv.set(value);
      return;
    }
    const controls = animate(mv, value, { duration: 0.5, ease: easeOutExpo });
    return () => controls.stop();
  }, [value, reduce, mv]);

  return <motion.span className={cn("tabular-nums", className)}>{text}</motion.span>;
}
