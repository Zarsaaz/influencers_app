import type { Metadata } from "next";
import { AdminBrandsView } from "@/features/admin/brands";

export const metadata: Metadata = { title: "Brands · Admin" };

/** Brands by verified badge, with Verify / Remove one click away. */
export default function AdminBrandsPage() {
  return <AdminBrandsView />;
}
