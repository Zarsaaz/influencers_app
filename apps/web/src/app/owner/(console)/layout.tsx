import type { ReactNode } from "react";
import { OwnerShell } from "@/features/owner/shell";
import { requireOwner } from "@/lib/api/owner-server";

/**
 * Every console page. proxy.ts already bounced requests without a `dp_owner` cookie; this asks the API
 * (`GET /platform/me`, only that cookie forwarded), so an expired owner session lands on sign-in and a
 * disabled console is a plain 404. A user's `dp_session` plays no part.
 */
export default async function OwnerConsoleLayout({ children }: { children: ReactNode }) {
  await requireOwner();
  return <OwnerShell>{children}</OwnerShell>;
}
