"use client";

import { useCopy } from "@/components/providers";

/** First stop for keyboard users on every page: jumps past the header and nav to `#main`. */
export function SkipLink() {
  const t = useCopy().nav;
  return (
    <a
      href="#main"
      className="sr-only focus:not-sr-only focus:fixed focus:left-4 focus:top-4 focus:z-[100] focus:inline-flex focus:h-11 focus:items-center focus:rounded-full focus:border-2 focus:border-ink focus:bg-volt focus:px-5 focus:font-semibold focus:text-ink"
    >
      {t.skip}
    </a>
  );
}
