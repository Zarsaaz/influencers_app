"use client";

import { motion, useReducedMotion } from "motion/react";
import { useMemo } from "react";

const COLORS = ["var(--volt)", "var(--pink)", "var(--lilac)", "var(--chai)", "var(--cream)"];

/** Deterministic pieces for a given burst: `fireKey` seeds a tiny PRNG so each burst differs. */
function buildPieces(fireKey: number, count: number) {
  let seed = fireKey * 9301 + 49297;
  const rand = () => {
    seed = (seed * 9301 + 49297) % 233280;
    return seed / 233280;
  };
  return Array.from({ length: count }, (_, i) => {
    const angle = rand() * Math.PI * 2;
    const dist = 120 + rand() * 220;
    return {
      id: i,
      x: Math.cos(angle) * dist,
      y: Math.sin(angle) * dist - 80,
      rotate: (rand() - 0.5) * 720,
      size: 6 + rand() * 8,
      round: rand() > 0.5,
      color: COLORS[i % COLORS.length],
      delay: rand() * 0.08,
    };
  });
}

/** Fires a one-shot burst every time `fireKey` changes (0 = idle). Pure DOM, no deps. */
export function Confetti({ fireKey, count = 42 }: { fireKey: number; count?: number }) {
  const reduce = useReducedMotion();
  const pieces = useMemo(() => buildPieces(fireKey, count), [fireKey, count]);

  if (!fireKey || reduce) return null;

  return (
    <div key={fireKey} aria-hidden className="pointer-events-none absolute inset-0 z-30 grid place-items-center">
      {pieces.map((p) => (
        <motion.span
          key={p.id}
          className="absolute border border-ink"
          style={{
            width: p.size,
            height: p.round ? p.size : p.size * 1.6,
            borderRadius: p.round ? 999 : 2,
            background: p.color,
          }}
          initial={{ x: 0, y: 0, opacity: 1, rotate: 0, scale: 0.4 }}
          animate={{ x: p.x, y: [0, p.y, p.y + 140], opacity: [1, 1, 0], rotate: p.rotate, scale: 1 }}
          transition={{ duration: 1.25, delay: p.delay, ease: [0.2, 0.7, 0.3, 1] }}
        />
      ))}
    </div>
  );
}
