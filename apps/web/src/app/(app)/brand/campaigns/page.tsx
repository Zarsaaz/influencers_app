import type { Metadata } from "next";
import { BrandCampaignsView } from "@/features/campaigns/brand-campaigns";
import { brandCampaignsQuery, parseBrandCampaignStatus } from "@/features/campaigns/filters";
import { fetchCampaignsPage, fetchOptions } from "@/lib/api/server";
import { one, parsePage, type SearchParams } from "@/lib/search-params";

export const metadata: Metadata = { title: "Campaigns" };

/** The brand's own campaigns (SPEC §12), open, closed or both; the first page rendered on the server. */
export default async function BrandCampaignsPage({ searchParams }: { searchParams: Promise<SearchParams> }) {
  const params = await searchParams;
  const page = parsePage(one(params.page));
  const status = parseBrandCampaignStatus(one(params.status));
  const [initial, options] = await Promise.all([fetchCampaignsPage(brandCampaignsQuery(page, status)), fetchOptions()]);
  return <BrandCampaignsView initialData={initial} initialPage={page} initialStatus={status} initialOptions={options} />;
}
