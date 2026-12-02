import type { Metadata } from "next";
import { CreatorCampaignsView } from "@/features/campaigns/creator-campaigns";
import { campaignQuery, MY_APPLICATIONS_PER_PAGE, parseCampaignFilters, parseCreatorTab } from "@/features/campaigns/filters";
import { fetchCampaignsPage, fetchMyApplications, fetchOptions, requireMe } from "@/lib/api/server";
import { one, type SearchParams } from "@/lib/search-params";

export const metadata: Metadata = { title: "Campaigns" };

/**
 * Open campaigns and the creator's applications (SPEC §12). The first page of the URL's filters and
 * the quota render on the server; later filtering and paging happen on the client.
 */
export default async function CreatorCampaignsPage({ searchParams }: { searchParams: Promise<SearchParams> }) {
  await requireMe({ role: "creator" });
  const raw = await searchParams;
  const tab = parseCreatorTab(one(raw.tab));
  const query = campaignQuery(parseCampaignFilters((key) => one(raw[key])));
  const [campaigns, mine, options] = await Promise.all([
    tab === "browse" ? fetchCampaignsPage(query) : Promise.resolve(null),
    fetchMyApplications({ page: 1, per_page: MY_APPLICATIONS_PER_PAGE }),
    fetchOptions(),
  ]);
  return (
    <CreatorCampaignsView
      initialOptions={options}
      initialCampaigns={{ queryKey: tab === "browse" ? JSON.stringify(query) : "", page: campaigns }}
      initialMine={mine}
    />
  );
}
