import type { Metadata } from "next";
import { ComingSoonView } from "@/features/creator/views";
import { requireMe } from "@/lib/api/server";

export const metadata: Metadata = { title: "Billing" };

export default async function CreatorBillingPage() {
  await requireMe({ role: "creator" });
  return <ComingSoonView kind="billing" />;
}
