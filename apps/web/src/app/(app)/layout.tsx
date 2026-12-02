import type { ReactNode } from "react";
import { AppShell } from "@/components/app/app-shell";
import { PurchasesProvider } from "@/features/billing/purchases";
import { fetchBillingSummary, requireMe } from "@/lib/api/server";

/**
 * Every signed-in page. proxy.ts already bounced requests without a cookie; this asks the API
 * (`GET /me`, cookie forwarded) so expired sessions also land on /signin?next=. The billing summary
 * (fetched alongside) says whether purchases are open, so upsells across the app can say "soon".
 */
export default async function AppLayout({ children }: { children: ReactNode }) {
  const [me, summary] = await Promise.all([requireMe({ allowIncompleteOnboarding: true }), fetchBillingSummary()]);
  return (
    <PurchasesProvider enabled={summary?.purchases_enabled ?? true}>
      <AppShell me={me}>{children}</AppShell>
    </PurchasesProvider>
  );
}
