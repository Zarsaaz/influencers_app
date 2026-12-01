"use client";

import { motion } from "motion/react";
import Link from "next/link";
import { useCopy } from "@/components/providers";
import { site } from "@/lib/site";

export function Footer() {
  const t = useCopy().footer;
  return (
    <footer className="relative overflow-hidden border-t-2 border-line pt-16">
      <div className="mx-auto flex max-w-7xl flex-col gap-6 px-4 md:flex-row md:items-center md:justify-between md:px-8">
        <p className="font-display text-2xl font-extrabold tracking-tight">{t.tagline}</p>
        <nav aria-label="Footer" className="flex flex-wrap gap-x-6 gap-y-2 text-sm text-muted">
          <Link href="/design" className="hover:text-fg">
            {t.design}
          </Link>
          <a href="#" className="hover:text-fg">
            {t.privacy}
          </a>
          <a href="#" className="hover:text-fg">
            {t.terms}
          </a>
          <span>{t.made}</span>
          <span>
            © {new Date().getFullYear()} {site.name}
          </span>
        </nav>
      </div>

      {/* Giant outlined wordmark; fills with colour on hover */}
      <motion.p
        aria-hidden
        initial={{ y: "40%" }}
        whileInView={{ y: "14%" }}
        viewport={{ once: true }}
        transition={{ type: "spring", stiffness: 60, damping: 16 }}
        className="group mt-10 select-none whitespace-nowrap text-center font-display text-[21vw] font-extrabold leading-[0.8] tracking-[-0.07em]"
      >
        <span className="text-outline transition-colors duration-500 group-hover:text-volt">{site.wordmark.first}</span>
        <span className="text-outline pl-[0.06em] font-serif font-normal italic tracking-[-0.03em] transition-colors duration-500 group-hover:text-pink">
          {site.wordmark.second}
        </span>
      </motion.p>
    </footer>
  );
}
