import type { Metadata } from "next";
import { parseOrderId } from "@/features/billing/links";
import { BillingView } from "@/features/billing/billing-view";
import { fetchBillingSummary, requireMe } from "@/lib/api/server";
import { one, type SearchParams } from "@/lib/search-params";

export const metadata: Metadata = { title: "Billing" };

/** Creator Pass and receipts. `?product=` preselects; `?order=` is the return from checkout. */
export default async function CreatorBillingPage({ searchParams }: { searchParams: Promise<SearchParams> }) {
  await requireMe({ role: "creator" });
  const [raw, summary] = await Promise.all([searchParams, fetchBillingSummary()]);
  return (
    <BillingView
      role="creator"
      initialSummary={summary}
      initialProduct={one(raw.product) ?? null}
      initialOrderId={parseOrderId(one(raw.order))}
    />
  );
}
