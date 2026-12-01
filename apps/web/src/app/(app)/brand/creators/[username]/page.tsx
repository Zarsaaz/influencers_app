import type { Metadata } from "next";
import { notFound } from "next/navigation";
import { BrandCreatorView } from "@/features/brand/creator-profile-view";
import { fetchOptions, fetchPublicCreator } from "@/lib/api/server";

type Props = { params: Promise<{ username: string }> };

export async function generateMetadata({ params }: Props): Promise<Metadata> {
  const { username } = await params;
  const result = await fetchPublicCreator(username);
  if (result.status !== "ok") return { title: "Creator not found" };
  return { title: `${result.creator.display_name} (@${result.creator.username})` };
}

/** A creator's profile for brands (SPEC §12): the media kit with rates, inside the app shell. */
export default async function BrandCreatorPage({ params }: Props) {
  const { username } = await params;
  const [result, options] = await Promise.all([fetchPublicCreator(username), fetchOptions()]);
  if (result.status === "not-found") notFound();
  if (result.status === "unavailable") throw new Error(`GET /creators/${username} failed (${result.httpStatus})`);
  return <BrandCreatorView creator={result.creator} options={options} />;
}
