import { SiteFooter } from "@/components/layout/site-footer";
import { SiteNav } from "@/components/layout/site-nav";
import { Faq } from "@/features/landing/faq";
import { Hero } from "@/features/landing/hero";
import { HowItWorks } from "@/features/landing/how-it-works";
import { Marquee } from "@/features/landing/marquee";
import { Pricing } from "@/features/landing/pricing";
import { TrustGrid } from "@/features/landing/trust-grid";
import { getMeOrNull } from "@/lib/api/server";
import { roleHome } from "@/lib/auth/routes";

export default async function Home() {
  // Signed-in visitors get a "Dashboard" button instead of Sign in / Get started.
  const me = await getMeOrNull();

  return (
    <>
      <SiteNav home={me ? roleHome(me.user.role) : null} />
      <main id="main" tabIndex={-1} className="outline-none">
        <Hero />
        <Marquee />
        <TrustGrid />
        <HowItWorks />
        <Pricing />
        <Faq />
      </main>
      <SiteFooter />
    </>
  );
}
