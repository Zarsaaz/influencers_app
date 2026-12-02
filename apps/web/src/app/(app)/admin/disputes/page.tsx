import type { Metadata } from "next";
import { AdminDisputesView } from "@/features/admin/disputes";

export const metadata: Metadata = { title: "Disputes · Admin" };

/** Disputed deals (SPEC §4 resolve, `GET /admin/deals?status=disputed`), each resolvable in place. */
export default function AdminDisputesPage() {
  return <AdminDisputesView />;
}
