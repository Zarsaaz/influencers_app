import type { ReactNode } from "react";
import { SessionCheck } from "@/components/app/me-context";
import { requireMe } from "@/lib/api/server";

/** Role check only; each creator page (except onboarding) also requires finished onboarding. */
export default async function CreatorLayout({ children }: { children: ReactNode }) {
  const me = await requireMe({ role: "creator", allowIncompleteOnboarding: true });
  return (
    <>
      <SessionCheck userId={me.user.id} />
      {children}
    </>
  );
}
