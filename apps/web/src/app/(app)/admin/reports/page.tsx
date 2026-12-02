import type { Metadata } from "next";
import { AdminReportsView } from "@/features/admin/reports";

export const metadata: Metadata = { title: "Reports · Admin" };

/** The report queue by status (open, resolved, dismissed). */
export default function AdminReportsPage() {
  return <AdminReportsView />;
}
