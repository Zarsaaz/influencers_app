import type { ReactNode } from "react";
import { SessionCheck } from "@/components/app/me-context";
import { requireMe } from "@/lib/api/server";

export default async function AdminLayout({ children }: { children: ReactNode }) {
  const me = await requireMe({ role: "admin" });
  return (
    <>
      <SessionCheck userId={me.user.id} />
      {children}
    </>
  );
}
