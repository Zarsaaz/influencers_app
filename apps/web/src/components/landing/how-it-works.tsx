"use client";

import { BadgeCheck, Camera, Handshake, MessageCircle, Search, Send, SlidersHorizontal, Wallet } from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import { useState, type ReactNode } from "react";
import { useCopy } from "@/components/providers";
import { cn } from "@/lib/cn";
import { SectionHeading } from "./section-heading";

type Track = "creator" | "brand";

const ICONS: Record<Track, ReactNode[]> = {
  creator: [<Camera key="1" />, <SlidersHorizontal key="2" />, <Handshake key="3" />, <Wallet key="4" />],
  brand: [<Search key="1" />, <Send key="2" />, <MessageCircle key="3" />, <BadgeCheck key="4" />],
};
const ACCENTS = ["bg-volt", "bg-pink", "bg-lilac", "bg-chai"];

export function HowItWorks() {
  const t = useCopy().how;
  const [track, setTrack] = useState<Track>("creator");
  const steps = track === "creator" ? t.creatorSteps : t.brandSteps;

  return (
    <section id="how" className="mx-auto max-w-7xl scroll-mt-28 px-4 py-24 md:px-8 md:py-32">
      <div className="flex flex-col gap-8 md:flex-row md:items-end md:justify-between">
        <SectionHeading kicker={t.kicker} title={t.title} />
        <div role="tablist" aria-label={t.kicker} className="flex shrink-0 rounded-full border-2 border-line bg-surface p-1.5">
          {(["creator", "brand"] as const).map((id) => (
            <button
              key={id}
              role="tab"
              type="button"
              aria-selected={track === id}
              onClick={() => setTrack(id)}
              className={cn(
                "relative z-10 h-11 rounded-full px-6 font-display font-bold transition-colors",
                track === id ? "text-ink" : "text-muted hover:text-fg",
              )}
            >
              {track === id && (
                <motion.span
                  layoutId="how-pill"
                  className="absolute inset-0 -z-10 rounded-full border-2 border-ink bg-volt"
                  transition={{ type: "spring", stiffness: 400, damping: 32 }}
                />
              )}
              {id === "creator" ? t.creator : t.brand}
            </button>
          ))}
        </div>
      </div>

      <AnimatePresence mode="wait">
        <motion.ol
          key={track}
          role="tabpanel"
          className="mt-14 grid gap-4 sm:grid-cols-2 lg:grid-cols-4 lg:gap-5"
          initial="hidden"
          animate="show"
          exit="exit"
          variants={{
            show: { transition: { staggerChildren: 0.08 } },
            exit: { transition: { staggerChildren: 0.04, staggerDirection: -1 } },
          }}
        >
          {steps.map((s, i) => (
            <motion.li
              key={s.title}
              variants={{
                hidden: { opacity: 0, y: 40, rotate: i % 2 ? 3 : -3 },
                show: { opacity: 1, y: 0, rotate: 0, transition: { type: "spring", stiffness: 160, damping: 18 } },
                exit: { opacity: 0, y: -20, transition: { duration: 0.15 } },
              }}
              whileHover={{ y: -6 }}
              className="box group flex flex-col p-6 sm:min-h-64"
            >
              <div className="flex items-start justify-between">
                <span className="text-outline font-display text-7xl font-extrabold leading-none tracking-[-0.06em]">
                  0{i + 1}
                </span>
                <span
                  className={cn(
                    "grid size-12 place-items-center rounded-2xl border-2 border-ink text-ink shadow-[3px_3px_0_0_var(--pop-shadow)] transition-transform duration-300 group-hover:rotate-12 [&>svg]:size-5",
                    ACCENTS[i],
                  )}
                >
                  {ICONS[track][i]}
                </span>
              </div>
              <h3 className="mt-auto pt-6 font-display text-2xl font-extrabold tracking-tight">{s.title}</h3>
              <p className="mt-2 text-sm leading-relaxed text-muted">{s.body}</p>
            </motion.li>
          ))}
        </motion.ol>
      </AnimatePresence>
    </section>
  );
}
