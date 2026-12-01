"use client";

import { Zap } from "lucide-react";
import { motion } from "motion/react";
import { useState } from "react";
import { Confetti } from "@/components/confetti";
import { buttonClasses } from "@/components/ui/button";
import { Magnetic, RollingNumber } from "@/components/ui/motion-bits";

/** Small interactive demos of the motion vocabulary. */
export function MotionPlayground() {
  const [sparks, setSparks] = useState(5);
  const [burst, setBurst] = useState(0);
  const [on, setOn] = useState(false);

  return (
    <div className="box relative space-y-8 overflow-hidden p-8">
      <Confetti fireKey={burst} />
      <Demo label="Rolling number (wallet)">
        <div className="flex items-center gap-4">
          <span className="inline-flex items-center gap-2 font-display text-5xl font-extrabold">
            <Zap className="size-8 fill-volt text-volt" />
            <RollingNumber value={sparks} />
          </span>
          <button type="button" className={buttonClasses("outline", "sm")} onClick={() => setSparks((s) => s + 15)}>
            +15
          </button>
          <button type="button" className={buttonClasses("outline", "sm")} onClick={() => setSparks((s) => Math.max(0, s - 1))}>
            −1
          </button>
        </div>
      </Demo>
      <Demo label="Spring switch">
        <button
          type="button"
          role="switch"
          aria-checked={on}
          aria-label="Demo switch"
          onClick={() => setOn((v) => !v)}
          className={`flex h-9 w-16 items-center rounded-full border-2 border-ink p-1 ${on ? "justify-end bg-pink" : "justify-start bg-surface-2"}`}
        >
          <motion.span layout transition={{ type: "spring", stiffness: 500, damping: 30 }} className="block size-6 rounded-full border-2 border-ink bg-cream" />
        </button>
      </Demo>
      <Demo label="Magnetic CTA + confetti">
        <Magnetic>
          <button type="button" className={buttonClasses("volt", "lg")} onClick={() => setBurst((b) => b + 1)}>
            Deal pakki ✓
          </button>
        </Magnetic>
      </Demo>
    </div>
  );
}

function Demo({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <div>
      <p className="mb-3 font-mono text-xs uppercase tracking-widest text-muted">{label}</p>
      {children}
    </div>
  );
}
