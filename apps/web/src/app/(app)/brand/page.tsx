import type { Metadata } from "next";
import { BrandDashboard } from "@/features/brand/dashboard";
import { RECOMMENDED_QUERY } from "@/features/brand/filters";
import { groupStatusParam, PREVIEW_LIMIT } from "@/features/deals/groups";
import { fetchCreators, fetchDealsPage, fetchOptions } from "@/lib/api/server";

export const metadata: Metadata = { title: "Dashboard" };

export default async function BrandPage() {
  // Rendered on the server so offers, deals and recommendations show without a loading flash.
  const [recommended, options, offers, active] = await Promise.all([
    fetchCreators(RECOMMENDED_QUERY),
    fetchOptions(),
    fetchDealsPage({ status: groupStatusParam("offers"), page: 1, per_page: PREVIEW_LIMIT }),
    fetchDealsPage({ status: groupStatusParam("active"), page: 1, per_page: PREVIEW_LIMIT }),
  ]);
  return (
    <BrandDashboard
      initialRecommended={recommended.status === "ok" ? recommended.page : null}
      initialOptions={options}
      initialOffers={offers}
      initialActive={active}
    />
  );
}
