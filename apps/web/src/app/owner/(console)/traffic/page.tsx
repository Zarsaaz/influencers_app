import type { Metadata } from "next";
import { OwnerTraffic } from "@/features/owner/traffic";

export const metadata: Metadata = { title: "Traffic" };

export default function OwnerTrafficPage() {
  return <OwnerTraffic />;
}
