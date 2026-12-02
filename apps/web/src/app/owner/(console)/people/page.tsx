import type { Metadata } from "next";
import { OwnerPeople } from "@/features/owner/people";

export const metadata: Metadata = { title: "People" };

export default function OwnerPeoplePage() {
  return <OwnerPeople />;
}
