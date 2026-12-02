import type { Metadata } from "next";
import { AdminDealsView } from "@/features/admin/deals";

export const metadata: Metadata = { title: "Deals · Admin" };

/** Every deal, by status, search or user; disputed ones highlighted. */
export default function AdminDealsPage() {
  return <AdminDealsView />;
}
