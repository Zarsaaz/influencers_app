import type { Metadata } from "next";
import { OwnerActivity } from "@/features/owner/activity";

export const metadata: Metadata = { title: "Activity" };

export default function OwnerActivityPage() {
  return <OwnerActivity />;
}
