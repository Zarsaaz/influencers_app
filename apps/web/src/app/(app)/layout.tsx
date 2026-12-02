import { cookies } from "next/headers";
import type { ReactNode } from "react";
import { AppShell } from "@/components/app/app-shell";
import { PurchasesProvider } from "@/features/billing/purchases";
import { fetchBillingSummary, requireMe } from "@/lib/api/server";
import { SIDEBAR_COOKIE } from "@/lib/site";

/**
 * Every signed-in page. proxy.ts already bounced requests without a cookie; this asks the API
 * (`GET /me`, cookie forwarded) so expired sessions also land on /signin?next=. The billing summary
 * (fetched alongside) says whether purchases are open, so upsells across the app can say "soon".
 * The `sidebar` cookie gives the shell the viewer's collapsed/expanded choice before the first paint.
 */
export default async function AppLayout({ children }: { children: ReactNode }) {
  const [me, summary, store] = await Promise.all([
    requireMe({ allowIncompleteOnboarding: true }),
    fetchBillingSummary(),
    cookies(),
  ]);
  return (
    <PurchasesProvider enabled={summary?.purchases_enabled ?? true}>
      <AppShell me={me} sidebarCollapsed={store.get(SIDEBAR_COOKIE)?.value === "collapsed"}>
        {children}
      </AppShell>
    </PurchasesProvider>
  );
}
