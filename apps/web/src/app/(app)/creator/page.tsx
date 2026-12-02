import type { Metadata } from "next";
import { CreatorDashboard } from "@/features/creator/dashboard";
import { groupStatusParam, PREVIEW_LIMIT } from "@/features/deals/groups";
import { fetchDealsPage, fetchOptions, requireMe } from "@/lib/api/server";

export const metadata: Metadata = { title: "Dashboard" };

export default async function CreatorPage() {
  // Layouts don't re-run on client navigation, so creator pages repeat the onboarding check.
  await requireMe({ role: "creator" });
  // The offers inbox and active deals render on the server (no loading flash).
  const [offers, active, options] = await Promise.all([
    fetchDealsPage({ status: groupStatusParam("offers"), page: 1, per_page: PREVIEW_LIMIT }),
    fetchDealsPage({ status: groupStatusParam("active"), page: 1, per_page: PREVIEW_LIMIT }),
    fetchOptions(),
  ]);
  return <CreatorDashboard initialOffers={offers} initialActive={active} initialOptions={options} />;
}
