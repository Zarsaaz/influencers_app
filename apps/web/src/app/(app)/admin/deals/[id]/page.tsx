import type { Metadata } from "next";
import { AdminDealView } from "@/features/admin/deal-detail";

export const metadata: Metadata = { title: "Deal · Admin" };

/** One deal read-only, its reports, and Resolve dispute when it is disputed. */
export default async function AdminDealPage({ params }: { params: Promise<{ id: string }> }) {
  const { id } = await params;
  return <AdminDealView id={id} />;
}
