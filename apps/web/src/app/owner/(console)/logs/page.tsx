import type { Metadata } from "next";
import { OwnerLogs } from "@/features/owner/logs";

export const metadata: Metadata = { title: "Logs" };

export default function OwnerLogsPage() {
  return <OwnerLogs />;
}
