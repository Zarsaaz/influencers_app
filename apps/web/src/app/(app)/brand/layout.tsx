import type { ReactNode } from "react";
import { SessionCheck } from "@/components/app/me-context";
import { requireMe } from "@/lib/api/server";

export default async function BrandLayout({ children }: { children: ReactNode }) {
  const me = await requireMe({ role: "brand" });
  return (
    <>
      <SessionCheck userId={me.user.id} />
      {children}
    </>
  );
}
