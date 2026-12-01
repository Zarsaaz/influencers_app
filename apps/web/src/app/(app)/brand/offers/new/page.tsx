import type { Metadata } from "next";
import { OfferComposer, OfferPickCreator } from "@/features/deals/offer-composer";
import { fetchOptions, fetchPublicCreator } from "@/lib/api/server";
import { karachiToday } from "@/lib/dates";
import { one, type SearchParams } from "@/lib/search-params";

export const metadata: Metadata = { title: "Send an offer" };

/** The offer composer (SPEC §12). Discover, swipe and creator profiles link here with `?creator=`. */
export default async function NewOfferPage({ searchParams }: { searchParams: Promise<SearchParams> }) {
  const username = one((await searchParams).creator)?.trim().replace(/^@/, "");
  if (!username) return <OfferPickCreator />;
  // With the brand's cookie, so the creator's rates come along.
  const [result, options] = await Promise.all([fetchPublicCreator(username), fetchOptions()]);
  if (result.status === "not-found") return <OfferPickCreator />;
  if (result.status === "unavailable") throw new Error(`GET /creators/${username} failed (${result.httpStatus})`);
  return <OfferComposer creator={result.creator} initialOptions={options} today={karachiToday()} />;
}
