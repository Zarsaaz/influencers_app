import localFont from "next/font/local";
import { GeistSans } from "geist/font/sans";
import { GeistMono } from "geist/font/mono";

// All fonts are self-hosted from npm packages: no third-party font requests,
// no layout shift (next/font generates size-adjusted fallbacks).

/** Display: chunky, expressive grotesque for headlines. Variable weight + optical size. */
export const display = localFont({
  src: "../../node_modules/@fontsource-variable/bricolage-grotesque/files/bricolage-grotesque-latin-standard-normal.woff2",
  variable: "--ff-display",
  weight: "200 800",
  display: "swap",
});

/** Accent: a single italic word or two inside headlines. Never for body copy. */
export const serif = localFont({
  src: [
    {
      path: "../../node_modules/@fontsource/instrument-serif/files/instrument-serif-latin-400-normal.woff2",
      weight: "400",
      style: "normal",
    },
    {
      path: "../../node_modules/@fontsource/instrument-serif/files/instrument-serif-latin-400-italic.woff2",
      weight: "400",
      style: "italic",
    },
  ],
  variable: "--ff-serif",
  display: "swap",
});

/** Body + numbers. */
export const sans = GeistSans;
export const mono = GeistMono;
