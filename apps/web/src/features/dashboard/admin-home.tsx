"use client";

import { ShieldCheck } from "lucide-react";
import Link from "next/link";
import { EmptyState, PageHeader, Panel } from "@/components/app/page-parts";
import { useCopy } from "@/components/providers";
import { buttonClasses } from "@/components/ui/button";

/** Admin overview (C1 shell). Stats and queues arrive in C8. */
export function AdminHome() {
  const t = useCopy().pages.admin;
  return (
    <>
      <PageHeader title={t.title} sub={t.sub} />
      <Panel>
        <EmptyState icon={<ShieldCheck />} title={t.emptyTitle} body={t.emptyBody}>
          <div className="mt-4 flex flex-wrap gap-3">
            <Link href="/admin/reports" className={buttonClasses("volt", "sm")}>
              {t.reports}
            </Link>
            <Link href="/admin/users" className={buttonClasses("outline", "sm")}>
              {t.users}
            </Link>
          </div>
        </EmptyState>
      </Panel>
    </>
  );
}
