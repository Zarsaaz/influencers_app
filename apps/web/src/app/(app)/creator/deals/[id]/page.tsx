import type { Metadata } from "next";
import { notFound } from "next/navigation";
import { DealRoom } from "@/features/deals/deal-room";
import { fetchDeal, fetchDealMessages, fetchOptions, requireMe } from "@/lib/api/server";

type Props = { params: Promise<{ id: string }> };

export async function generateMetadata({ params }: Props): Promise<Metadata> {
  const result = await fetchDeal((await params).id);
  return { title: result.status === "ok" ? result.deal.title : "Deal" };
}

/** The creator's deal room (SPEC §12). Non-participants get the not-found state (the API says 404). */
export default async function CreatorDealPage({ params }: Props) {
  await requireMe({ role: "creator" });
  const { id } = await params;
  const [result, options] = await Promise.all([fetchDeal(id), fetchOptions()]);
  if (result.status === "not-found") notFound();
  if (result.status === "unavailable") throw new Error(`GET /deals/${id} failed (${result.httpStatus})`);
  if (result.deal.viewer_role !== "creator") notFound();
  // An open chat paints with the page (no skeleton); the client then polls for newer messages.
  const messages = result.deal.chat.open ? await fetchDealMessages(id) : null;
  return <DealRoom initialDeal={result.deal} initialOptions={options} initialMessages={messages} />;
}
