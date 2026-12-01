import type { ReactNode } from "react";
import { AppShell } from "@/components/app/app-shell";
import { requireMe } from "@/lib/api/server";

/**
 * Every signed-in page. proxy.ts already bounced requests without a cookie; this asks the API
 * (`GET /me`, cookie forwarded) so expired sessions also land on /signin?next=.
 */
export default async function AppLayout({ children }: { children: ReactNode }) {
  const me = await requireMe({ allowIncompleteOnboarding: true });
  return <AppShell me={me}>{children}</AppShell>;
}
