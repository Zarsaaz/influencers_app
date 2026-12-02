import type { Metadata } from "next";
import { AdminVerificationView } from "@/features/admin/verification";

export const metadata: Metadata = { title: "Verification · Admin" };

/** Brand badges (SPEC §9 `POST /admin/brands/{id}/verify`): brands waiting first, with what to check. */
export default function AdminVerificationPage() {
  return <AdminVerificationView />;
}
