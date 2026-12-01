import type { Metadata } from "next";
import { CreatorDashboard } from "@/features/creator/dashboard";
import { requireMe } from "@/lib/api/server";

export const metadata: Metadata = { title: "Dashboard" };

export default async function CreatorPage() {
  // Layouts don't re-run on client navigation, so creator pages repeat the onboarding check.
  await requireMe({ role: "creator" });
  return <CreatorDashboard />;
}
