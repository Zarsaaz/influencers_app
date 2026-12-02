import type { Metadata } from "next";
import { OwnerOverview } from "@/features/owner/overview";

export const metadata: Metadata = { title: "Overview" };

export default function OwnerOverviewPage() {
  return <OwnerOverview />;
}
