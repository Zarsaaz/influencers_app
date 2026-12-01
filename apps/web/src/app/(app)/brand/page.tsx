import type { Metadata } from "next";
import { BrandDashboard } from "@/features/brand/dashboard";
import { RECOMMENDED_QUERY } from "@/features/brand/filters";
import { fetchCreators, fetchOptions } from "@/lib/api/server";

export const metadata: Metadata = { title: "Dashboard" };

export default async function BrandPage() {
  // Rendered on the server so recommendations show without a loading flash (and without JS).
  const [recommended, options] = await Promise.all([fetchCreators(RECOMMENDED_QUERY), fetchOptions()]);
  return (
    <BrandDashboard
      initialRecommended={recommended.status === "ok" ? recommended.page : null}
      initialOptions={options}
    />
  );
}
