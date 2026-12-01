import type { Metadata } from "next";
import { BrandHome } from "@/features/dashboard/brand-home";

export const metadata: Metadata = { title: "Dashboard" };

export default function BrandPage() {
  return <BrandHome />;
}
