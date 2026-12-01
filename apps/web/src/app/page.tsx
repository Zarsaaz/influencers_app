import { SiteFooter } from "@/components/layout/site-footer";
import { SiteNav } from "@/components/layout/site-nav";
import { Faq } from "@/features/landing/faq";
import { Hero } from "@/features/landing/hero";
import { HowItWorks } from "@/features/landing/how-it-works";
import { Marquee } from "@/features/landing/marquee";
import { Pricing } from "@/features/landing/pricing";
import { TrustGrid } from "@/features/landing/trust-grid";
import { WaitlistSection } from "@/features/waitlist/waitlist-section";

export default function Home() {
  return (
    <>
      <SiteNav />
      <main id="main">
        <Hero />
        <Marquee />
        <TrustGrid />
        <HowItWorks />
        <Pricing />
        <WaitlistSection />
        <Faq />
      </main>
      <SiteFooter />
    </>
  );
}
