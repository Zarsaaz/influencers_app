import type { Metadata } from "next";
import { OwnerAdmins } from "@/features/owner/admins";

export const metadata: Metadata = { title: "Admins" };

export default function OwnerAdminsPage() {
  return <OwnerAdmins />;
}
