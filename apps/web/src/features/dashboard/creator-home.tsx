"use client";

import { ArrowRight, Handshake, Inbox } from "lucide-react";
import Link from "next/link";
import { displayName, useMe } from "@/components/app/me-context";
import { EmptyState, PageHeader, Panel } from "@/components/app/page-parts";
import { useCopy } from "@/components/providers";
import { buttonClasses } from "@/components/ui/button";
import { fmt } from "@/i18n/format";

/** Creator dashboard (C1 shell). Real-ness, stats and offers arrive in C2/C3. */
export function CreatorHome() {
  const me = useMe();
  const t = useCopy().pages.creator;

  return (
    <>
      <PageHeader title={fmt(t.title, { name: displayName(me) })} sub={t.sub} />
      <div className="space-y-6">
        <Panel title={t.offersTitle}>
          <EmptyState
            icon={<Inbox />}
            title={t.offersEmptyTitle}
            body={t.offersEmptyBody}
            action={
              <Link href="/creator/profile" className={buttonClasses("volt", "sm")}>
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
    </>
  );
}
