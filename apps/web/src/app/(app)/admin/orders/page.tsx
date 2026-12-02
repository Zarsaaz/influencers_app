import type { Metadata } from "next";
import { AdminOrdersView } from "@/features/admin/orders";

export const metadata: Metadata = { title: "Orders · Admin" };

/** Every purchase, newest first, by status. */
export default function AdminOrdersPage() {
  return <AdminOrdersView />;
}
