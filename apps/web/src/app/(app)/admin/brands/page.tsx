import { redirect } from "next/navigation";
import type { SearchParams } from "@/lib/search-params";

/** The old Brands page is now Verification; old links and bookmarks keep their filters. */
export default async function AdminBrandsPage({ searchParams }: { searchParams: Promise<SearchParams> }) {
  const raw = await searchParams;
  const qs = new URLSearchParams();
  for (const [key, value] of Object.entries(raw)) {
    for (const v of Array.isArray(value) ? value : value === undefined ? [] : [value]) qs.append(key, v);
  }
  // The old page opened on every brand; the new one opens on the brands still waiting.
  if (!qs.has("badge")) qs.set("badge", "all");
  redirect(`/admin/verification?${qs.toString()}`);
}
