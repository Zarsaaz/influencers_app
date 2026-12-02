import type { Metadata } from "next";
import { notFound, redirect } from "next/navigation";
import { OwnerSigninForm } from "@/features/owner/signin-form";
import { fetchOwner } from "@/lib/api/owner-server";
import { one, type SearchParams } from "@/lib/search-params";

export const metadata: Metadata = { title: "Sign in" };

/**
 * /owner/signin. A real `GET /platform/me` decides: already signed in → the console; console switched
 * off (404) → a plain not-found, so a disabled console doesn't even admit it exists.
 */
export default async function OwnerSigninPage({ searchParams }: { searchParams: Promise<SearchParams> }) {
  const owner = await fetchOwner();
  if (owner.status === "ok") redirect("/owner");
  if (owner.status === "disabled") notFound();
  const params = await searchParams;
  return <OwnerSigninForm expired={one(params.expired) === "1"} />;
}
