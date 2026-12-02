import type { Metadata } from "next";
import { AdminUsersView } from "@/features/admin/users";

export const metadata: Metadata = { title: "Users · Admin" };

/** Every account, searchable and filtered by role and status (filters live in the URL). */
export default function AdminUsersPage() {
  return <AdminUsersView />;
}
