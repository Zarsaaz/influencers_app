import type { Metadata } from "next";
import { redirect } from "next/navigation";
import { SigninForm } from "@/features/auth/signin-form";
import { getMeOrNull } from "@/lib/api/server";
import { roleHome, safeNext } from "@/lib/auth/routes";
import { one, type SearchParams } from "@/lib/search-params";

export const metadata: Metadata = { title: "Sign in" };

export default async function SigninPage({ searchParams }: { searchParams: Promise<SearchParams> }) {
  const params = await searchParams;
  const next = safeNext(one(params.next));
  // Already signed in (a real /me check, so a stale cookie can't cause a redirect loop).
  const me = await getMeOrNull();
  if (me) redirect(next ?? roleHome(me.user.role));

  return <SigninForm next={next} error={one(params.error) ?? null} />;
}
