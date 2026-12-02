import type { Metadata } from "next";
import { notFound } from "next/navigation";
import { BrandPage } from "@/features/trust/brand-page";
import { fetchBrand, fetchOptions, requireMe } from "@/lib/api/server";

type Props = { params: Promise<{ id: string }> };

export async function generateMetadata({ params }: Props): Promise<Metadata> {
  const result = await fetchBrand((await params).id);
  return { title: result.status === "ok" ? result.brand.brand_name : "Brand" };
}

/** A brand's track record for creators (SPEC §4 pays-on-time, reviews), linked from offers and deal rooms. */
export default async function CreatorBrandPage({ params }: Props) {
  await requireMe({ role: "creator" });
  const { id } = await params;
  const [result, options] = await Promise.all([fetchBrand(id), fetchOptions()]);
  if (result.status === "not-found") notFound();
  if (result.status === "unavailable") throw new Error(`GET /brands/${id} failed (${result.httpStatus})`);
  return <BrandPage initialBrand={result.brand} initialOptions={options} />;
}
