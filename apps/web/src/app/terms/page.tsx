import type { Metadata } from "next";
import { SiteFooter } from "@/components/layout/site-footer";
import { SiteNav } from "@/components/layout/site-nav";
import { LegalPage } from "@/features/legal/legal-page";
import { getMeOrNull } from "@/lib/api/server";
import { roleHome } from "@/lib/auth/routes";

export const metadata: Metadata = {
  title: "Terms of service",
  description: "The rules for using CollabSeal: accounts, deals, Sparks and passes, conduct and liability.",
  alternates: { canonical: "/terms" },
};

export default async function Page() {
  const me = await getMeOrNull();
  return (
    <>
      <SiteNav home={me ? roleHome(me.user.role) : null} anchorBase="/" />
      <main id="main" tabIndex={-1} className="outline-none">
        <LegalPage doc="terms" />
      </main>
      <SiteFooter />
    </>
  );
}
