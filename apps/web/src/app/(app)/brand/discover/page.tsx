import type { Metadata } from "next";
import { DiscoverView, type InitialResults } from "@/features/brand/discover-view";
import { GRID_PER_PAGE, parseFilters, toQuery } from "@/features/brand/filters";
import { fetchCreators, fetchOptions } from "@/lib/api/server";
import { one, type SearchParams } from "@/lib/search-params";

export const metadata: Metadata = { title: "Discover creators" };

/**
 * The first grid page is fetched on the server for the URL's filters, so results show at once
 * (and without JS). Later filtering and paging happen on the client.
 */
export default async function DiscoverPage({ searchParams }: { searchParams: Promise<SearchParams> }) {
  const raw = await searchParams;
  const query = toQuery(
    parseFilters((key) => one(raw[key])),
    GRID_PER_PAGE,
  );
  const [result, options] = await Promise.all([fetchCreators(query), fetchOptions()]);
  const initial: InitialResults = {
    queryKey: JSON.stringify(query),
    status: result.status,
    page: result.status === "ok" ? result.page : undefined,
  };
  return <DiscoverView initialOptions={options} initial={initial} />;
}
