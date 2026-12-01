import type { Metadata } from "next";
import { ComingSoonView } from "@/features/creator/views";
import { requireMe } from "@/lib/api/server";

export const metadata: Metadata = { title: "Campaigns" };

export default async function CreatorCampaignsPage() {
  await requireMe({ role: "creator" });
  return <ComingSoonView kind="campaigns" />;
}
