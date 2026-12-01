import type { Metadata } from "next";
import { OnboardingPlaceholder } from "@/features/dashboard/onboarding-placeholder";

export const metadata: Metadata = { title: "Set up your profile" };

export default function OnboardingPage() {
  return <OnboardingPlaceholder />;
}
