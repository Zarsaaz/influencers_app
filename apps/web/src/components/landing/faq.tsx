"use client";

import { Plus } from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import { useId, useState } from "react";
import { useCopy } from "@/components/providers";
import { cn } from "@/lib/cn";
import { SectionHeading } from "./section-heading";

export function Faq() {
  const t = useCopy().faq;
  const [open, setOpen] = useState<number | null>(0);
  const baseId = useId();

  return (
    <section id="faq" className="mx-auto grid max-w-7xl scroll-mt-28 gap-12 px-4 py-24 md:px-8 md:py-32 lg:grid-cols-[0.8fr_1.2fr]">
      <SectionHeading kicker={t.kicker} title={t.title} />
      <ul className="space-y-3">
        {t.items.map((item, i) => {
          const isOpen = open === i;
          const panelId = `${baseId}-panel-${i}`;
          return (
            <motion.li
              key={item.q}
              layout
              initial={{ opacity: 0, y: 20 }}
              whileInView={{ opacity: 1, y: 0 }}
              viewport={{ once: true }}
              transition={{ delay: i * 0.05, type: "spring", stiffness: 200, damping: 22 }}
              className={cn("box overflow-hidden transition-colors", isOpen && "bg-surface-2")}
            >
              <h3>
                <button
                  type="button"
                  aria-expanded={isOpen}
                  aria-controls={panelId}
                  onClick={() => setOpen(isOpen ? null : i)}
                  className="flex w-full items-center justify-between gap-6 px-6 py-5 text-left font-display text-lg font-bold tracking-tight md:text-xl"
                >
                  {item.q}
                  <motion.span
                    animate={{ rotate: isOpen ? 135 : 0 }}
                    transition={{ type: "spring", stiffness: 300, damping: 18 }}
                    className={cn(
                      "grid size-9 shrink-0 place-items-center rounded-full border-2 border-ink text-ink",
                      isOpen ? "bg-pink" : "bg-volt",
                    )}
                  >
                    <Plus className="size-4" strokeWidth={3} />
                  </motion.span>
                </button>
              </h3>
              <AnimatePresence initial={false}>
                {isOpen && (
                  <motion.div
                    id={panelId}
                    initial={{ height: 0, opacity: 0 }}
                    animate={{ height: "auto", opacity: 1 }}
                    exit={{ height: 0, opacity: 0 }}
                    transition={{ type: "spring", stiffness: 260, damping: 30 }}
                  >
                    <p className="px-6 pb-6 leading-relaxed text-muted">{item.a}</p>
                  </motion.div>
                )}
              </AnimatePresence>
            </motion.li>
          );
        })}
      </ul>
    </section>
  );
}
