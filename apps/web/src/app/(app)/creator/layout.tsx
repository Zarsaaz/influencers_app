import type { ReactNode } from "react";
import { requireMe } from "@/lib/api/server";

/** Role check only; each creator page (except onboarding) also requires finished onboarding. */
export default async function CreatorLayout({ children }: { children: ReactNode }) {
  await requireMe({ role: "creator", allowIncompleteOnboarding: true });
  return children;
}
