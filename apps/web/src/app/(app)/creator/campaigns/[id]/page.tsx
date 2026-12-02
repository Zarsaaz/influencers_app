import type { Metadata } from "next";
import { notFound } from "next/navigation";
import { CreatorCampaignView } from "@/features/campaigns/creator-campaign";
import { MY_APPLICATIONS_PER_PAGE } from "@/features/campaigns/filters";
import { fetchCampaign, fetchMyApplications, fetchOptions, requireMe } from "@/lib/api/server";

type Props = { params: Promise<{ id: string }> };

export async function generateMetadata({ params }: Props): Promise<Metadata> {
  const result = await fetchCampaign((await params).id);
  return { title: result.status === "ok" ? result.campaign.title : "Campaign" };
}

/** A campaign and the Apply panel (SPEC §12). Closed campaigns the creator never applied to are 404. */
export default async function CreatorCampaignPage({ params }: Props) {
  await requireMe({ role: "creator" });
  const { id } = await params;
  const [result, mine, options] = await Promise.all([
    fetchCampaign(id),
    fetchMyApplications({ page: 1, per_page: MY_APPLICATIONS_PER_PAGE }),
    fetchOptions(),
  ]);
  if (result.status === "not-found") notFound();
  if (result.status === "unavailable") throw new Error(`GET /campaigns/${id} failed (${result.httpStatus})`);
  return <CreatorCampaignView key={result.campaign.id} initialCampaign={result.campaign} initialMine={mine} initialOptions={options} />;
}
