import type { Metadata, Viewport } from "next";
import { cookies } from "next/headers";
import type { ReactNode } from "react";
import { PageViewBeacon } from "@/components/analytics/page-view-beacon";
import { Providers } from "@/components/providers";
import { cn } from "@/lib/cn";
import { display, mono, sans, serif } from "@/lib/fonts";
import { site, type Lang, type Theme } from "@/lib/site";
import "./globals.css";

export const metadata: Metadata = {
  metadataBase: new URL(site.url),
  title: { default: `${site.name}: Small following. Big deals.`, template: `%s · ${site.name}` },
  description: site.description,
  openGraph: { title: site.name, description: site.description, type: "website" },
};

export const viewport: Viewport = {
  themeColor: [
    { media: "(prefers-color-scheme: dark)", color: "#0b0a10" },
    { media: "(prefers-color-scheme: light)", color: "#f5f0e6" },
  ],
};

export default async function RootLayout({ children }: { children: ReactNode }) {
  // Theme + language come from cookies so the server renders the right version (no flash, no inline script).
  // English is the default; Roman Urdu is one tap away in the nav.
  const store = await cookies();
  const theme: Theme = store.get("theme")?.value === "light" ? "light" : "dark";
  const lang: Lang = store.get("lang")?.value === "ur" ? "ur" : "en";

  return (
    <html
      lang={lang === "ur" ? "ur-Latn" : "en"}
      data-theme={theme}
      // Smooth in-page scrolling only: route changes jump to the top at once (Next.js 16).
      data-scroll-behavior="smooth"
      className={cn(display.variable, serif.variable, sans.variable, mono.variable)}
    >
      <body>
        <a
          href="#main"
          className="sr-only focus:not-sr-only focus:fixed focus:left-4 focus:top-4 focus:z-[100] focus:rounded-full focus:bg-volt focus:px-4 focus:py-2 focus:text-ink"
        >
          Skip to content
        </a>
        <Providers initialLang={lang} initialTheme={theme}>
          {children}
        </Providers>
        {/* One page-view beacon per navigation (never on /owner); renders nothing. */}
        <PageViewBeacon />
      </body>
    </html>
  );
}
