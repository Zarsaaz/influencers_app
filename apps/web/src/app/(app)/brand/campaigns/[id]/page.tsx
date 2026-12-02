import type { Metadata } from "next";
import { notFound } from "next/navigation";
import { BrandCampaignView } from "@/features/campaigns/brand-campaign";
import { APPLICATIONS_PER_PAGE, parseApplicantTab } from "@/features/campaigns/filters";
import { fetchApplicationsPage, fetchCampaign, fetchOptions } from "@/lib/api/server";
import { karachiToday } from "@/lib/dates";
import { one, type SearchParams } from "@/lib/search-params";

type Props = { params: Promise<{ id: string }>; searchParams: Promise<SearchParams> };

export async function generateMetadata({ params }: Props): Promise<Metadata> {
  const result = await fetchCampaign((await params).id);
  return { title: result.status === "ok" ? result.campaign.title : "Campaign" };
}

/** One of the brand's campaigns with its applicants (SPEC §12). Other brands' campaigns are 404. */
export default async function BrandCampaignPage({ params, searchParams }: Props) {
  const { id } = await params;
  const tab = parseApplicantTab(one((await searchParams).tab));
  const [result, applications, options] = await Promise.all([
    fetchCampaign(id),
    fetchApplicationsPage(id, { status: tab, page: 1, per_page: APPLICATIONS_PER_PAGE }),
    fetchOptions(),
  ]);
  if (result.status === "not-found") notFound();
  if (result.status === "unavailable") throw new Error(`GET /campaigns/${id} failed (${result.httpStatus})`);
  // A creator's view of a campaign carries no applicant counts: this page is the owner's.
  if (!result.campaign.applicant_counts) notFound();
  return (
    <BrandCampaignView
      key={result.campaign.id}
      initialCampaign={result.campaign}
      initialTab={tab}
      initialApplications={applications}
      initialOptions={options}
      today={karachiToday()}
    />
  );
}
