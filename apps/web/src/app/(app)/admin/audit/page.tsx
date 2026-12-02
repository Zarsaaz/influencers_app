import type { Metadata } from "next";
import { AdminAuditView } from "@/features/admin/audit";

export const metadata: Metadata = { title: "Audit log · Admin" };

/** Who did what: admin actions and reports, newest first. */
export default function AdminAuditPage() {
  return <AdminAuditView />;
}
