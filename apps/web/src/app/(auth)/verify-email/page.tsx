import type { Metadata } from "next";
import { VerifyEmailView } from "@/features/auth/verify-email-view";
import { getMeOrNull } from "@/lib/api/server";
import { roleHome } from "@/lib/auth/routes";
import { one, type SearchParams } from "@/lib/search-params";

export const metadata: Metadata = { title: "Verify your email", referrer: "no-referrer" };

export default async function VerifyEmailPage({ searchParams }: { searchParams: Promise<SearchParams> }) {
  const params = await searchParams;
  const me = await getMeOrNull();
  return (
    <VerifyEmailView
      token={one(params.token) ?? null}
      home={me ? roleHome(me.user.role) : null}
      verified={Boolean(me?.user.email_verified_at)}
    />
  );
}
