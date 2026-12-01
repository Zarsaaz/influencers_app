import type { Metadata } from "next";
import { BrandProfileView } from "@/features/brand/profile-form";
import { fetchOptions } from "@/lib/api/server";

export const metadata: Metadata = { title: "Brand profile" };

export default async function BrandProfilePage() {
  return <BrandProfileView initialOptions={await fetchOptions()} />;
}
