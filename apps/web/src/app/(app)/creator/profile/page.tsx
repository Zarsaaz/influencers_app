import type { Metadata } from "next";
import { ProfileView } from "@/features/creator/views";
import { fetchOptions, requireMe } from "@/lib/api/server";
import { site } from "@/lib/site";

export const metadata: Metadata = { title: "Your profile" };

export default async function CreatorProfilePage() {
  await requireMe({ role: "creator" });
  return <ProfileView options={await fetchOptions()} siteUrl={site.url} />;
}
