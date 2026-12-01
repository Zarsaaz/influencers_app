import type { ReactNode } from "react";
import { requireMe } from "@/lib/api/server";

export default async function BrandLayout({ children }: { children: ReactNode }) {
  await requireMe({ role: "brand" });
  return children;
}
