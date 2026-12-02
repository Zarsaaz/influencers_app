import type { Metadata } from "next";
import { AdminUserView } from "@/features/admin/user-detail";

export const metadata: Metadata = { title: "User · Admin" };

/** One account in full, with suspend, badge and Sparks actions. */
export default async function AdminUserPage({ params }: { params: Promise<{ id: string }> }) {
  const { id } = await params;
  return <AdminUserView id={id} />;
}
