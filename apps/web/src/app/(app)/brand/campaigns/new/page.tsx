import type { Metadata } from "next";
import { NewCampaignView } from "@/features/campaigns/pages";
import { fetchOptions } from "@/lib/api/server";
import { karachiToday } from "@/lib/dates";

export const metadata: Metadata = { title: "Post a campaign" };

/** The campaign form (SPEC §12). Posting needs a verified brand with an active Brand Pass. */
export default async function NewCampaignPage() {
  const options = await fetchOptions();
  return <NewCampaignView initialOptions={options} today={karachiToday()} />;
}
