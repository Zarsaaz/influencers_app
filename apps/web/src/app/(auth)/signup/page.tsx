import type { Metadata } from "next";
import { redirect } from "next/navigation";
import { SignupForm } from "@/features/auth/signup-form";
import { getMeOrNull } from "@/lib/api/server";
import { roleHome, safeNext } from "@/lib/auth/routes";
import { one, type SearchParams } from "@/lib/search-params";

export const metadata: Metadata = { title: "Create an account" };

export default async function SignupPage({ searchParams }: { searchParams: Promise<SearchParams> }) {
  const params = await searchParams;
  const next = safeNext(one(params.next));
  const me = await getMeOrNull();
  if (me) redirect(next ?? roleHome(me.user.role));

  const role = one(params.role);
  return <SignupForm initialRole={role === "brand" || role === "creator" ? role : null} next={next} />;
}
