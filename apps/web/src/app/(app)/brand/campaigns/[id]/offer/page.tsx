import type { Metadata } from "next";
import { notFound } from "next/navigation";
import { ConvertGone, ConvertOffer } from "@/features/campaigns/convert-offer";
import { fetchApplication, fetchCampaign, fetchOptions } from "@/lib/api/server";
import { karachiToday } from "@/lib/dates";
import { one, type SearchParams } from "@/lib/search-params";

export const metadata: Metadata = { title: "Send an offer" };

type Props = { params: Promise<{ id: string }>; searchParams: Promise<SearchParams> };

/**
 * The offer composer for one campaign applicant (C7), prefilled from the campaign. Only pending and
 * shortlisted applications can get an offer; anything else shows the way back to the campaign.
 */
export default async function CampaignOfferPage({ params, searchParams }: Props) {
  const { id } = await params;
  const applicationId = one((await searchParams).application) ?? "";
  const [result, application, options] = await Promise.all([
    fetchCampaign(id),
    fetchApplication(applicationId),
    fetchOptions(),
  ]);
  if (result.status === "not-found") notFound();
  if (result.status === "unavailable") throw new Error(`GET /campaigns/${id} failed (${result.httpStatus})`);
  if (!result.campaign.applicant_counts) notFound();
  // Only this campaign's applications that can still get an offer (pending or shortlisted).
  const open = application?.campaign_id === id && application.allowed_actions.includes("offer");
  if (!application || !open || !application.creator.username) return <ConvertGone campaignId={id} />;
  return <ConvertOffer campaign={result.campaign} application={application} initialOptions={options} today={karachiToday()} />;
}
