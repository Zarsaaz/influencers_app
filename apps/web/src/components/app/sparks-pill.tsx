"use client";

import { Zap } from "lucide-react";
import Link from "next/link";
import { useCopy } from "@/components/providers";
import { BUY_SPARKS_HREF } from "@/features/billing/links";
import { fmt } from "@/i18n/format";

/** Brand Sparks balance (mono digits); tapping it opens billing to buy more. */
export function SparksPill({ sparks }: { sparks: number }) {
  const t = useCopy().shell;
  return (
    <Link
      href={BUY_SPARKS_HREF}
      aria-label={fmt(t.sparksLabel, { n: sparks })}
      className="tap-target relative inline-flex h-10 items-center gap-1.5 rounded-full border-2 border-ink bg-volt pl-2.5 pr-3.5 text-ink transition-transform duration-150 hover:-translate-y-0.5"
    >
      <Zap className="size-4 fill-ink" aria-hidden />
      <span className="font-mono text-sm font-semibold tabular-nums">{sparks.toLocaleString("en-PK")}</span>
    </Link>
  );
}
