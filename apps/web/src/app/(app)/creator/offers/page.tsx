import type { Metadata } from "next";
import { DEALS_PER_PAGE, groupStatusParam, parseGroup } from "@/features/deals/groups";
import { DealList } from "@/features/deals/deal-list";
import { fetchDealCounts, fetchDealsPage, fetchOptions, requireMe } from "@/lib/api/server";
import { one, parsePage, type SearchParams } from "@/lib/search-params";

export const metadata: Metadata = { title: "Offers" };

/** The creator's offers inbox and deals (SPEC §12), first page rendered on the server. */
export default async function CreatorOffersPage({ searchParams }: { searchParams: Promise<SearchParams> }) {
  await requireMe({ role: "creator" });
  const params = await searchParams;
  const group = parseGroup(one(params.tab));
  const page = parsePage(one(params.page));
  const [initial, options, counts] = await Promise.all([
    fetchDealsPage({ status: groupStatusParam(group), page, per_page: DEALS_PER_PAGE }),
    fetchOptions(),
    fetchDealCounts(),
  ]);
  return (
    <DealList
      side="creator"
      initialGroup={group}
      initialPage={page}
      initialData={initial}
      initialOptions={options}
      initialCounts={counts}
    />
  );
}
