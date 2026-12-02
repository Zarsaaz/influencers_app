"use client";

import { Asterisk, Pause, Play } from "lucide-react";
import { useState } from "react";
import { useCopy } from "@/components/providers";
import { cn } from "@/lib/cn";

const NICHES = ["Skincare", "Streetwear", "Cafés", "Tech", "Modest fashion", "Food", "Fitness", "Gaming", "Beauty", "Travel"];
const CITIES = ["Lahore", "Karachi", "Islamabad", "Peshawar", "Faisalabad", "Multan", "Quetta", "Hyderabad", "Sialkot", "Rawalpindi"];

/**
 * Two tilted ticker bands. Pure CSS animation: paused on hover or with the pause button (moving
 * content needs a way to stop it), off for reduced motion.
 */
export function Marquee() {
  const t = useCopy().marquee;
  const [paused, setPaused] = useState(false);
  return (
    <section aria-label={t.label} className="group/marquee relative overflow-hidden py-10 md:py-14">
      <Band items={NICHES} paused={paused} className="relative z-10 -rotate-2 bg-volt" />
      <Band items={CITIES} paused={paused} reverse className="mt-6 rotate-2 bg-pink md:mt-8" />
      <button
        type="button"
        onClick={() => setPaused((v) => !v)}
        aria-pressed={paused}
        aria-label={t.pause}
        className="absolute bottom-1 right-4 z-20 grid size-11 place-items-center rounded-full border-2 border-ink bg-cream text-ink shadow-[3px_3px_0_0_var(--pop-shadow)] transition-transform duration-150 hover:-translate-y-0.5 md:right-8 motion-reduce:hidden"
      >
        {paused ? <Play className="size-4" aria-hidden /> : <Pause className="size-4" aria-hidden />}
      </button>
    </section>
  );
}

function Band({
  items,
  reverse,
  paused,
  className,
}: {
  items: string[];
  reverse?: boolean;
  paused: boolean;
  className?: string;
}) {
  const row = [...items, ...items];
  return (
    <div className={cn("-mx-[5%] w-[110%] border-y-2 border-ink py-3 text-ink md:py-4", className)}>
      <div
        className={cn(
          "flex w-max hover:[animation-play-state:paused]",
          reverse ? "animate-marquee-reverse" : "animate-marquee",
          paused && "[animation-play-state:paused]",
        )}
      >
        {row.map((item, i) => (
          <span key={`${item}-${i}`} className="flex items-center" aria-hidden={i >= items.length}>
            <span className="px-5 font-display text-2xl font-extrabold uppercase tracking-tight md:px-7 md:text-4xl">
              {item}
            </span>
            <Asterisk className="size-6 md:size-8" strokeWidth={3} aria-hidden />
          </span>
        ))}
      </div>
    </div>
  );
}
