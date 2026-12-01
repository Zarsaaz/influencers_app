import type { Metadata } from "next";
import { ComingSoonView } from "@/features/creator/views";
import { requireMe } from "@/lib/api/server";

export const metadata: Metadata = { title: "Offers" };

export default async function CreatorOffersPage() {
  await requireMe({ role: "creator" });
  return <ComingSoonView kind="offers" />;
}
