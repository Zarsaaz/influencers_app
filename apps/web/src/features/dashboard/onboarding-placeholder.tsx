"use client";

import { Clock } from "lucide-react";
import { PageHeader, Panel } from "@/components/app/page-parts";
import { useCopy } from "@/components/providers";

/** Placeholder for /creator/onboarding; the real form lands in C2. */
export function OnboardingPlaceholder() {
  const t = useCopy().pages.onboarding;
  return (
    <div className="max-w-2xl">
      <PageHeader title={t.title} sub={t.sub} />
      <Panel>
        <ol className="divide-y-[length:var(--box-border)] divide-line">
          {t.steps.map((step, i) => (
            <li key={step.title} className="flex gap-4 py-4 first:pt-0 last:pb-0">
              <span className="grid size-9 shrink-0 place-items-center rounded-full border-2 border-ink bg-volt font-mono text-sm font-semibold text-ink">
                {i + 1}
              </span>
              <div>
                <p className="font-semibold">{step.title}</p>
                <p className="mt-0.5 text-sm text-muted">{step.body}</p>
              </div>
            </li>
          ))}
        </ol>
      </Panel>
      <p className="mt-5 flex items-start gap-2.5 text-sm text-muted">
        <Clock className="mt-0.5 size-4 shrink-0" aria-hidden />
        {t.soon}
      </p>
    </div>
  );
}
