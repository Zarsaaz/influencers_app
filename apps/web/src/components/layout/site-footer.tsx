"use client";

import Link from "next/link";
import { useCopy } from "@/components/providers";
import { site } from "@/lib/site";

export function SiteFooter() {
  const t = useCopy().footer;
  return (
    <footer className="relative overflow-hidden border-t-2 border-line pt-16">
      <div className="mx-auto flex max-w-7xl flex-col gap-6 px-4 md:flex-row md:items-center md:justify-between md:px-8">
        <p className="font-display text-2xl font-extrabold tracking-tight">{t.tagline}</p>
        <nav aria-label={t.navLabel} className="flex flex-wrap gap-x-6 gap-y-2 text-sm text-muted">
          <Link href="/design" className="hover:text-fg hover:underline">
            {t.design}
          </Link>
          <Link href="/privacy" className="hover:text-fg hover:underline">
            {t.privacy}
          </Link>
          <Link href="/terms" className="hover:text-fg hover:underline">
            {t.terms}
          </Link>
          <Link href="/data-deletion" className="hover:text-fg hover:underline">
            {t.deletion}
          </Link>
          <span>{t.made}</span>
          <span>
            © {new Date().getFullYear()} {site.name}
          </span>
        </nav>
      </div>

      {/* Giant solid wordmark, one step off the background */}
      <p
        aria-hidden
        // Decorative (hidden from assistive tech): one step off the background on purpose.
        data-impeccable-ignore="low-contrast"
        className="mt-10 translate-y-[14%] select-none whitespace-nowrap text-center font-display text-[20vw] font-extrabold leading-[0.8] tracking-[-0.04em] text-surface-2"
      >
        {site.wordmark.first}
        <span className="font-serif font-normal italic">{site.wordmark.second}</span>
      </p>
    </footer>
  );
}
