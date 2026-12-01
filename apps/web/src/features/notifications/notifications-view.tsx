"use client";

import { BellRing } from "lucide-react";
import Link from "next/link";
import { useMe } from "@/components/app/me-context";
import { EmptyState, PageHeader, Panel } from "@/components/app/page-parts";
import { useCopy } from "@/components/providers";
import { buttonClasses } from "@/components/ui/button";
import { roleHome } from "@/lib/auth/routes";

/** Notifications inbox (C1: empty state; the list and read state arrive in C5). */
export function NotificationsView() {
  const me = useMe();
  const t = useCopy().pages.notifications;
  return (
    <div className="max-w-3xl">
      <PageHeader title={t.title} sub={t.sub} />
      <Panel>
        <EmptyState
          icon={<BellRing />}
          title={t.emptyTitle}
          body={t.emptyBody}
          action={
            <Link href={roleHome(me.user.role)} className={buttonClasses("outline", "sm")}>
              {t.emptyCta}
            </Link>
          }
        />
      </Panel>
    </div>
  );
}
