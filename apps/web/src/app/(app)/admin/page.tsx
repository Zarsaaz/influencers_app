import type { Metadata } from "next";
import { AdminOverview } from "@/features/admin/overview";

export const metadata: Metadata = { title: "Admin" };

/** Admin overview (SPEC §12): the queues that need an admin, then platform totals. */
export default function AdminPage() {
  return <AdminOverview />;
}
