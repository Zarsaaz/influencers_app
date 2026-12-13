import type { Metadata } from "next";
import { SiteFooter } from "@/components/layout/site-footer";
import { SiteNav } from "@/components/layout/site-nav";
import { LegalPage } from "@/features/legal/legal-page";
import { getMeOrNull } from "@/lib/api/server";
import { roleHome } from "@/lib/auth/routes";

export const metadata: Metadata = {
  title: "Data deletion",
  description: "How to delete your CollabSeal account and its data, including Instagram data, yourself or by email.",
  alternates: { canonical: "/data-deletion" },
};

export default async function Page() {
  const me = await getMeOrNull();
  return (
    <>
      <SiteNav home={me ? roleHome(me.user.role) : null} anchorBase="/" />
      <main id="main" tabIndex={-1} className="outline-none">
        <LegalPage doc="deletion" />
      </main>
      <SiteFooter />
    </>
  );
}
