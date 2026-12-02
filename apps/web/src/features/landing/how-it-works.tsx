"use client";

import { BadgeCheck, Camera, Handshake, MessageCircle, Search, Send, SlidersHorizontal, Wallet } from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import { useRef, useState, type ReactNode } from "react";
import { useCopy } from "@/components/providers";
import { rovingKeyDown } from "@/components/ui/roving-keys";
import { cn } from "@/lib/cn";
import { SectionHeading } from "./section-heading";

type Track = "creator" | "brand";
const TRACKS: readonly Track[] = ["creator", "brand"];

const ICONS: Record<Track, ReactNode[]> = {
  creator: [<Camera key="1" />, <SlidersHorizontal key="2" />, <Handshake key="3" />, <Wallet key="4" />],
  brand: [<Search key="1" />, <Send key="2" />, <MessageCircle key="3" />, <BadgeCheck key="4" />],
};
const ACCENTS = ["bg-volt", "bg-pink", "bg-lilac", "bg-chai"];

/** Four sequential steps in one solid panel. Numbers stay because the order matters. */
export function HowItWorks() {
  const t = useCopy().how;
  const [track, setTrack] = useState<Track>("creator");
  const steps = track === "creator" ? t.creatorSteps : t.brandSteps;
  const tabs = useRef<Partial<Record<Track, HTMLButtonElement | null>>>({});

  return (
    <section id="how" aria-labelledby="how-title" className="mx-auto max-w-7xl scroll-mt-28 px-4 py-20 md:px-8 md:py-28">
      <div className="flex flex-col gap-8 md:flex-row md:items-end md:justify-between">
        <SectionHeading id="how-title" title={t.title} />
        <div
          role="tablist"
          aria-label={t.kicker}
          onKeyDown={(e) => {
            const next = rovingKeyDown(e, TRACKS, track, setTrack);
            if (next) tabs.current[next]?.focus();
          }}
          className="flex shrink-0 rounded-full border-2 border-line bg-surface p-1.5"
        >
          {TRACKS.map((id) => (
            <button
              key={id}
              ref={(el) => {
                tabs.current[id] = el;
              }}
              id={`how-tab-${id}`}
              role="tab"
              type="button"
              aria-selected={track === id}
              aria-controls="how-steps"
              tabIndex={track === id ? 0 : -1}
              onClick={() => setTrack(id)}
              // Ink text sits on the volt pill (a child layer the detector can't see), not on the surface.
              data-impeccable-ignore="low-contrast"
              className={cn(
                "relative z-10 h-11 rounded-full px-6 font-display font-bold transition-colors",
                track === id ? "text-ink" : "text-muted hover:text-fg",
              )}
            >
              {track === id && (
                <motion.span
                  layoutId="how-pill"
                  className="absolute inset-0 -z-10 rounded-full border-2 border-ink bg-volt"
                  transition={{ type: "spring", stiffness: 400, damping: 34 }}
                />
              )}
              {id === "creator" ? t.creator : t.brand}
            </button>
          ))}
        </div>
      </div>

      <div id="how-steps" role="tabpanel" aria-labelledby={`how-tab-${track}`} className="box mt-14 overflow-hidden">
        <AnimatePresence mode="wait" initial={false}>
          <motion.ol
            key={track}
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            transition={{ duration: 0.2 }}
            className="grid divide-y-2 divide-line sm:grid-cols-2 sm:divide-y-0 lg:grid-cols-4"
          >
            {steps.map((s, i) => (
              <li
                key={s.title}
                className={cn(
                  "group flex flex-col p-6 md:p-8",
                  // Vertical dividers between columns
                  "sm:border-line sm:[&:nth-child(odd)]:border-r-2 lg:[&:not(:last-child)]:border-r-2",
                  "sm:[&:nth-child(-n+2)]:border-b-2 lg:[&:nth-child(-n+2)]:border-b-0",
                )}
              >
                <div className="flex items-start justify-between">
                  <span className="text-outline font-display text-6xl font-extrabold leading-none tracking-[-0.04em] md:text-7xl">
                    {i + 1}
                  </span>
                  <span
                    className={cn(
                      "grid size-12 place-items-center rounded-2xl border-2 border-ink text-ink shadow-[3px_3px_0_0_var(--pop-shadow)] transition-transform duration-200 group-hover:-rotate-6 [&>svg]:size-5",
                      ACCENTS[i],
                    )}
                    aria-hidden
                  >
                    {ICONS[track][i]}
                  </span>
                </div>
                <h3 className="mt-10 font-display text-2xl font-extrabold tracking-tight">{s.title}</h3>
                <p className="mt-2 text-sm leading-relaxed text-muted">{s.body}</p>
              </li>
            ))}
          </motion.ol>
        </AnimatePresence>
      </div>
    </section>
  );
}
