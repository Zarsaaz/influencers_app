import type { Metadata } from "next";
import { redirect } from "next/navigation";
import { OnboardingView } from "@/features/creator/views";
import { fetchOptions, requireMe } from "@/lib/api/server";

export const metadata: Metadata = { title: "Set up your profile" };

export default async function OnboardingPage() {
  const me = await requireMe({ role: "creator", allowIncompleteOnboarding: true });
  // Onboarding is a one-time step: finished creators edit their profile on /creator/profile.
  if (me.onboarding_complete) redirect("/creator");
  return <OnboardingView options={await fetchOptions()} />;
}
