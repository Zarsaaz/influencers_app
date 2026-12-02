import type { Metadata } from "next";
import { OwnerSystem } from "@/features/owner/system";

export const metadata: Metadata = { title: "System" };

export default function OwnerSystemPage() {
  return <OwnerSystem />;
}
