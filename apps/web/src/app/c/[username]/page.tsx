import type { Metadata } from "next";
import { notFound } from "next/navigation";
import { SiteFooter } from "@/components/layout/site-footer";
import { SiteNav } from "@/components/layout/site-nav";
import { MediaKitView, type Viewer } from "@/features/media-kit/media-kit-view";
import { fetchOptions, fetchPublicCreator, getMeOrNull } from "@/lib/api/server";
import type { Me } from "@/lib/api/types";
import { roleHome } from "@/lib/auth/routes";
import { formatCompact, formatPercent } from "@/lib/numbers";

type Props = { params: Promise<{ username: string }> };

export async function generateMetadata({ params }: Props): Promise<Metadata> {
  const { username } = await params;
  const result = await fetchPublicCreator(username);
  if (result.status !== "ok") return { title: "Creator not found", robots: { index: false } };
  const c = result.creator;
  const title = `${c.display_name} (@${c.username})`;
  const stats = [`${formatCompact(c.followers_count)} followers`];
  if (c.engagement_rate !== null) stats.push(`${formatPercent(c.engagement_rate)} engagement`);
  const description = `${c.display_name} on CollabSeal: ${stats.join(", ")}. Real stats from Instagram.`;
  return {
    title,
    description,
    alternates: { canonical: `/c/${c.username}` },
    openGraph: { title, description, type: "profile" },
  };
}

function viewerOf(me: Me | null, username: string): Viewer {
  if (!me) return "guest";
  const role = me.user.role;
  if (role === "creator") {
    return me.instagram?.username.toLowerCase() === username.toLowerCase() ? "own" : "creator";
  }
  return role;
}

/** Public media kit (SPEC §12). Rendered on the server with the viewer's cookie, so brands get rates. */
export default async function MediaKitPage({ params }: Props) {
  const { username } = await params;
  const [result, me, options] = await Promise.all([fetchPublicCreator(username), getMeOrNull(), fetchOptions()]);
  if (result.status === "not-found") notFound();
  if (result.status === "unavailable") throw new Error(`GET /creators/${username} failed (${result.httpStatus})`);

  return (
    <>
      <SiteNav home={me ? roleHome(me.user.role) : null} anchorBase="/" />
      <main id="main" tabIndex={-1} className="outline-none">
        <MediaKitView creator={result.creator} viewer={viewerOf(me, result.creator.username)} options={options} />
      </main>
      <SiteFooter />
    </>
  );
}
