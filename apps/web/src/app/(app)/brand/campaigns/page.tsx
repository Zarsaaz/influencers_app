import type { Metadata } from "next";
import { BrandCampaignsView } from "@/features/campaigns/brand-campaigns";
import { BRAND_CAMPAIGNS_PER_PAGE } from "@/features/campaigns/filters";
import { fetchCampaignsPage, fetchOptions } from "@/lib/api/server";
import { one, parsePage, type SearchParams } from "@/lib/search-params";

export const metadata: Metadata = { title: "Campaigns" };

/** The brand's own campaigns (SPEC §12), first page rendered on the server. */
export default async function BrandCampaignsPage({ searchParams }: { searchParams: Promise<SearchParams> }) {
  const page = parsePage(one((await searchParams).page));
  const [initial, options] = await Promise.all([
    fetchCampaignsPage({ page, per_page: BRAND_CAMPAIGNS_PER_PAGE }),
    fetchOptions(),
  ]);
  return <BrandCampaignsView initialData={initial} initialPage={page} initialOptions={options} />;
}
