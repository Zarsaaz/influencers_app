import type { Metadata } from "next";
import { OwnerPerson } from "@/features/owner/person";

export const metadata: Metadata = { title: "Person" };

/** One brand or creator: activity, deals, reports, messages, and the owner's actions. */
export default async function OwnerPersonPage({ params }: { params: Promise<{ id: string }> }) {
  const { id } = await params;
  return <OwnerPerson id={id} />;
}
