"use client";

import { ArrowRight, Handshake, Send, Zap } from "lucide-react";
import Link from "next/link";
import { displayName, useMe } from "@/components/app/me-context";
import { EmptyState, PageHeader, Panel } from "@/components/app/page-parts";
import { useCopy } from "@/components/providers";
import { buttonClasses } from "@/components/ui/button";
import { fmt } from "@/i18n/format";

/** Brand dashboard (C1 shell). Offers, deals and recommendations fill in from C3. */
export function BrandHome() {
  const me = useMe();
  const t = useCopy().pages.brand;
  const verified = Boolean(me.user.email_verified_at);

  return (
    <>
      <PageHeader title={fmt(t.title, { name: displayName(me) })} sub={t.sub} />

      <div className="grid gap-6 lg:grid-cols-[minmax(0,1fr)_20rem]">
        <div className="space-y-6">
          <Panel title={t.offersTitle}>
            <EmptyState
              icon={<Send />}
              title={t.offersEmptyTitle}
              body={verified ? t.offersEmptyBody : `${t.offersEmptyBody} ${t.verifyNote}`}
              action={
                <Link href="/brand/discover" className={buttonClasses("volt", "sm")}>
                  {t.offersEmptyCta} <ArrowRight className="size-4" strokeWidth={2.5} aria-hidden />
                </Link>
              }
            />
          </Panel>
          <Panel title={t.dealsTitle}>
            <p className="flex items-center gap-3 text-sm text-muted">
              <Handshake className="size-[18px] shrink-0" aria-hidden />
              {t.dealsEmpty}
            </p>
          </Panel>
        </div>

        <section className="order-first h-fit rounded-3xl border-2 border-ink bg-volt p-6 text-ink shadow-[4px_4px_0_0_var(--pop-shadow)] lg:order-none">
          <h2 className="flex items-center gap-2 font-display text-lg font-bold tracking-tight">
            <Zap className="size-5 fill-ink" aria-hidden /> {t.sparksTitle}
          </h2>
          <p className="mt-3 font-mono text-5xl font-semibold tabular-nums leading-none tracking-tight lg:text-6xl">
            {me.wallet.sparks.toLocaleString("en-PK")}
          </p>
          <p className="mt-4 text-sm leading-relaxed">{t.sparksBody}</p>
          <Link
            href="/brand/billing"
            className="mt-6 inline-flex h-11 w-full items-center justify-center gap-2 rounded-full border-2 border-ink bg-ink px-5 font-display font-bold tracking-tight text-cream transition-transform duration-150 hover:-translate-y-0.5"
          >
            {t.buy}
          </Link>
        </section>
      </div>
    </>
  );
}
