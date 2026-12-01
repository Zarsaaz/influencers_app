"use client";

import { useCopy } from "@/components/providers";

/** Skeleton for app pages while the server renders them (the shell stays in place). */
export default function AppLoading() {
  const t = useCopy().common;
  return (
    <div aria-busy="true" aria-live="polite" className="motion-safe:animate-pulse">
      <span className="sr-only">{t.loading}</span>
      <div className="mb-8 space-y-3">
        <div className="h-9 w-64 max-w-full rounded-full bg-surface-2" />
        <div className="h-4 w-80 max-w-full rounded-full bg-surface-2" />
      </div>
      <div className="grid gap-6 lg:grid-cols-[minmax(0,1fr)_20rem]">
        <div className="space-y-6">
          <div className="h-48 rounded-3xl bg-surface-2" />
          <div className="h-24 rounded-3xl bg-surface-2" />
        </div>
        <div className="h-64 rounded-3xl bg-surface-2" />
      </div>
    </div>
  );
}
