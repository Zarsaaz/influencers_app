import type { Metadata } from "next";
import { OwnerMoney } from "@/features/owner/money";

export const metadata: Metadata = { title: "Money" };

export default function OwnerMoneyPage() {
  return <OwnerMoney />;
}
