import "server-only";
import createClient from "openapi-fetch";
import { cookies } from "next/headers";
import { notFound, redirect } from "next/navigation";
import { cache } from "react";
import { OWNER_COOKIE, OWNER_SIGNIN } from "@/lib/auth/routes";
import type { paths } from "./schema";
import type { OwnerSignedIn } from "./types";

/** Server-side: the console talks to the API directly (never through the public origin). */
const API_INTERNAL_URL = process.env.API_INTERNAL_URL ?? "http://localhost:8080";
const serverApi = createClient<paths>({ baseUrl: API_INTERNAL_URL });

export type OwnerResult =
  | { status: "ok"; session: OwnerSignedIn }
  | { status: "signed-out" }
  /** 404: the console is switched off (owner env vars unset), so it doesn't exist. */
  | { status: "disabled" }
  | { status: "unavailable"; httpStatus: number };

/**
 * `GET /api/v1/platform/me` for the current request, forwarding only the `dp_owner` cookie (a user's
 * `dp_session` never reaches the console). It asks even without a cookie: the answer (401 or 404)
 * tells a disabled console apart from a signed-out owner. Deduped per request.
 */
export const fetchOwner = cache(async (): Promise<OwnerResult> => {
  const token = (await cookies()).get(OWNER_COOKIE)?.value;
  try {
    const { data, response } = await serverApi.GET("/api/v1/platform/me", {
      headers: token ? { cookie: `${OWNER_COOKIE}=${token}`, accept: "application/json" } : { accept: "application/json" },
      cache: "no-store",
    });
    if (response.status === 401) return { status: "signed-out" };
    if (response.status === 404) return { status: "disabled" };
    if (!response.ok || !data) return { status: "unavailable", httpStatus: response.status };
    return { status: "ok", session: data };
  } catch {
    return { status: "unavailable", httpStatus: 0 };
  }
});

/**
 * Guard for the console layout: signed out (or expired) → /owner/signin; console disabled → a plain
 * 404; API down → the error boundary.
 */
export async function requireOwner(): Promise<void> {
  const result = await fetchOwner();
  if (result.status === "signed-out") redirect(OWNER_SIGNIN);
  if (result.status === "disabled") notFound();
  if (result.status === "unavailable") throw new Error(`GET /platform/me failed (${result.httpStatus})`);
}
