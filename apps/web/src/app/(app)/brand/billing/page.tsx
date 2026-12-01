import type { Metadata } from "next";
import { parseOrderId } from "@/features/billing/links";
import { BillingView } from "@/features/billing/billing-view";
import { fetchBillingSummary } from "@/lib/api/server";
import { one, type SearchParams } from "@/lib/search-params";

export const metadata: Metadata = { title: "Billing" };

/** Sparks, Brand Pass and receipts. `?product=` preselects; `?order=` is the return from checkout. */
export default async function BrandBillingPage({ searchParams }: { searchParams: Promise<SearchParams> }) {
  const raw = await searchParams;
  const summary = await fetchBillingSummary();
  return (
    <BillingView
      role="brand"
      initialSummary={summary}
      initialProduct={one(raw.product) ?? null}
      initialOrderId={parseOrderId(one(raw.order))}
    />
  );
}
