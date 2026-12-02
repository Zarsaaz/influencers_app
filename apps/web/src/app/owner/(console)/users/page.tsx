import type { Metadata } from "next";
import { OwnerUsers } from "@/features/owner/users";

export const metadata: Metadata = { title: "Users" };

export default function OwnerUsersPage() {
  return <OwnerUsers />;
}
