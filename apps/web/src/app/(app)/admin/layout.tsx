import type { ReactNode } from "react";
import { requireMe } from "@/lib/api/server";

export default async function AdminLayout({ children }: { children: ReactNode }) {
  await requireMe({ role: "admin" });
  return children;
}
